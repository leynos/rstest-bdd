//! Shared fixtures and typed cases for the docstring normalization tests.
//!
//! The helpers model their inputs as typed views rather than loose string
//! arguments, so a test case carries its delimiter, body and expectation
//! together.

use gherkin::{Feature, GherkinEnv};

use super::super::*;

/// The body of the test docstring, as indented in the feature source.
pub(super) const BODY: &str = concat!("        {\n", "          \"a\": 1\n", "        }\n", "\n",);

/// A body whose whitespace-only line contains a tab.
///
/// `textwrap::dedent` lets this line shorten the prefix to nothing, then
/// empties it. Stripping the parsed value would lose that information;
/// rewriting the source keeps it for the parser.
pub(super) const TAB_ONLY_BODY: &str = concat!("        a\n", "\t\n", "        b\n",);

/// Characters that cannot appear in a media-type token before `;`.
///
/// Whitespace is deliberately absent: the token is trimmed, so padding
/// spaces around an annotation are valid and stripping is correct.
pub(super) const INVALID_TOKEN_CHARS: &[char] = &[
    '!', '@', '#', '$', '%', '&', '*', '(', ')', ':', ',', '?', '=', '[', ']', '{', '}', '|', '~',
    'é',
];

/// Feature source under test.
#[derive(Clone, Copy)]
pub(super) struct Source<'a>(pub(super) &'a str);

/// One docstring form to parse.
#[derive(Clone, Copy)]
pub(super) struct DocstringCase<'a> {
    /// The opening delimiter line as written in the source.
    pub(super) delimiter_line: &'a str,
    /// The body inserted after the delimiter line, or `None` for a same-line
    /// docstring.
    pub(super) body: Option<&'a str>,
}

/// A same-line docstring and its expected parsed value.
#[derive(Clone, Copy)]
pub(super) struct SameLineCase<'a> {
    /// The same-line delimiter line.
    pub(super) delimiter_line: &'a str,
    /// The content the step must receive.
    pub(super) expected: &'a str,
}

/// Text inserted between a step and its docstring opener.
#[derive(Clone, Copy)]
pub(super) struct Separator<'a>(pub(super) &'a str);

/// A first line written after the opening delimiter.
#[derive(Clone, Copy)]
pub(super) struct FirstLine<'a>(pub(super) &'a str);

/// A generated media-type token.
#[derive(Clone, Debug)]
pub(super) struct Token(pub(super) String);

/// Generated media-type parameters.
#[derive(Clone, Debug)]
pub(super) struct Parameters(pub(super) String);

/// Parse a one-step feature and return the step's raw `gherkin` docstring.
///
/// A body is inserted after the delimiter line and closed by the literal
/// `"""` line. Without one, the delimiter line is emitted alone, which covers
/// same-line docstrings.
///
/// # Errors
///
/// Returns a diagnostic string when the generated feature does not parse
/// or the step carries no docstring.
pub(super) fn parse_docstring(case: DocstringCase<'_>) -> Result<String, String> {
    let content = case
        .body
        .map_or_else(String::new, |body| format!("{body}      \"\"\"\n"));
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      {delimiter_line}\n",
            "{content}",
        ),
        delimiter_line = case.delimiter_line,
        content = content,
    );
    first_docstring(&parse_feature(Source(&source))?)
}

/// Rewrite the source and parse it.
///
/// # Errors
///
/// Returns a diagnostic string when the rewrite or the parse fails.
pub(super) fn parse_feature(source: Source<'_>) -> Result<Feature, String> {
    let rewritten = strip_media_type_from_source(source.0)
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

/// Return every step docstring, including backgrounds and rule scopes.
///
/// # Errors
///
/// Returns a diagnostic string when the source does not parse.
pub(super) fn all_step_docstrings(source: Source<'_>) -> Result<Vec<Option<String>>, String> {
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
