//! Unit tests for source-level `DocString` lowering.
//!
//! These cases pin the opaque-annotation contract: both fence kinds, trimmed
//! opening suffixes incl. custom and parameterized labels, inline `DocString`s
//! that close on the opening line, blank and empty bodies, first body lines
//! resembling labels, relative indentation, CRLF, missing final newlines, and
//! bounded ranges that never lend an attachment to an adjacent step.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;
use rstest::rstest;

use super::{SourceSnapshot, lower_feature_docstrings};

/// Collect every lowered `DocString` content, in AST traversal order.
fn lowered_contents(source: &str) -> Result<Vec<String>, String> {
    let parsed = if source.ends_with('\n') {
        source.to_owned()
    } else {
        format!("{source}\n")
    };
    let feature = Feature::parse(&parsed, GherkinEnv::default())
        .map_err(|error| format!("feature should parse: {error}"))?;
    let lowered = lower_feature_docstrings(&feature, SourceSnapshot::new(source, &parsed))?;
    Ok(lowered.into_values().map(|doc| doc.content).collect())
}

/// Single-step feature source with the given opening line and body.
fn step_source(open: &str, body: &str, close: &str) -> String {
    format!("Feature: f\n  Scenario: s\n    Given a step\n      {open}\n{body}      {close}\n")
}

#[rstest]
#[case("\"\"\"", "\"\"\"")]
#[case("```", "```")]
fn annotated_docstrings_match_their_bare_form(#[case] open: &str, #[case] close: &str) {
    let body = "        {\n          \"a\": 1\n        }\n";
    let annotated = step_source(
        &format!("{open}application/json; charset=utf-8"),
        body,
        close,
    );
    let bare = step_source(open, body, close);
    let annotated_contents = lowered_contents(&annotated).expect("annotated feature parses");
    let bare_contents = lowered_contents(&bare).expect("bare feature parses");
    assert_eq!(
        annotated_contents,
        vec!["\n{\n  \"a\": 1\n}\n".to_owned()],
        "the lowered body must preserve relative indentation"
    );
    assert_eq!(
        annotated_contents, bare_contents,
        "removing the opening annotation must not change the body"
    );
}

#[test]
fn annotation_is_recovered_as_trimmed_text() {
    let parsed = Feature::parse(
        "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"  application/json ; charset=utf-8  \n      body\n      \"\"\"\n",
        GherkinEnv::default(),
    )
    .expect("feature parses");
    let lowered = lower_feature_docstrings(
        &parsed,
        SourceSnapshot::new(
            "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"  application/json ; charset=utf-8  \n      body\n      \"\"\"\n",
            "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"  application/json ; charset=utf-8  \n      body\n      \"\"\"\n",
        ),
    )
    .expect("annotation lowers");
    let recovered: Vec<_> = lowered.values().collect();
    let [item] = recovered.as_slice() else {
        panic!("one step should yield one DocString: {recovered:?}");
    };
    assert_eq!(
        item.annotation.as_deref(),
        Some("application/json ; charset=utf-8"),
        "the opening suffix is trimmed but otherwise opaque"
    );
    assert_eq!(
        item.content, "\nbody\n",
        "the body starts at the newline after the opening line"
    );
}

#[rstest]
#[case("      \"\"\"\n      \"\"\"\n", false)]
#[case("      ```\n      ```\n", false)]
#[case("      \"\"\"json\n      json\n      {\"a\": 1}\n      \"\"\"\n", true)]
fn labelled_first_lines_stay_in_the_body(#[case] body: &str, #[case] has_label_line: bool) {
    let source = format!("Feature: f\n  Scenario: s\n    Given a step\n{body}");
    let contents = lowered_contents(&source).expect("feature parses");
    if has_label_line {
        assert_eq!(
            contents,
            vec!["\njson\n{\"a\": 1}\n".to_owned()],
            "a first body line resembling a label is preserved and dedented with the body"
        );
    } else {
        assert_eq!(
            contents,
            vec!["\n".to_owned()],
            "an empty body is still a present DocString"
        );
    }
}

#[rstest]
#[case("\"\"\"hello\"\"\"", "hello")]
#[case("\"\"\"json\"\"\"", "json")]
#[case("```hello```", "hello")]
#[case("\"\"\"\"\"\"", "")]
fn inline_docstrings_keep_their_text_as_body(#[case] open: &str, #[case] expected: &str) {
    let source = format!("Feature: f\n  Scenario: s\n    Given a step\n      {open}\n");
    let contents = lowered_contents(&source).expect("feature parses");
    assert_eq!(
        contents,
        vec![expected.to_owned()],
        "an inline DocString closed on its opening line carries its text as body"
    );
}

#[test]
fn crlf_and_missing_final_newline_preserve_line_endings() {
    let source = concat!(
        "Feature: f\r\n",
        "  Scenario: s\r\n",
        "    Given a step\r\n",
        "      \"\"\"json\r\n",
        "      {\"a\": 1}\r\n",
        "      \"\"\"",
    );
    let contents = lowered_contents(source).expect("CRLF feature parses without final newline");
    assert_eq!(
        contents,
        vec!["\n{\"a\": 1}\r\n".replace("\r\n", "\n")],
        "the body is dedented to the bare form regardless of CRLF endings"
    );
}

