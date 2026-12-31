//! Differential pairing between real macro expansion and server indexing.
//!
//! The fixture in `fixtures/step_pattern_pairing.rs` expands through the real
//! `rstest-bdd` step macros inside `crates/rstest-bdd/tests/step_pattern_pairing.rs`
//! and is compared there against the independent registration table in this
//! test file. This test indexes the same fixture through the server and checks
//! the same table, so both frontends are compared against one table.

use std::path::PathBuf;

use rstest_bdd_server::indexing::index_rust_source;

const FIXTURE_SOURCE: &str = include_str!("fixtures/step_pattern_pairing.rs");

/// The independent expected registration table: keyword, function name and the
/// pattern the real macro must register and the server must index.
const EXPECTED: &[(&str, &str, &str)] = &[
    ("Given", "user_logs_in", "user logs in"),
    ("When", "r#type_logs_in", "type logs in"),
    ("When", "explicit_empty_literal_is_respected", ""),
    (
        "Then",
        "whitespace_only_attribute_is_inferred",
        "whitespace only attribute is inferred",
    ),
    ("Then", "explicit_text_is_kept", "explicit text is kept "),
    ("Given", "_leading_underscore", " leading underscore"),
    ("When", "trailing_underscore_", "trailing underscore "),
    ("Then", "r#match", "match"),
    (
        "Then",
        "repeated_placeholder",
        "the count is {count:u32} and {count:u32}",
    ),
    ("Given", "explicit_from_binding", "explicit {count} binding"),
    ("Given", "underscore_parameter", "the {colour} apple"),
    ("Given", "double_underscore_parameter", "the {_shape} pear"),
    ("When", "bundle_parameter", "with {count:u32} and {colour}"),
    ("Given", "docstring_step", "the docstring step:"),
    ("Given", "table_step", "the table step:"),
];

#[test]
fn server_index_matches_expected_registration_table() {
    let result = index_rust_source(PathBuf::from("step_pattern_pairing.rs"), FIXTURE_SOURCE)
        .expect("fixture source should parse and index");
    assert!(
        result.diagnostics.is_empty(),
        "fixture indexing should be diagnostic-free: {:?}",
        result.diagnostics
    );
    let indexed: Vec<(String, String, String)> = result
        .step_definitions
        .iter()
        .map(|step| {
            let keyword = match step.keyword {
                gherkin::StepType::Given => "Given",
                gherkin::StepType::When => "When",
                gherkin::StepType::Then => "Then",
            };
            (
                keyword.to_owned(),
                step.function.name.clone(),
                step.pattern.clone(),
            )
        })
        .collect();
    let expected: Vec<(String, String, String)> = EXPECTED
        .iter()
        .map(|(keyword, name, pattern)| {
            (
                (*keyword).to_owned(),
                (*name).to_owned(),
                (*pattern).to_owned(),
            )
        })
        .collect();
    assert_eq!(
        indexed, expected,
        "the server index must match the independent macro registration table"
    );
}
