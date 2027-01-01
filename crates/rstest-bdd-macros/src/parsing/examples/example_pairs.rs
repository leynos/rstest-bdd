//! Tests for rendering Examples rows as diagnostic pairs.
//!
//! These cases pin the header order and escaping used by the failure-context
//! block, which carries one `header = "value"` pair per Examples column.

use gherkin::{Feature, GherkinEnv};

use crate::parsing::examples::{extract_examples, format_example_pairs};

#[test]
fn example_pairs_quote_escape_values_and_keep_header_order() {
    let headers = vec!["plan".to_owned(), "note".to_owned(), "count".to_owned()];
    let cells = vec![
        "pro".to_owned(),
        "say \"hi\"\nnow".to_owned(),
        "1".to_owned(),
    ];

    let rendered = format_example_pairs(&headers, &cells);

    assert_eq!(
        rendered, "plan = \"pro\", note = \"say \\\"hi\\\"\\nnow\", count = \"1\"",
        "pairs must follow header order and escape values as single-line Rust literals",
    );
}

#[test]
fn example_pairs_escape_control_characters_in_headers() {
    let headers = vec!["note\nkind".to_owned(), "plan".to_owned()];
    let cells = vec!["1".to_owned(), "pro".to_owned()];

    let rendered = format_example_pairs(&headers, &cells);

    assert_eq!(
        rendered, "note\\nkind = \"1\", plan = \"pro\"",
        "control characters in decoded headers must be escaped without quoting ordinary headers",
    );
}

#[test]
fn example_pairs_escape_escaped_newlines_from_gherkin_headers() {
    let feature = Feature::parse(
        concat!(
            "Feature: escaped headers\n",
            "  Scenario Outline: outline\n",
            "    Given the value <value> is accepted\n",
            "    Examples:\n",
            "      | note\\nkind | value |\n",
            "      | first      | 1     |\n",
        ),
        GherkinEnv::default(),
    )
    .expect("fixture feature should parse");
    let scenario = feature
        .scenarios
        .first()
        .expect("fixture feature should contain a scenario");
    let table = extract_examples(scenario, &[])
        .expect("examples extraction should succeed")
        .expect("scenario outline should have an examples table");
    let (block, row) = table
        .cases_with_headers()
        .next()
        .expect("fixture outline should contain one case");

    let rendered = format_example_pairs(&block.headers, row.cells());

    assert_eq!(
        rendered, "note\\nkind = \"first\", value = \"1\"",
        "a Gherkin-escaped newline in a header must stay on one diagnostic line",
    );
}
