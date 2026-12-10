//! Extraction of example tables from scenarios.

use proc_macro2::TokenStream;

use crate::{
    utils::errors::error_to_tokens,
    validation::examples::{
        extract_and_validate_headers,
        flatten_and_validate_rows,
        validate_header_consistency,
    },
};

/// Rows parsed from a `Scenario Outline` examples table.
///
/// The `row_tags` collection mirrors `rows` one-to-one: each row inherits the
/// union of feature, scenario, and examples tags at the corresponding index.
/// This invariant is encoded as `row_tags.len() == rows.len()` and enforced by
/// the parser when constructing the table.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Stores the internal `headers` value.
    pub(crate) headers: Vec<String>,
    /// Stores the internal `rows` value.
    pub(crate) rows: Vec<Vec<String>>,
    /// Union of feature, scenario, and examples tags for each row.
    /// Guaranteed to match `rows` in length so callers can zip the sequences
    /// safely without additional bounds checks.
    pub(crate) row_tags: Vec<Vec<String>>,
}

/// Returns true when an Examples row carries at least one non-empty cell.
///
/// A fully blank row separates groups visually and generates no test case.
fn row_has_values(row: &[String]) -> bool { row.iter().any(|cell| !cell.is_empty()) }

impl ExampleTable {
    /// Iterate the rows that generate test cases, paired with their effective
    /// tags.
    ///
    /// Blank separator rows generate no `#[case(...)]` attribute, so they are
    /// skipped here. Every consumer that numbers cases uses this iterator, which
    /// keeps compile-time case attributes, runtime step selection, and
    /// per-row metadata on the same compact index.
    pub(crate) fn cases(&self) -> impl Iterator<Item = (&[String], &[String])> + '_ {
        self.rows
            .iter()
            .zip(self.row_tags.iter())
            .filter(|(row, _)| row_has_values(row))
            .map(|(row, tags)| (row.as_slice(), tags.as_slice()))
    }
}

/// Provides the internal `should_process_outline` operation.
fn should_process_outline(scenario: &gherkin::Scenario) -> bool {
    scenario.keyword == "Scenario Outline" || !scenario.examples.is_empty()
}

/// Provides the internal `get_first_examples_table` operation.
fn get_first_examples_table(scenario: &gherkin::Scenario) -> Result<&gherkin::Table, TokenStream> {
    scenario
        .examples
        .first()
        .and_then(|ex| ex.table.as_ref())
        .ok_or_else(|| {
            error_to_tokens(&syn::Error::new(
                proc_macro2::Span::call_site(),
                format!(
                    "Scenario Outline missing Examples table for '{}'",
                    scenario.name
                ),
            ))
        })
}

/// Build one merged tag set per data row, in row order across Examples blocks.
///
/// Each Examples block contributes its own tags merged with `base_tags` for
/// every row after its header; blocks without a table contribute nothing.
fn collect_row_tags(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
    row_count: usize,
) -> Vec<Vec<String>> {
    let mut row_tags = Vec::with_capacity(row_count);
    for (table, ex_tags) in scenario
        .examples
        .iter()
        .filter_map(|ex| ex.table.as_ref().map(|table| (table, &ex.tags)))
    {
        let examples_tags = crate::parsing::tags::merge_tag_sets(base_tags, ex_tags);
        let data_rows = table.rows.len().saturating_sub(1);
        row_tags.extend(std::iter::repeat_n(examples_tags, data_rows));
    }
    row_tags
}

/// Extract examples table data from a scenario if present.
pub(crate) fn extract_examples(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
) -> Result<Option<ExampleTable>, TokenStream> {
    if !should_process_outline(scenario) {
        return Ok(None);
    }

    let first_table = get_first_examples_table(scenario)?;
    let headers = extract_and_validate_headers(first_table)?;
    validate_header_consistency(scenario, &headers)?;
    let rows = flatten_and_validate_rows(scenario, headers.len())?;

    let row_tags = collect_row_tags(scenario, base_tags, rows.len());

    debug_assert_eq!(
        row_tags.len(),
        rows.len(),
        "examples row tags must align with extracted rows",
    );

    Ok(Some(ExampleTable {
        headers,
        rows,
        row_tags,
    }))
}

#[cfg(test)]
mod tests {
    //! Tests for example table extraction.

