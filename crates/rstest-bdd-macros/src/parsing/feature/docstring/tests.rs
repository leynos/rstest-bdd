//! Unit tests for source-level docstring normalization.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The body of the test docstring, as indented in the feature source.
const BODY: &str = concat!("        {\n", "          \"a\": 1\n", "        }\n", "\n",);

/// A body whose whitespace-only line contains a tab.
///
/// `textwrap::dedent` lets this line shorten the prefix to nothing, then
/// empties it. Stripping the parsed value would lose that information;
/// rewriting the source keeps it for the parser.
const TAB_ONLY_BODY: &str = concat!("        a\n", "\t\n", "        b\n",);

/// Characters that cannot appear in a media-type token before `;`.
///
/// Whitespace is deliberately absent: the token is trimmed, so padding
/// spaces around an annotation are valid and stripping is correct.
const INVALID_TOKEN_CHARS: &[char] = &[
    '!', '@', '#', '$', '%', '&', '*', '(', ')', ':', ',', '?', '=', '[', ']', '{', '}', '|', '~',
    'é',
];

/// Parse a one-step feature and return the step's raw `gherkin` docstring.
///
/// `body` is inserted after the delimiter line and closed by the literal
/// `"""` line. When it is `None`, the delimiter line is emitted alone, which
/// covers same-line docstrings.
///
/// # Errors
///
/// Returns a diagnostic string when the generated feature does not parse
/// or the step carries no docstring.
fn parse_docstring(delimiter_line: &str, body: Option<&str>) -> Result<String, String> {
    let content = body.map_or_else(String::new, |body| format!("{body}      \"\"\"\n"));
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      {delimiter_line}\n",
            "{content}",
        ),
        delimiter_line = delimiter_line,
        content = content,
    );
    first_docstring(&parse_feature(&source)?)
}

/// Rewrite the source and parse it.
fn parse_feature(source: &str) -> Result<Feature, String> {
    let rewritten = strip_media_type_from_source(source)
        .map_err(|error| format!("feature should parse: {error}"))?;
    Feature::parse(&rewritten, GherkinEnv::default())
        .map_err(|error| format!("feature should parse: {error}"))
}

/// Return the first step's docstring or a diagnostic.
fn first_docstring(feature: &Feature) -> Result<String, String> {
    feature
        .scenarios
        .first()
        .and_then(|scenario| scenario.steps.first())
        .and_then(|step| step.docstring.clone())
        .ok_or_else(|| "the step should carry a docstring".to_owned())
}

#[rstest]
#[case::json("\"\"\"json", BODY)]
#[case::mime("\"\"\"application/vnd.api+json", BODY)]
#[case::json_without_body("\"\"\"json", "")]
#[case::parameterized("\"\"\"application/json; charset=utf-8", BODY)]
#[case::tab_only_whitespace_line("\"\"\"json", TAB_ONLY_BODY)]
fn annotated_docstrings_match_bare_ones(
    #[case] delimiter_line: &str,
    #[case] body: &str,
) -> Result<(), String> {
    let bare = parse_docstring("\"\"\"", Some(body))?;
    let annotated = parse_docstring(delimiter_line, Some(body))?;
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
        delimiter_line, annotated, bare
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
#[case::prose("not a token\n")]
#[case::punctuated("{\"inline\": true}\n")]
#[case::parameters_without_media_type("; charset=utf-8\n")]
fn other_first_lines_are_kept(#[case] first_line: &str) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"{first_line}",
            "      body\n",
            "      \"\"\"\n",
        ),
        first_line = first_line,
    );
    let rewritten =
        strip_media_type_from_source(&source).expect("the generated feature must parse");
    assert_eq!(
        rewritten, source,
        "a non-media-type first line must be preserved: {first_line:?}"
    );
}

#[test]
fn same_line_annotation_matches_the_same_line_bare_form() -> Result<(), String> {
    let bare = parse_docstring("\"\"\"\"\"\"", None)?;
    let annotated = parse_docstring("\"\"\"json\"\"\"", None)?;
    assert_eq!(
        bare, "",
        "the same-line bare docstring must be empty: {bare:?}"
    );
    assert_eq!(
        annotated, bare,
        concat!(
            "a same-line annotation must parse to the same-line bare form: ",
            "annotated={:?}, bare={:?}"
        ),
        annotated, bare
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A generated media-type annotation parses to the bare form.
    #[test]
    fn generated_annotations_match_the_bare_form(
        token in "[A-Za-z0-9][A-Za-z0-9.+/_-]{0,16}",
        parameters in "[A-Za-z0-9=._-]{0,12}",
    ) {
        let delimiter_line = if parameters.is_empty() {
            format!("\"\"\"{token}")
        } else {
            format!("\"\"\"{token}; {parameters}")
        };
        let bare = parse_docstring("\"\"\"", Some(BODY))
            .expect("the bare form must parse");
        let annotated = parse_docstring(&delimiter_line, Some(BODY))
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
        first in "[A-Za-z0-9]",
        middle in "[A-Za-z0-9.+/_-]{0,8}",
        invalid in prop::sample::select(INVALID_TOKEN_CHARS.to_vec()),
        at_start in any::<bool>(),
    ) {
        let token = if at_start {
            format!("{invalid}{middle}")
        } else {
            format!("{first}{middle}{invalid}tail")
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

/// Return every step docstring, including backgrounds and rule scopes.
fn all_step_docstrings(source: &str) -> Result<Vec<Option<String>>, String> {
    let feature = parse_feature(source)?;
    let mut docstrings = Vec::new();
    if let Some(background) = &feature.background {
        push_docstrings(&background.steps, &mut docstrings);
    }
    for scenario in &feature.scenarios {
        push_docstrings(&scenario.steps, &mut docstrings);
    }
    for rule in &feature.rules {
        if let Some(background) = &rule.background {
            push_docstrings(&background.steps, &mut docstrings);
        }
        for scenario in &rule.scenarios {
            push_docstrings(&scenario.steps, &mut docstrings);
        }
    }
    Ok(docstrings)
}

/// Append each step's docstring to `docstrings`.
fn push_docstrings(steps: &[gherkin::Step], docstrings: &mut Vec<Option<String>>) {
    docstrings.extend(steps.iter().map(|step| step.docstring.clone()));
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
        all_step_docstrings(annotated)?,
        all_step_docstrings(&bare)?,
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
        all_step_docstrings(annotated)?,
        all_step_docstrings(&bare)?,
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
        all_step_docstrings(annotated)?,
        all_step_docstrings(&bare)?,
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
        all_step_docstrings(annotated)?,
        all_step_docstrings(&bare)?,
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
