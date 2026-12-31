//! Differential pairing between real macro expansion and server indexing.
//!
//! The fixture in `crates/rstest-bdd-server/tests/fixtures/step_pattern_pairing.rs`
//! is included here so its `#[given]`, `#[when]`, and `#[then]` attributes
//! expand through the real proc macros and register at runtime. The scenarios
//! then execute those registered steps, and the inventory entries are compared
//! against the same independent registration table the server index test in
//! `crates/rstest-bdd-server/tests/step_pattern_pairing.rs` checks.

#[path = "../../rstest-bdd-server/tests/fixtures/step_pattern_pairing.rs"]
mod fixture;

use rstest_bdd::{Step, StepKeyword, iter};
use rstest_bdd_macros::scenario;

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

/// Map the expected keyword spelling to the runtime keyword.
fn runtime_keyword(spelling: &str) -> StepKeyword {
    match spelling {
        "Given" => StepKeyword::Given,
        "When" => StepKeyword::When,
        "Then" => StepKeyword::Then,
        other => panic!("unexpected keyword in expected table: {other}"),
    }
}

#[test]
fn macros_register_the_expected_patterns() {
    let registered: Vec<(StepKeyword, &str)> = iter::<Step>
        .into_iter()
        .map(|step| (step.keyword, step.pattern.as_str()))
        .collect();
    for (keyword, _, pattern) in EXPECTED {
        let keyword = runtime_keyword(keyword);
        assert!(
            registered
                .iter()
                .any(|(k, p)| *k == keyword && *p == *pattern),
            "macro registration is missing {keyword:?} `{pattern}`; registered: {registered:?}"
        );
    }
}

#[scenario(path = "tests/features/step_pattern_pairing.feature")]
fn step_pattern_pairing_scenario() {}
