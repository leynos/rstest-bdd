//! Unit tests for source-level docstring normalization.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;
use rstest::rstest;

#[path = "tests/support.rs"]
mod support;

use support::{
    BACKGROUND_SOURCE,
    BACKTICK_COMMENT_CLOSER_SOURCE,
    BODY,
    CLOSER_AFTER_BODY_SOURCE,
    CLOSER_AT_SOURCE_END_SOURCE,
    CLOSER_BEFORE_NEXT_STEP_SOURCE,
    CLOSER_BEFORE_TABLE_SOURCE,
    COMMENT_SOURCE,
    CRLF_SOURCE,
    DESCRIPTION_SOURCE,
    DocstringCase,
    FirstLine,
    INVALID_CLOSER_SOURCE,
    INVALID_TOKEN_CHARS,
    Parameters,
    RULE_SOURCE,
    SameLineCase,
    Separator,
    Source,
    SourceCase,
    TAB_ONLY_BODY,
    Token,
    all_step_docstrings,
    assert_annotation_removed,
    first_docstring,
    parse_docstring,
    rewrite_and_compare,
};

use super::{DocStringScanError, StripError, strip_media_type_from_source};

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
#[case::padded_before(DocstringCase {
    delimiter_line: "\"\"\" json",
    body: Some(BODY),
})]
#[case::padded_after(DocstringCase {
    delimiter_line: "\"\"\"json ",
    body: Some(BODY),
})]
#[case::padded_parameterized(DocstringCase {
    delimiter_line: "\"\"\" application/json ; charset=utf-8",
    body: Some(BODY),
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
#[case::leading_dash(FirstLine("-json\n"))]
#[case::leading_dot(FirstLine(".hidden\n"))]
#[case::leading_plus(FirstLine("+1\n"))]
#[case::leading_underscore(FirstLine("_x\n"))]
#[case::leading_slash(FirstLine("/a\n"))]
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
        leading in prop::sample::select(vec!['-', '.', '+', '_', '/']),
        at_start in any::<bool>(),
    ) {
        let token = if at_start {
            format!("{leading}{}", middle.0)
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

/// The pinned parser's closing-fence rules agree with the shared locator:
/// a closer after body text, with a trailing comment, or at the source end
/// rewrites the annotation away and the rewritten source parses to the bare
/// body. The expected body is the one the pinned `gherkin` parser gives the
/// already-bare twin.
#[rstest]
#[case::closer_after_body(CLOSER_AFTER_BODY_SOURCE)]
#[case::backtick_comment_closer(BACKTICK_COMMENT_CLOSER_SOURCE)]
#[case::closer_at_source_end(CLOSER_AT_SOURCE_END_SOURCE)]
#[case::closer_before_next_step(CLOSER_BEFORE_NEXT_STEP_SOURCE)]
#[case::closer_before_table(CLOSER_BEFORE_TABLE_SOURCE)]
fn parser_accepted_closing_shapes_rewrite_to_the_bare_parse(
    #[case] annotated: &'static str,
) -> Result<(), String> {
    let bare = annotated
        .replace("\"\"\"json", "\"\"\"")
        .replace("```json", "```");
    let bare_doc = first_docstring(
        &Feature::parse(&bare, GherkinEnv::default())
            .map_err(|error| format!("the bare twin must parse: {error}"))?,
    )?;
    let rewritten = strip_media_type_from_source(annotated)
        .map_err(|error| format!("the annotated source must rewrite: {error}"))?;
    assert_eq!(rewritten, bare, "only the annotation bytes are removed");
    let rewritten_doc = first_docstring(
        &Feature::parse(&rewritten, GherkinEnv::default())
            .map_err(|error| format!("the rewritten source must parse: {error}"))?,
    )?;
    assert_eq!(
        rewritten_doc, bare_doc,
        "the rewritten source must parse to the bare twin's body"
    );
    Ok(())
}

#[test]
fn a_closing_fence_with_trailing_text_reports_the_parser_error() {
    let error = strip_media_type_from_source(INVALID_CLOSER_SOURCE)
        .expect_err("the pinned parser rejects a closing fence with trailing text");
    assert!(
        matches!(error, StripError::Parse(_)),
        "the parser's rejection surfaces as a parse error, got {error:?}"
    );
    // The shared locator reports the same first fence as invalid rather than
    // skipping it for the later line.
    let feature = Feature::parse(INVALID_CLOSER_SOURCE, GherkinEnv::default());
    assert!(feature.is_err(), "the parser rejects the fixture");
    let offset = INVALID_CLOSER_SOURCE
        .find("body\"\"\"")
        .expect("the body fence is present")
        + "body".len();
    let start = INVALID_CLOSER_SOURCE
        .find("Given a step")
        .and_then(|step| {
            INVALID_CLOSER_SOURCE
                .get(step..)?
                .find('\n')
                .map(|i| step + i + 1)
        })
        .expect("the step line ending");
    let located = rstest_bdd_patterns::docstring::locate(
        INVALID_CLOSER_SOURCE,
        start..INVALID_CLOSER_SOURCE.len(),
    );
    assert!(
        matches!(
            located,
            Err(DocStringScanError::InvalidClosingFence { offset: actual, .. }) if actual == offset
        ),
        "the first fence candidate is invalid, not skipped: {located:?}"
    );
}

#[rstest]
#[case::comment(SourceCase { annotated: COMMENT_SOURCE, kept: None })]
#[case::description(SourceCase {
    annotated: DESCRIPTION_SOURCE,
    kept: Some("  \"\"\"example\n"),
})]
#[case::crlf(SourceCase {
    annotated: CRLF_SOURCE,
    kept: Some("      \"\"\"\r\n"),
})]
#[case::background(SourceCase { annotated: BACKGROUND_SOURCE, kept: None })]
#[case::rule(SourceCase { annotated: RULE_SOURCE, kept: None })]
fn source_edges_rewrite_to_the_bare_form(#[case] case: SourceCase<'static>) -> Result<(), String> {
    let rewritten = rewrite_and_compare(case.annotated)?;
    if let Some(kept) = case.kept {
        assert!(
            rewritten.contains(kept),
            "the rewritten source must keep {kept:?}: {rewritten:?}"
        );
    }
    assert_annotation_removed(&rewritten);
    Ok(())
}

#[path = "tests/loader.rs"]
mod loader;
