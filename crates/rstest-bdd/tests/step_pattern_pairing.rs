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

/// The fixture source whose real macro expansions the test observes.
const FIXTURE_SOURCE: &str =
    include_str!("../../rstest-bdd-server/tests/fixtures/step_pattern_pairing.rs");

/// Return the one-based source lines of the step attribute and function item
/// declaration for `function`.
///
/// The fixture gives every step function a single-line signature. Only the
/// `#[given]`, `#[when]`, and `#[then]` attributes are step attributes, so an
/// intervening `#[expect]` attribute is ignored.
fn source_lines(function: &str) -> (u32, u32) {
    let mut step_attribute = None;
    for (index, line) in FIXTURE_SOURCE.lines().enumerate() {
        let trimmed = line.trim_start();
        let line_number = u32::try_from(index + 1).ok();
        if ["#[given", "#[when", "#[then"]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
        {
            step_attribute = line_number;
        }
        if trimmed.starts_with(&format!("fn {function}(")) {
            let Some(declaration) = line_number else {
                panic!("fixture function `{function}` line {index} does not fit in u32");
            };
            let Some(attribute) = step_attribute else {
                panic!("fixture function `{function}` has no step attribute");
            };
            return (attribute, declaration);
        }
    }
    panic!("fixture function `{function}` not found");
}

/// Every expected function occupies distinct attribute and declaration lines.
fn assert_source_lines_are_distinct() {
    let mut seen = std::collections::HashSet::new();
    for (_, function, _) in EXPECTED {
        let (attribute, declaration) = source_lines(function);
        for line in [attribute, declaration] {
            assert!(
                seen.insert(line),
                "fixture function `{function}` shares source line {line} with another function"
            );
        }
    }
}

#[test]
fn macros_register_the_expected_patterns() {
    assert_source_lines_are_distinct();
    let registered: Vec<(StepKeyword, &str, u32)> = iter::<Step>
        .into_iter()
        .map(|step| (step.keyword, step.pattern.as_str(), step.line))
        .collect();
    let mut seen = std::collections::HashSet::new();
    for (keyword, function, pattern) in EXPECTED {
        let keyword = runtime_keyword(keyword);
        let (attribute, declaration) = source_lines(function);
        let matched: Vec<u32> = registered
            .iter()
            .filter(|(k, p, _)| *k == keyword && *p == *pattern)
            .map(|(_, _, line)| *line)
            .collect();
        let Some(&matched_line) = matched.first() else {
            panic!(
                "macro registration for `{function}` ({keyword:?} `{pattern}`) is missing; registered: {registered:?}"
            );
        };
        assert_eq!(
            matched.len(),
            1,
            "macro registration for `{function}` ({keyword:?} `{pattern}`) must be unique; registered: {registered:?}"
        );
        assert!(
            matched_line == attribute || matched_line == declaration,
            "macro registration for `{function}` ({keyword:?} `{pattern}`) came from line {matched_line}; expected its step attribute line {attribute} or declaration line {declaration}; registered: {registered:?}"
        );
        assert!(
            seen.insert((keyword, pattern)),
            "duplicate expected entry for {keyword:?} `{pattern}`"
        );
    }
}

#[scenario(path = "tests/features/step_pattern_pairing.feature", index = 0)]
fn step_pattern_pairing_scalar_scenario() {}

#[scenario(path = "tests/features/step_pattern_pairing.feature", index = 1)]
fn step_pattern_pairing_docstring_table_scenario() {}

#[scenario(path = "tests/features/step_pattern_pairing.feature", index = 2)]
fn step_pattern_pairing_inferred_scenario() {}
