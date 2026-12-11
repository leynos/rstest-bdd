//! Unit tests for source-level docstring normalization.

use proptest::prelude::*;
use rstest::rstest;

#[path = "tests/support.rs"]
mod support;

use support::{
    BODY,
    DocstringCase,
    FirstLine,
    INVALID_TOKEN_CHARS,
    Parameters,
    SameLineCase,
    Separator,
    Source,
    TAB_ONLY_BODY,
    Token,
    all_step_docstrings,
    parse_docstring,
};

use super::strip_media_type_from_source;

#[rstest]
#[case::json(DocstringCase { delimiter_line: "\"\"\"json", body: Some(BODY) })]
#[case::mime(DocstringCase { delimiter_line: "\"\"\"application/vnd.api+json", body: Some(BODY) })]
#[case::json_without_body(DocstringCase { delimiter_line: "\"\"\"json", body: Some("") })]
#[case::parameterized(DocstringCase {
    delimiter_line: "\"\"\"application/json; charset=utf-8",
    body: Some(BODY),
})]
#[case::tab_only_whitespace_line(DocstringCase {
    delimiter_line: "\"\"\"json",
    body: Some(TAB_ONLY_BODY),
})]
fn annotated_docstrings_match_bare_ones(
    #[case] case: DocstringCase<'static>,
) -> Result<(), String> {
    let bare = parse_docstring(DocstringCase {
        delimiter_line: "\"\"\"",
        body: case.body,
    })?;
    let annotated = parse_docstring(case)?;
    assert!(
        bare.starts_with('\n') && bare.ends_with('\n'),
        "the bare form must start and end with a newline: {bare:?}"
    );
    assert_eq!(
        annotated, bare,
        concat!(
            "the {} form must parse to the bare form: ",
            "annotated={:?}, bare={:?}"
        ),
        case.delimiter_line, annotated, bare
    );
    Ok(())
}

#[test]
fn bare_docstrings_are_unchanged() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let rewritten = strip_media_type_from_source(source).expect("a bare feature must parse");
    assert_eq!(
        rewritten, source,
        "a bare docstring source must be returned unchanged"
    );
}

#[rstest]
#[case::prose(FirstLine("not a token\n"))]
#[case::punctuated(FirstLine("{\"inline\": true}\n"))]
#[case::parameters_without_media_type(FirstLine("; charset=utf-8\n"))]
fn other_first_lines_are_kept(#[case] first_line: FirstLine<'static>) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"{}",
            "      body\n",
            "      \"\"\"\n",
        ),
        first_line.0,
    );
    let rewritten =
        strip_media_type_from_source(&source).expect("the generated feature must parse");
    assert_eq!(
        rewritten, source,
        "a non-media-type first line must be preserved: {:?}",
        first_line.0
    );
}

#[rstest]
#[case::word(SameLineCase { delimiter_line: "\"\"\"hello\"\"\"", expected: "hello" })]
#[case::token(SameLineCase { delimiter_line: "\"\"\"json\"\"\"", expected: "json" })]
#[case::number(SameLineCase { delimiter_line: "\"\"\"42\"\"\"", expected: "42" })]
#[case::empty(SameLineCase { delimiter_line: "\"\"\"\"\"\"", expected: "" })]
fn same_line_docstrings_keep_their_content(
    #[case] case: SameLineCase<'static>,
) -> Result<(), String> {
    let parsed = parse_docstring(DocstringCase {
        delimiter_line: case.delimiter_line,
        body: None,
    })?;
    assert_eq!(
        parsed, case.expected,
        concat!(
            "a same-line docstring is content, not an annotation: ",
            "line={:?}, parsed={:?}, expected={:?}"
        ),
        case.delimiter_line, parsed, case.expected
    );
    Ok(())
}