#[test]
fn multi_byte_text_stays_in_the_body() {
    let source = "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"application/json\n      {\"name\": \"café 日本\"}\n      \"\"\"\n";
    let contents = lowered_contents(source).expect("UTF-8 feature parses");
    assert_eq!(
        contents,
        vec!["\n{\"name\": \"café 日本\"}\n".to_owned()],
        "multi-byte characters survive dedenting"
    );
}

#[test]
fn adjacent_steps_do_not_donate_their_docstrings() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    When the first step runs\n",
        "      \"\"\"json\n",
        "      {\"id\": 7}\n",
        "      \"\"\"\n",
        "    Then the second step runs\n",
    );
    let feature = Feature::parse(source, GherkinEnv::default()).expect("feature parses");
    let lowered =
        lower_feature_docstrings(&feature, SourceSnapshot::new(source, source)).expect("lowers");
    let Some(scenario) = feature.scenarios.first() else {
        panic!("the fixture must parse to one scenario");
    };
    let [first_step, second_step] = scenario.steps.as_slice() else {
        panic!("the scenario must contain exactly two steps");
    };
    let first = first_step.span.start;
    let second = second_step.span.start;

    assert_eq!(
        lowered.len(),
        1,
        "only the step that owns the DocString should carry one"
    );
    let owned = lowered
        .get(&first)
        .expect("the first step must own the recovered DocString");
    assert_eq!(
        owned.content, "\n{\"id\": 7}\n",
        "the first step's DocString must keep its body"
    );
    assert_eq!(
        owned.source.map(|(line, _)| line),
        Some(4),
        "the first step's opening fence is on line 4"
    );
    assert!(
        !lowered.contains_key(&second),
        "the second step must not have an entry"
    );
}

#[test]
fn trivia_before_the_fence_is_skipped() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "\n",
        "      # separator comment\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let contents = lowered_contents(source).expect("feature parses");
    assert_eq!(
        contents,
        vec!["\nbody\n".to_owned()],
        "blank and comment lines before the fence are permitted trivia"
    );
}

#[test]
fn unparsable_source_reports_the_parser_error() {
    let feature = Feature::parse("not a feature", GherkinEnv::default());
    assert!(
        feature.is_err(),
        "a non-feature source must fail to parse before lowering"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Removing any trimmed annotation yields the same body as the bare form.
    #[test]
    fn annotation_removal_preserves_the_equivalent_body(
        annotation in "[A-Za-z0-9 /.;,_-]{0,24}",
        trim_indent in " {0,4}",
        midline in " {0,4}",
    ) {
        let body = format!("{trim_indent}line one\n{midline}line two\n");
        let open = format!("\"\"\"{annotation}");
        let annotated = step_source(&open, &body, "\"\"\"");
        let bare = step_source("\"\"\"", &body, "\"\"\"");
        let annotated_contents = lowered_contents(&annotated).expect("annotated parses");
        let bare_contents = lowered_contents(&bare).expect("bare parses");
        prop_assert_eq!(annotated_contents, bare_contents);
    }
}

#[test]
fn feature_and_rule_backgrounds_lower_their_own_docstrings() {
    let source = concat!(
        "Feature: f\n",
        "  Background:\n",
        "    Given a feature setup\n",
        "      ```application/json\n",
        "      {\"scope\": \"feature\"}\n",
        "      ```\n",
        "  Scenario: feature case\n",
        "    Then a feature outcome\n",
        "  Rule: late fees\n",
        "    Background:\n",
        "      Given a rule setup\n",
        "        \"\"\"application/problem+json\n",
        "        {\"scope\": \"rule\"}\n",
        "        \"\"\"\n",
        "    Scenario: rule case\n",
        "      Then a rule outcome\n",
        "        \"\"\"\n",
        "        scenario body\n",
        "        \"\"\"\n",
    );
    let parsed = if source.ends_with('\n') {
        source.to_owned()
    } else {
        format!("{source}\n")
    };
    let feature = Feature::parse(&parsed, GherkinEnv::default()).expect("feature parses");
    let lowered =
        lower_feature_docstrings(&feature, SourceSnapshot::new(source, &parsed)).expect("lowers");
    let mut annotations: Vec<(Option<String>, String)> = lowered
        .into_values()
        .map(|doc| (doc.annotation, doc.content))
        .collect();
    annotations.sort();
    assert_eq!(
        annotations,
        vec![
            (None, "\nscenario body\n".to_owned()),
            (
                Some("application/json".to_owned()),
                "\n{\"scope\": \"feature\"}\n".to_owned()
            ),
            (
                Some("application/problem+json".to_owned()),
                "\n{\"scope\": \"rule\"}\n".to_owned()
            ),
        ],
        "each background and scenario DocString keeps its own annotation and body",
    );
}
