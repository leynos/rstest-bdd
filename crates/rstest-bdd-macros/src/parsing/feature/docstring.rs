//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token sits at column zero nothing is dedented, so the step receives
//! `json` followed by the body with its source indentation.
//!
//! [`strip_media_type_from_source`] removes the annotation from the delimiter
//! line before `gherkin` parses the feature. The parser then sees the same
//! input as a bare docstring and applies its own dedent to the original body
//! whitespace, so the result is byte-identical. Stripping the parsed value
//! instead could not reproduce this: the parser has already erased
//! whitespace-only lines whose content influenced its dedent prefix.
//!
//! Scope: this module is private to `parsing::feature` and is called only by
//! `parse_and_load_feature`, once per feature source. Remove it once the
//! pinned `gherkin` release parses media-type annotations itself.
//!
//! The tests below pin the token grammar from both sides: the parameterized
//! cases name the accepted and rejected forms, and the `proptest` properties
//! sweep generated media-type tokens and out-of-grammar suffix text.

/// Remove media-type annotations from docstring delimiter lines in `source`.
///
/// A line is rewritten when it opens a docstring with one of Gherkin's
/// delimiters (`"""` or ```` ``` ````) and the text after the delimiter is a
/// single media-type token, optionally followed by `;` parameters. A
/// same-line docstring whose content is such a token is reduced to the bare
/// same-line form. Bare delimiters, closing delimiters, and non-media-type
/// text are left untouched.
///
/// # Examples
///
/// ```rust,ignore
/// let source = "Given a step\n  \"\"\"json\n  body\n  \"\"\"\n";
/// assert_eq!(
///     strip_media_type_from_source(source),
///     "Given a step\n  \"\"\"\n  body\n  \"\"\"\n",
///     "the annotation is removed and the body is left for gherkin to dedent"
/// );
/// ```
pub(crate) fn strip_media_type_from_source(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut open: Option<Delimiter> = None;
    for line in source.split_inclusive('\n') {
        if let Some(delimiter) = open {
            if line.contains(delimiter.text()) {
                open = None;
            }
            output.push_str(line);
            continue;
        }
        let (body, ending) = split_line_ending(line);
        let indent_length = body.len() - body.trim_start_matches([' ', '\t']).len();
        let indent = body.get(..indent_length).unwrap_or("");
        let Some(delimiter) = Delimiter::opening(body.get(indent_length..).unwrap_or("")) else {
            output.push_str(line);
            continue;
        };
        let after = body
            .get(indent_length + delimiter.text().len()..)
            .unwrap_or("");
        if let Some(content) = same_line_content(after, delimiter) {
            if is_media_type(content) {
                output.push_str(indent);
                output.push_str(delimiter.text());
                output.push_str(delimiter.text());
                output.push_str(ending);
            } else {
                output.push_str(line);
            }
            continue;
        }
        if is_media_type(after) {
            output.push_str(indent);
            output.push_str(delimiter.text());
            output.push_str(ending);
        } else {
            output.push_str(line);
        }
        open = Some(delimiter);
    }
    output
}

/// One of the delimiter runs Gherkin accepts for a docstring.
#[derive(Clone, Copy)]
enum Delimiter {
    /// A triple-quote delimiter (`"""`).
    Quotes,
    /// A triple-backtick delimiter (```` ``` ````).
    Backticks,
}

impl Delimiter {
    /// Return the delimiter that opens `text`, when `text` starts with one.
    fn opening(text: &str) -> Option<Self> {
        if text.starts_with(Self::Quotes.text()) {
            Some(Self::Quotes)
        } else if text.starts_with(Self::Backticks.text()) {
            Some(Self::Backticks)
        } else {
            None
        }
    }

    /// The literal delimiter run.
    fn text(self) -> &'static str {
        match self {
            Self::Quotes => "\"\"\"",
            Self::Backticks => "```",
        }
    }
}

/// Split `line` into its content and its line ending.
fn split_line_ending(line: &str) -> (&str, &str) {
    if let Some(body) = line.strip_suffix("\r\n") {
        (body, "\r\n")
    } else if let Some(body) = line.strip_suffix('\n') {
        (body, "\n")
    } else {
        (line, "")
    }
}

/// Return the text between an opening and a closing delimiter on one line.
///
/// Returns `None` when no closing delimiter follows, or when anything but
/// whitespace follows it, which keeps the original line untouched.
fn same_line_content<'a>(after: &'a str, delimiter: Delimiter) -> Option<&'a str> {
    let (content, tail) = after.split_once(delimiter.text())?;
    tail.trim().is_empty().then_some(content)
}

/// Return whether `line` consists of a single media-type token, optionally
/// followed by `;`-separated parameters, which are not validated.
fn is_media_type(line: &str) -> bool {
    let token = trim_ascii_whitespace(
        line.split_once(';')
            .map_or(line, |(media_type, _)| media_type),
    );
    token
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-' | '_' | '/'))
}

/// Trim leading and trailing ASCII whitespace.
///
/// `gherkin` trims the annotation with `str::trim`; ASCII whitespace is the
/// part a media-type annotation can carry without introducing a non-token
/// character in the middle.
fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|ch: char| ch.is_ascii_whitespace())
}

#[cfg(test)]
mod tests {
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
        '!', '@', '#', '$', '%', '&', '*', '(', ')', ':', ',', '?', '=', '[', ']', '{', '}', '|',
        '~', 'é',
    ];

    /// Parse a one-step feature and return the step's raw `gherkin` docstring.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic string when the generated feature does not parse
    /// or the step carries no docstring.
    fn parse_docstring(delimiter_line: &str, body: &str) -> Result<String, String> {
        let source = format!(
            concat!(
                "Feature: f\n",
                "  Scenario: s\n",
                "    Given a step\n",
                "      {delimiter_line}\n",
                "{body}",
                "      \"\"\"\n",
            ),
            delimiter_line = delimiter_line,
            body = body,
        );
        first_docstring(&parse_feature(&source)?)
    }

    /// Parse a one-step feature whose docstring opens and closes on one line.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic string when the generated feature does not parse
    /// or the step carries no docstring.
    fn parse_same_line_docstring(delimiter_line: &str) -> Result<String, String> {
        let source = format!(
            concat!(
                "Feature: f\n",
                "  Scenario: s\n",
                "    Given a step\n",
                "      {delimiter_line}\n",
            ),
            delimiter_line = delimiter_line,
        );
        first_docstring(&parse_feature(&source)?)
    }

    /// Rewrite the source and parse it.
    fn parse_feature(source: &str) -> Result<Feature, String> {
        let rewritten = strip_media_type_from_source(source);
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
        let bare = parse_docstring("\"\"\"", body)?;
        let annotated = parse_docstring(delimiter_line, body)?;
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
        assert_eq!(
            strip_media_type_from_source(source),
            source,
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
        assert_eq!(
            strip_media_type_from_source(&source),
            source,
            "a non-media-type first line must be preserved: {first_line:?}"
        );
    }

    #[test]
    fn same_line_annotation_matches_the_same_line_bare_form() -> Result<(), String> {
        let bare = parse_same_line_docstring("\"\"\"\"\"\"")?;
        let annotated = parse_same_line_docstring("\"\"\"json\"\"\"")?;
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
            let bare = parse_docstring("\"\"\"", BODY)
                .expect("the bare form must parse");
            let annotated = parse_docstring(&delimiter_line, BODY)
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
            prop_assert_eq!(
                strip_media_type_from_source(&source),
                source.clone(),
                "a suffix outside the media-type grammar must be preserved"
            );
        }
    }
}
