//! Extraction of example tables from scenarios.
//!
//! An Examples table is flattened across every block of one outline. Cells,
//! merged tags, and the row's descriptive rstest case label stay together in
//! an [`OutlineRow`] so tag filtering cannot separate a row from its name.
//! All-empty rows remain excluded from case generation and consume no label.

use proc_macro2::TokenStream;

use crate::{
    parsing::case_names::CaseNamer,
    utils::errors::error_to_tokens,
    validation::examples::{
        extract_and_validate_headers,
        validate_header_consistency,
        validate_row_width,
    },
};

/// One data row of a `Scenario Outline` Examples table.
///
/// The label is `Some` exactly when the row generates a case. It is allocated
/// in source order before tag filtering, so a surviving row keeps its suffix
/// even when earlier rows are removed.
#[derive(Clone, Debug)]
pub(crate) struct OutlineRow {
    /// Values from the row's cells, in header order.
    cells: Vec<String>,
    /// Tags inherited from the feature, scenario, and Examples block.
    tags: Vec<String>,
    /// Label emitted as `#[case::<label>(...)]`, or `None` for an empty row.
    case_name: Option<String>,
}

impl OutlineRow {
    /// Build a row from its cells, merged tags, and allocated case label.
    ///
    /// Callers outside extraction pass `None` only for an all-empty row, which
    /// generates no case. Extraction allocates a label for every retained row.
    pub(crate) fn new(cells: Vec<String>, tags: Vec<String>, case_name: Option<String>) -> Self {
        Self {
            cells,
            tags,
            case_name,
        }
    }

    /// Tags inherited from the feature, scenario, and Examples block.
    pub(crate) fn tags(&self) -> &[String] { &self.tags }

    /// The case label and cells to emit, when this row generates a case.
    ///
    /// All-empty rows produce no case and therefore no label.
    pub(crate) fn as_case(&self) -> Option<(&str, &[String])> {
        self.case_name
            .as_deref()
            .map(|name| (name, self.cells.as_slice()))
    }
}

/// Rows parsed from a `Scenario Outline` examples table.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Column headers shared by every Examples block.
    pub(crate) headers: Vec<String>,
    /// Data rows in source order across all blocks.
    pub(crate) rows: Vec<OutlineRow>,
}

impl ExampleTable {
    /// Keep only the rows whose tags satisfy `keep`.
    ///
    /// Returns `false` without changing the table when no row matches; this
    /// preserves the existing no-match behaviour callers rely on for tag
    /// diagnostics.
    pub(crate) fn retain_rows_by_tags(&mut self, keep: impl Fn(&[String]) -> bool) -> bool {
        let kept: Vec<bool> = self.rows.iter().map(|row| keep(row.tags())).collect();
        if !kept.contains(&true) {
            return false;
        }
        let mut matched = kept.into_iter();
        self.rows.retain(|_| matched.next().unwrap_or(false));
        true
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

/// Flatten one outline's Examples blocks into named row records.
///
/// Rows are validated in source order, labels are allocated across all blocks
/// before any filtering, and an all-empty row consumes no name.
fn collect_rows(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
    expected_width: usize,
) -> Result<Vec<OutlineRow>, TokenStream> {
    let mut namer = CaseNamer::default();
    let mut rows = Vec::new();
    let mut row_number = 2usize;
    for examples in &scenario.examples {
        let Some(table) = examples.table.as_ref() else {
            continue;
        };
        let tags = crate::parsing::tags::merge_tag_sets(base_tags, &examples.tags);
        let block_name = examples
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        for cells in table.rows.iter().skip(1) {
            validate_row_width(cells, row_number, expected_width)?;
            row_number += 1;
            let case_name = row_has_values(cells).then(|| namer.name(block_name, cells));
            rows.push(OutlineRow::new(cells.clone(), tags.clone(), case_name));
        }
    }
    Ok(rows)
}

/// Returns true when a row contains at least one non-empty cell.
fn row_has_values(row: &[String]) -> bool { row.iter().any(|cell| !cell.is_empty()) }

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
    let rows = collect_rows(scenario, base_tags, headers.len())?;

    Ok(Some(ExampleTable { headers, rows }))
}

#[cfg(test)]
mod tests {
    //! Tests for example table extraction, naming, and tag filtering.

    use gherkin::{Examples, LineCol, Scenario, Span, Table};
    use proptest::prelude::*;

    use super::{ExampleTable, extract_examples, get_first_examples_table};
    use crate::parsing::tags::TagExpression;

    /// Build a scenario with every field empty.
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