#[rstest]
#[case::blank_line(Separator("\n"))]
#[case::comment_line(Separator("      # note\n"))]
fn lines_between_a_step_and_its_opener_are_skipped(
    #[case] separator: Separator<'static>,
) -> Result<(), String> {
    let annotated = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "{}",
            "      \"\"\"json\n",
            "      body\n",
            "      \"\"\"\n",
        ),
        separator.0,
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    let annotated_docstrings = all_step_docstrings(Source(&annotated))?;
    assert_eq!(
        annotated_docstrings,
        vec![Some("\nbody\n".to_owned())],
        concat!(
            "the step must carry the dedented body after a {:?} separator: ",
            "docstrings={:?}"
        ),
        separator.0,
        annotated_docstrings
    );
    assert_eq!(
        annotated_docstrings,
        all_step_docstrings(Source(&bare))?,
        "the annotated opener must rewrite to the bare form"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A generated media-type annotation parses to the bare form.
    #[test]
    fn generated_annotations_match_the_bare_form(
        token in "[A-Za-z0-9][A-Za-z0-9.+/_-]{0,16}".prop_map(Token),
        parameters in "[A-Za-z0-9=._-]{0,12}".prop_map(Parameters),
    ) {
        let delimiter_line = if parameters.0.is_empty() {
            format!("\"\"\"{}", token.0)
        } else {
            format!("\"\"\"{}; {}", token.0, parameters.0)
        };
        let bare = parse_docstring(DocstringCase {
            delimiter_line: "\"\"\"",
            body: Some(BODY),
        })
        .expect("the bare form must parse");
        let annotated = parse_docstring(DocstringCase {
            delimiter_line: &delimiter_line,
            body: Some(BODY),
        })
        .expect("the annotated form must parse");
        prop_assert_eq!(
            annotated,
            bare,
            "the {} form must parse to the bare form",
            delimiter_line
        );
    }

    /// A suffix outside the token grammar is left in the source.
    #[test]
    fn out_of_grammar_first_lines_are_unchanged(
        first in "[A-Za-z0-9]".prop_map(Token),
        middle in "[A-Za-z0-9.+/_-]{0,8}".prop_map(Token),
        invalid in prop::sample::select(INVALID_TOKEN_CHARS.to_vec()),
        at_start in any::<bool>(),
    ) {
        let token = if at_start {
            format!("{invalid}{}", middle.0)
        } else {
            format!("{}{}{invalid}tail", first.0, middle.0)
        };
        let source = format!(
            "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"{token}\n      body\n      \"\"\"\n"
        );
        let rewritten = strip_media_type_from_source(&source)
            .expect("the generated feature must parse");
        prop_assert_eq!(
            rewritten,
            source.clone(),
            "a suffix outside the media-type grammar must be preserved"
        );
    }
}

#[test]
fn comment_containing_a_delimiter_does_not_close_the_docstring() -> Result<(), String> {
    let annotated = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      # \"\"\"\n",
        "      \"\"\"\n",
        "    And a second step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    assert_eq!(
        all_step_docstrings(Source(annotated))?,
        all_step_docstrings(Source(&bare))?,
        concat!(
            "a delimiter inside a comment must not close the docstring ",
            "or hide the next annotation"
        )
    );
    Ok(())
}

#[test]
fn description_line_with_a_delimiter_is_not_an_opener() -> Result<(), String> {
    let annotated = concat!(
        "Feature: f\n",
        "  \"\"\"example\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    assert_eq!(
        all_step_docstrings(Source(annotated))?,
        all_step_docstrings(Source(&bare))?,
        "a delimiter-prefixed description line must not be treated as an opener"
    );
    Ok(())
}

#[test]
fn background_annotations_match_the_bare_form() -> Result<(), String> {
    let annotated = concat!(
        "Feature: f\n",
        "  Background:\n",
        "    Given a background step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
        "  Scenario: s\n",
        "    Given a scenario step\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    assert_eq!(
        all_step_docstrings(Source(annotated))?,
        all_step_docstrings(Source(&bare))?,
        "an annotated background docstring must parse to the bare form"
    );
    Ok(())
}

#[test]
fn rule_annotations_match_the_bare_form() -> Result<(), String> {
    let annotated = concat!(
        "Feature: f\n",
        "  Rule: r\n",
        "    Background:\n",
        "      Given a rule background step\n",
        "        \"\"\"json\n",
        "        body\n",
        "        \"\"\"\n",
        "    Scenario: s\n",
        "      Given a rule scenario step\n",
        "        \"\"\"json\n",
        "        body\n",
        "        \"\"\"\n",
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    assert_eq!(
        all_step_docstrings(Source(annotated))?,
        all_step_docstrings(Source(&bare))?,
        "annotated rule background and scenario docstrings must parse to the bare form"
    );
    Ok(())
}

#[test]
fn unparsable_source_reports_the_parser_error() {
    let error = strip_media_type_from_source("not a feature")
        .expect_err("an unparsable source must return the parser error");
    assert!(
        !error.to_string().is_empty(),
        "the parser error must carry a diagnostic: {error:?}"
    );
}