    use gherkin::{Feature, GherkinEnv, LineCol, Scenario, Span};
    use proptest::prelude::*;

    use super::{extract_examples, get_first_examples_table};

    /// One generated outline case: its row cells and effective tags.
    type OutlineCase = (Vec<String>, Vec<String>);

    /// A fixture feature together with the base tags applied to it.
    #[derive(Clone, Copy)]
    struct OutlineFixture<'a> {
        /// The feature text to parse.
        feature_text: &'a str,
        /// Feature and scenario tags that every row inherits.
        base_tags: &'a [&'a str],
    }

    /// Parse a feature and return each generated case's row and tags.
    fn outline_cases(fixture: OutlineFixture<'_>) -> Result<Vec<OutlineCase>, String> {
        let OutlineFixture {
            feature_text,
            base_tags,
        } = fixture;
        let feature = Feature::parse(feature_text, GherkinEnv::default())
            .map_err(|err| format!("fixture feature should parse: {err}"))?;
        let scenario = feature
            .scenarios
            .first()
            .ok_or_else(|| "fixture feature should contain a scenario".to_owned())?;
        let base_tags: Vec<String> = base_tags.iter().map(|tag| (*tag).to_owned()).collect();
        let table = extract_examples(scenario, &base_tags)
            .map_err(|tokens| format!("examples extraction should succeed: {tokens}"))?
            .ok_or_else(|| "scenario outline should have an examples table".to_owned())?;
        Ok(table
            .cases()
            .map(|(row, tags)| (row.to_vec(), tags.to_vec()))
            .collect())
    }

    #[test]
    fn cases_pair_each_row_with_its_own_examples_tags() {
        let cases = outline_cases(OutlineFixture {
            feature_text: concat!(
                "Feature: tags\n",
                "  Scenario Outline: check <provider>\n",
                "    Given the <provider> integration\n",
                "    @optional @allow_skipped\n",
                "    Examples: optional\n",
                "      | provider |\n",
                "      | preview  |\n",
                "    @required\n",
                "    Examples: required\n",
                "      | provider |\n",
                "      | stable   |\n",
            ),
            base_tags: &["@feature_scope", "@scenario_scope"],
        })
        .expect("fixture outline should yield cases");

        assert_eq!(
            cases,
            vec![
                (
                    vec!["preview".to_owned()],
                    vec![
                        "@feature_scope".to_owned(),
                        "@scenario_scope".to_owned(),
                        "@optional".to_owned(),
                        "@allow_skipped".to_owned(),
                    ],
                ),
                (
                    vec!["stable".to_owned()],
                    vec![
                        "@feature_scope".to_owned(),
                        "@scenario_scope".to_owned(),
                        "@required".to_owned(),
                    ],
                ),
            ],
            "each case must carry its own block's tags without leaking to a sibling",
        );
    }

    #[test]
    fn cases_skip_blank_separator_rows_without_shifting_indices() {
        let cases = outline_cases(OutlineFixture {
            feature_text: concat!(
                "Feature: blank rows\n",
                "  Scenario Outline: check <provider>\n",
                "    Given the <provider> integration\n",
                "    @block\n",
                "    Examples:\n",
                "      | provider |\n",
                "      | preview  |\n",
                "      |          |\n",
                "      | stable   |\n",
            ),
            base_tags: &[],
        })
        .expect("fixture outline should yield cases");

        assert_eq!(
            cases,
            vec![
                (vec!["preview".to_owned()], vec!["@block".to_owned()],),
                (vec!["stable".to_owned()], vec!["@block".to_owned()],),
            ],
            "blank rows generate no case and must not create an index gap",
        );
    }

    /// One Examples block in the generated feature: its tags, row count, and
    /// which rows are blank separators.
    #[derive(Debug, Clone, Copy)]
    struct BlockSpec {
        /// Bit set of the block's tags: bit `n` means `@blockNtag<n>`.
        tags_mask: u8,
        /// Number of data rows, at least one.
        rows: u8,
        /// Bit `r` set means row `r` is a blank separator.
        blank_mask: u8,
    }

    /// Generate one Examples block for the property.
    fn block_strategy() -> impl Strategy<Value = BlockSpec> {
        (0u8..8, 1u8..4, 0u8..8).prop_map(|(tags_mask, rows, blank_mask)| BlockSpec {
            tags_mask,
            rows,
            blank_mask,
        })
    }

    /// Which generated tag family a mask belongs to.
    #[derive(Clone, Copy)]
    enum TagFamily {
        /// The base tags shared by every row.
        Base,
        /// The tags of the block at the given index.
        Block(usize),
    }

    impl TagFamily {
        /// The prefix used for this family's generated tags.
        fn prefix(self) -> String {
            match self {
                Self::Base => "@base".to_owned(),
                Self::Block(index) => format!("@block{index}tag"),
            }
        }
    }

    /// The tags selected by a bit mask, in bit order.
    fn tags_for(mask: u8, family: TagFamily) -> Vec<String> {
        let prefix = family.prefix();
        (0..3)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| format!("{prefix}{bit}"))
            .collect()
    }

    /// The tag line for one Examples block, empty when it has no tags.
    fn block_tags_line(block: BlockSpec, index: usize) -> String {
        let tags = tags_for(block.tags_mask, TagFamily::Block(index));
        if tags.is_empty() {
            return String::new();
        }
        format!("    {}\n", tags.join(" "))
    }

    /// One Examples block's data rows, keeping blank separators blank.
    fn block_rows(index: usize, block: BlockSpec) -> String {
        let mut rows = String::new();
        for row in 0..block.rows {
            if block.blank_mask & (1 << row) != 0 {
                rows.push_str("      |       |\n");
            } else {
                use std::fmt::Write as _;
                let _ = writeln!(rows, "      | b{index}r{row} |");
            }
        }
        rows
    }

    /// Build a feature with one outline whose blocks carry generated tags.
    fn feature_text(blocks: &[BlockSpec]) -> String {
        let mut text = String::from(concat!(
            "Feature: row tags\n",
            "  Scenario Outline: check <value>\n",
            "    Given the <value> integration is available\n",
        ));
        for (index, block) in blocks.iter().enumerate() {
            text.push_str(&block_tags_line(*block, index));
            text.push_str("    Examples:\n");
            text.push_str("      | value |\n");
            text.push_str(&block_rows(index, *block));
        }
        text
    }

    /// The cases the generated feature must produce.
    fn expected_cases(base_mask: u8, blocks: &[BlockSpec]) -> Vec<OutlineCase> {
        let base_tags = tags_for(base_mask, TagFamily::Base);
        let mut expected = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let mut tags = base_tags.clone();
            tags.extend(tags_for(block.tags_mask, TagFamily::Block(index)));
            for row in 0..block.rows {
                if block.blank_mask & (1 << row) == 0 {
                    expected.push((vec![format!("b{index}r{row}")], tags.clone()));
                }
            }
        }
        expected
    }

    proptest! {
        /// Every surviving row keeps its own block's tags, in compact order.
        #[test]
        fn cases_pair_every_surviving_row_with_its_own_block_tags(
            base_mask in 0u8..8,
            blocks in prop::collection::vec(block_strategy(), 1..4),
        ) {
            let base_tags = tags_for(base_mask, TagFamily::Base);
            let base_refs: Vec<&str> = base_tags.iter().map(String::as_str).collect();
            let cases = outline_cases(OutlineFixture {
                feature_text: &feature_text(&blocks),
                base_tags: &base_refs,
            })
            .expect("generated feature should parse and yield cases");
            prop_assert_eq!(cases, expected_cases(base_mask, &blocks));
        }
    }

    fn empty_scenario() -> Scenario {
        Scenario {
            keyword: String::new(),
            name: String::new(),
            description: None,
            steps: Vec::new(),
            examples: Vec::new(),
            tags: Vec::new(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    fn scenario_outline_without_examples() -> Scenario {
        Scenario {
            keyword: "Scenario Outline".into(),
            name: "outline without examples".to_owned(),
            ..empty_scenario()
        }
    }

    #[test]
    fn missing_examples_error_includes_scenario_name() {
        let scenario = scenario_outline_without_examples();

        let tokens =
            get_first_examples_table(&scenario).expect_err("expected missing examples error");

        let message = tokens.to_string();
        assert!(
            message.contains("Scenario Outline missing Examples table"),
            "error message should mention missing examples; got: {message}",
        );
        assert!(
            message.contains(&scenario.name),
            "error message should include scenario name; got: {message}",
        );
    }
}