    /// Build an outline carrying only its name and no Examples blocks.
    fn scenario_outline_without_examples(name: &str) -> Scenario {
        Scenario {
            keyword: "Scenario Outline".into(),
            name: name.to_owned(),
            ..empty_scenario()
        }
    }

    /// Build a Gherkin table from string rows.
    fn table(rows: &[&[&str]]) -> Table {
        Table {
            rows: rows
                .iter()
                .map(|row| row.iter().copied().map(str::to_owned).collect())
                .collect(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    /// Build one Examples block with an optional name, tags, and rows.
    fn examples(name: Option<&str>, tags: &[&str], rows: &[&[&str]]) -> Examples {
        Examples {
            keyword: "Examples".to_owned(),
            name: name.map(str::to_owned),
            description: None,
            table: Some(table(rows)),
            tags: tags.iter().copied().map(str::to_owned).collect(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    /// Build an outline containing the supplied Examples blocks.
    fn scenario_with(examples: Vec<Examples>) -> Scenario {
        Scenario {
            keyword: "Scenario Outline".into(),
            name: "outline".into(),
            examples,
            ..empty_scenario()
        }
    }

    /// Extract a table, failing the test when extraction reports an error.
    fn extract(scenario: &Scenario) -> ExampleTable {
        let Ok(Some(table)) = extract_examples(scenario, &[]) else {
            panic!("outline should produce an examples table");
        };
        table
    }

    /// The case label of every row, with `None` for all-empty rows.
    fn labels(table: &ExampleTable) -> Vec<Option<&str>> {
        table
            .rows
            .iter()
            .map(|row| row.as_case().map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn rule_tags_merge_into_examples_row_tags() {
        let source = concat!(
            "@feature\n",
            "Feature: tags\n",
            "  @rule\n",
            "  Rule: late\n",
            "    @scenario\n",
            "    Scenario Outline: outline\n",
            "      Given a step <value>\n",
            "      @examples\n",
            "      Examples:\n",
            "        | value |\n",
            "        | one   |\n",
        );
        let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
            .expect("tag fixture should parse");
        let data = crate::parsing::feature::extract_scenario_steps(&feature, Some(0))
            .expect("rule outline should extract");
        let examples = data.examples.expect("rule outline should carry examples");
        let row_tags: Vec<Vec<String>> = examples
            .rows
            .iter()
            .map(|row| row.tags().to_vec())
            .collect();
        assert_eq!(
            row_tags,
            vec![vec![
                "@feature".to_owned(),
                "@rule".to_owned(),
                "@scenario".to_owned(),
                "@examples".to_owned(),
            ]],
            "row tags must merge feature, rule, scenario, and Examples tags in order",
        );
    }

    #[test]
    fn missing_examples_error_includes_scenario_name() {
        let scenario = scenario_outline_without_examples("outline without examples");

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

    #[test]
    fn labels_retained_rows_across_blocks_and_skips_empty_rows() {
        let scenario = scenario_with(vec![
            examples(
                Some("Alpha"),
                &[],
                &[&["label"], &["basic"], &[""], &["pro"]],
            ),
            examples(Some("Repeated"), &["@slow"], &[&["label"], &["same"]]),
            examples(Some("Repeated"), &["@fast"], &[&["label"], &["same"]]),
        ]);

        let table = extract(&scenario);

        assert_eq!(
            labels(&table),
            [
                Some("alpha_basic"),
                None,
                Some("alpha_pro"),
                Some("repeated_same"),
                Some("repeated_same_2"),
            ],
            "labels should be allocated in source order and skip all-empty rows",
        );
    }

    #[test]
    fn tag_filter_keeps_the_surviving_rows_label() {
        let scenario = scenario_with(vec![
            examples(Some("Repeated"), &["@slow"], &[&["label"], &["same"]]),
            examples(Some("Repeated"), &["@fast"], &[&["label"], &["same"]]),
        ]);
        let mut table = extract(&scenario);
        let filter = TagExpression::parse("@fast").expect("tag expression should parse");

        assert!(
            table.retain_rows_by_tags(|tags| filter.evaluate(tags.iter().map(String::as_str))),
            "the @fast row should be retained",
        );
        assert_eq!(
            labels(&table),
            [Some("repeated_same_2")],
            "filtering must not rename the surviving row",
        );
    }

    #[test]
    fn tag_filter_preserves_the_table_when_nothing_matches() {
        let scenario = scenario_with(vec![examples(
            Some("Only"),
            &["@fast"],
            &[&["label"], &["same"]],
        )]);
        let mut table = extract(&scenario);
        assert!(
            !table.retain_rows_by_tags(|_| false),
            "a no-match filter should report failure",
        );
        assert_eq!(
            labels(&table),
            [Some("only_same")],
            "a no-match filter must leave the table untouched for diagnostics",
        );
    }

    /// Extract an outline whose single block has `rows` and return the
    /// validation diagnostic.
    fn width_error(rows: &[&[&str]]) -> String {
        let scenario = scenario_with(vec![examples(Some("Data"), &[], rows)]);
        let Err(error) = extract_examples(&scenario, &[]) else {
            panic!("row width mismatch should fail extraction");
        };
        error.to_string()
    }

    #[test]
    fn reports_missing_column_with_source_row_number() {
        let rows: Vec<&[&str]> = vec![&["label"][..], &["1", "2"][..]];
        let message = width_error(&rows);
        assert!(
            message.contains("Malformed Examples table: row 2 has 2 columns, expected 1"),
            "error should report the first data row's source number; got: {message}",
        );
    }

    #[test]
    fn reports_extra_column_with_source_row_number() {
        let rows: Vec<&[&str]> = vec![&["a", "b"][..], &["1", "2"][..], &["1", "2", "3"][..]];
        let message = width_error(&rows);
        assert!(
            message.contains("Malformed Examples table: row 3 has 3 columns, expected 2"),
            "error should report the offending data row's source number; got: {message}",
        );
    }

    /// Build a single-block, single-column outline from `cells`.
    fn outline(cells: &[String]) -> Scenario {
        let mut rows: Vec<Vec<String>> = vec![vec!["label".to_owned()]];
        rows.extend(cells.iter().map(|cell| vec![cell.clone()]));
        let borrowed: Vec<Vec<&str>> = rows
            .iter()
            .map(|row| row.iter().map(String::as_str).collect())
            .collect();
        let row_refs: Vec<&[&str]> = borrowed.iter().map(Vec::as_slice).collect();
        scenario_with(vec![examples(Some("Block"), &[], &row_refs)])
    }

    proptest::proptest! {
        /// Retained rows carry distinct labels, and the `as_case` iterator the
        /// case attributes and the step array both enumerate is dense: its
        /// indices run `0..retained` with no gaps, whatever the empty-row
        /// pattern.
        #[test]
        fn retained_rows_are_dense_and_uniquely_labelled(
            cells in proptest::collection::vec(any::<String>(), 0..10),
        ) {
            let table = extract(&outline(&cells));

            let retained: Vec<&str> = table
                .rows
                .iter()
                .filter_map(|row| row.as_case().map(|(label, _)| label))
                .collect();
            let expected = cells.iter().filter(|cell| !cell.is_empty()).count();
            prop_assert_eq!(
                retained.len(),
                expected,
                "every non-empty row, and only those, must generate a case",
            );
            let mut seen = std::collections::HashSet::new();
            for label in &retained {
                prop_assert!(seen.insert(*label), "duplicate label {:?} in {:?}", label, retained);
            }
            // Dense indices: enumerating the same iterator the emitter uses
            // produces `0..retained.len()` with no gap an all-empty row could
            // shift.
            let indices: Vec<usize> = table
                .rows
                .iter()
                .filter_map(|row| row.as_case())
                .enumerate()
                .map(|(idx, _)| idx)
                .collect();
            prop_assert_eq!(indices, (0..retained.len()).collect::<Vec<_>>());
        }

        /// The tag-filter machinery never renames a row it retains: keeping
        /// every row leaves each allocated label unchanged.
        ///
        /// A drop-a-row filter is covered separately by
        /// `tag_filter_keeps_the_surviving_rows_label`; this property exercises
        /// the retain path over arbitrary inputs, including empty rows.
        #[test]
        fn filtering_never_renames_surviving_rows(
            cells in proptest::collection::vec(any::<String>(), 1..8),
        ) {
            let table = extract(&outline(&cells));
            let before: Vec<String> =
                table.rows.iter().filter_map(|row| row.as_case().map(|(l, _)| l.to_owned())).collect();

            let mut filtered = table.clone();
            prop_assert!(filtered.retain_rows_by_tags(|_| true), "keeping every row must succeed");
            let after: Vec<String> =
                filtered.rows.iter().filter_map(|row| row.as_case().map(|(l, _)| l.to_owned())).collect();

            prop_assert_eq!(
                &after,
                &before,
                "retaining every row must not rename any allocated label",
            );
        }
    }
}
