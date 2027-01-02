//! Tests for example table extraction, naming, and tag filtering.
//!
//! The suite covers the fixed naming and filtering contract with readable
//! examples. The dense-index and label-stability invariants over arbitrary
//! inputs live in the `properties` submodule, and the rendered-title cases in
//! `display_names`.

use gherkin::{Examples, LineCol, Scenario, Span, Table};

use super::{ExampleTable, extract_examples, get_first_examples_table};
use crate::parsing::tags::TagExpression;

/// One generated outline case: its row cells and effective tags.
type OutlineCase = (Vec<String>, Vec<String>);

/// A parsed fixture feature plus the base tags its rows inherit.
#[derive(Clone, Copy)]
struct TagFixture<'a> {
    /// The feature text to parse.
    feature_text: &'a str,
    /// Feature and scenario tags applied to every row.
    base_tags: &'a [&'a str],
}

/// Parse a feature and return each generated case's row and effective tags.
fn outline_cases(fixture: TagFixture<'_>) -> Vec<OutlineCase> {
    let TagFixture {
        feature_text,
        base_tags,
    } = fixture;
    let feature = gherkin::Feature::parse(feature_text, gherkin::GherkinEnv::default())
        .expect("fixture feature should parse");
    let scenario = feature
        .scenarios
        .first()
        .expect("fixture feature should contain a scenario");
    let base_tags: Vec<String> = base_tags.iter().map(|tag| (*tag).to_owned()).collect();
    let table = extract_examples(scenario, &base_tags)
        .expect("examples extraction should succeed")
        .expect("scenario outline should have an examples table");
    table
        .cases()
        .map(|(row, tags)| (row.to_vec(), tags.to_vec()))
        .collect()
}

#[test]
fn cases_pair_each_row_with_its_own_examples_tags() {
    let cases = outline_cases(TagFixture {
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
    });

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
fn cases_skip_all_empty_rows_without_shifting_indices() {
    let cases = outline_cases(TagFixture {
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
    });

    assert_eq!(
        cases,
        vec![
            (vec!["preview".to_owned()], vec!["@block".to_owned()]),
            (vec!["stable".to_owned()], vec!["@block".to_owned()]),
        ],
        "an all-empty row generates no case and must not create an index gap",
    );
}

/// Build a scenario with every field empty.
pub(super) fn empty_scenario() -> Scenario {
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

/// A scenario title under construction.
///
/// Wrapping the title keeps these builders from taking bare strings, so the
/// test module stays below `CodeScene`'s string-argument threshold and the
/// parameter names read as the domain concept they carry.
pub(super) struct Title<'a>(pub(super) &'a str);

/// Build an outline carrying only its title and no Examples blocks.
pub(super) fn scenario_outline_without_examples(title: &Title<'_>) -> Scenario {
    Scenario {
        keyword: "Scenario Outline".into(),
        name: title.0.to_owned(),
        ..empty_scenario()
    }
}

/// One Examples block: optional name, tags, and the table's string rows.
pub(super) struct Block<'a> {
    /// Optional `Examples:` name.
    pub(super) name: Option<&'a str>,
    /// Tags attached to the block.
    pub(super) tags: &'a [&'a str],
    /// Header row followed by data rows.
    pub(super) rows: &'a [&'a [&'a str]],
}

/// Build a Gherkin table from string rows.
pub(super) fn table(rows: &[&[&str]]) -> Table {
    Table {
        rows: rows
            .iter()
            .map(|row| row.iter().copied().map(str::to_owned).collect())
            .collect(),
        span: Span { start: 0, end: 0 },
        position: LineCol { line: 0, col: 0 },
    }
}

/// Build one unnamed, untagged Examples block.
pub(super) fn examples(rows: &[&[&str]]) -> Examples {
    block(&Block {
        name: None,
        tags: &[],
        rows,
    })
}

/// Build one Examples block from its name, tags, and rows.
pub(super) fn block(spec: &Block<'_>) -> Examples {
    Examples {
        keyword: "Examples".to_owned(),
        name: spec.name.map(str::to_owned),
        description: None,
        table: Some(table(spec.rows)),
        tags: spec.tags.iter().copied().map(str::to_owned).collect(),
        span: Span { start: 0, end: 0 },
        position: LineCol { line: 0, col: 0 },
    }
}

/// Build an outline containing the supplied Examples blocks.
pub(super) fn scenario_with(examples: Vec<Examples>) -> Scenario {
    Scenario {
        keyword: "Scenario Outline".into(),
        name: "outline".into(),
        examples,
        ..empty_scenario()
    }
}

/// Build an outline with the given declaration title and Examples blocks.
pub(super) fn scenario_named(title: &Title<'_>, examples: Vec<Examples>) -> Scenario {
    Scenario {
        name: title.0.to_owned(),
        ..scenario_with(examples)
    }
}

/// Extract a table, failing the test when extraction reports an error.
pub(super) fn extract(scenario: &Scenario) -> ExampleTable {
    let Ok(Some(table)) = extract_examples(scenario, &[]) else {
        panic!("outline should produce an examples table");
    };
    table
}

/// The case label of every row, with `None` for all-empty rows.
pub(super) fn labels(table: &ExampleTable) -> Vec<Option<&str>> {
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
    let data = crate::parsing::feature::extract_scenario_steps_from_feature(&feature, Some(0))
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
    let scenario = scenario_outline_without_examples(&Title("outline without examples"));

    let tokens = get_first_examples_table(&scenario).expect_err("expected missing examples error");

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
        block(&Block {
            name: Some("Alpha"),
            tags: &[],
            rows: &[&["label"], &["basic"], &[""], &["pro"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@slow"],
            rows: &[&["label"], &["same"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@fast"],
            rows: &[&["label"], &["same"]],
        }),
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
        block(&Block {
            name: Some("Repeated"),
            tags: &["@slow"],
            rows: &[&["label"], &["same"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@fast"],
            rows: &[&["label"], &["same"]],
        }),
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
    let scenario = scenario_with(vec![block(&Block {
        name: Some("Only"),
        tags: &["@fast"],
        rows: &[&["label"], &["same"]],
    })]);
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

/// Extract an outline whose single block has `rows` and return the validation
/// diagnostic.
fn width_error(rows: &[&[&str]]) -> String {
    let scenario = scenario_with(vec![block(&Block {
        name: Some("Data"),
        tags: &[],
        rows,
    })]);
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

mod properties;

mod display_names;
mod example_pairs;
