//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token sits at column zero nothing is dedented, so the step receives
//! `json` followed by the body with its source indentation.
//!
//! [`strip_media_type`] removes such a first line and re-dedents the rest.
//! Without an annotation `gherkin` yields a docstring that starts with the
//! newline ending the delimiter line; the stripped form starts with the same
//! newline, so the leading and trailing newlines that existing steps rely on
//! are unchanged.
//!
//! Scope: these helpers are private to `parsing::feature` and are called only
//! from `ParsedStep::try_from`, once per step docstring. `dedent` mirrors
//! `gherkin`'s own dedent and is not a general-purpose text utility; remove
//! this module rather than reuse it once `gherkin` parses media types itself.
//!
//! The tests below pin the token grammar from both sides: the parameterized
//! cases name the accepted and rejected forms, and the `proptest` properties
//! sweep generated media-type tokens, out-of-grammar first lines, and dedent
//! indentation. [`is_media_type`] is the grammar the properties exercise.

/// Return `docstring` without a leading media-type line, re-dedented.
///
/// A docstring is only rewritten when its first line, which can only be
/// non-empty when text follows the opening delimiter, is a single media-type
/// token such as `json`, `text/plain`, or `application/vnd.api+json`,
/// optionally followed by parameters as in `application/json; charset=utf-8`.
///
/// # Examples
///
/// ```rust,ignore
/// let parsed = "json\n      {\"a\": 1}\n";
/// assert_eq!(strip_media_type(parsed), "\n{\"a\": 1}\n");
/// assert_eq!(strip_media_type("json\n"), "\n"); // same as a bare, empty docstring
/// assert_eq!(strip_media_type("\nplain\n"), "\nplain\n");
/// ```
pub(crate) fn strip_media_type(docstring: &str) -> String {
    let (first, rest) = docstring.split_once('\n').unwrap_or((docstring, ""));
    if is_media_type(first) {
        format!("\n{}", dedent(rest))
    } else {
        docstring.to_owned()
    }
}

/// Return whether a line consists of a single media-type token, optionally
/// followed by `;`-separated parameters, which are not validated.
fn is_media_type(line: &str) -> bool {
    let token = line
        .split_once(';')
        .map_or(line, |(media_type, _)| media_type)
        .trim();
    token
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-' | '_' | '/'))
}

/// Remove the whitespace prefix shared by every non-blank line, and empty
/// whitespace-only lines, as `gherkin` does when it dedents a docstring.
fn dedent(text: &str) -> String {
    let prefix = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(leading_whitespace)
        .reduce(common_prefix)
        .unwrap_or("");
    text.split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                ""
            } else {
                line.strip_prefix(prefix).unwrap_or(line)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The leading run of whitespace in `line`.
fn leading_whitespace(line: &str) -> &str {
    let content_start = line.len() - line.trim_start().len();
    line.get(..content_start).unwrap_or("")
}

/// The longest shared prefix of two whitespace runs.
fn common_prefix<'a>(lhs: &'a str, rhs: &str) -> &'a str {
    let shared = lhs
        .char_indices()
        .zip(rhs.chars())
        .find(|((_, left), right)| left != right)
        .map_or_else(|| lhs.len().min(rhs.len()), |((idx, _), _)| idx);
    lhs.get(..shared).unwrap_or("")
}

#[cfg(test)]
mod tests {
    //! Unit tests for docstring media-type stripping.

    use gherkin::{Feature, GherkinEnv};
    use proptest::prelude::*;
    use rstest::{fixture, rstest};

    use super::*;

    /// The body of the test docstring, as indented in the feature source.
    const BODY: &str = concat!("        {\n", "          \"a\": 1\n", "        }\n", "\n",);

    /// Characters that cannot appear in a media-type token before `;`.
    ///
    /// Whitespace is deliberately absent: `is_media_type` trims the token, so
    /// padding spaces around an annotation are valid and stripping is correct.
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
        let feature = Feature::parse(&source, GherkinEnv::default())
            .map_err(|error| format!("feature should parse: {error}"))?;
        feature
            .scenarios
            .first()
            .and_then(|scenario| scenario.steps.first())
            .and_then(|step| step.docstring.clone())
            .ok_or_else(|| "the step should carry a docstring".to_owned())
    }

    #[fixture]
    fn parsed_docstring(
        #[default("\"\"\"")] delimiter_line: &str,
        #[default(BODY)] body: &str,
    ) -> Result<String, String> {
        parse_docstring(delimiter_line, body)
    }

    #[rstest]
    #[case::json("\"\"\"json", BODY)]
    #[case::mime("\"\"\"application/vnd.api+json", BODY)]
    #[case::json_without_body("\"\"\"json", "")]
    #[case::parameterized("\"\"\"application/json; charset=utf-8", BODY)]
    fn annotated_docstrings_match_bare_ones(
        #[case] delimiter_line: &str,
        #[case] body: &str,
    ) -> Result<(), String> {
        let bare = parsed_docstring::get("\"\"\"", body)?;
        let annotated = parsed_docstring::get(delimiter_line, body)?;
        assert!(
            bare.starts_with('\n') && bare.ends_with('\n'),
            "the bare form must start and end with a newline: {bare:?}"
        );
        let stripped = strip_media_type(&annotated);
        assert_eq!(
            stripped, bare,
            "the {delimiter_line} form must strip to the bare form: \
             stripped={stripped:?}, bare={bare:?}"
        );
        Ok(())
    }

    #[rstest]
    fn bare_docstrings_are_unchanged(
        parsed_docstring: Result<String, String>,
    ) -> Result<(), String> {
        let parsed = parsed_docstring?;
        assert_eq!(
            strip_media_type(&parsed),
            parsed,
            "a bare docstring must be returned unchanged: {parsed:?}"
        );
        Ok(())
    }

    #[rstest]
    #[case::prose("not a token\n  body\n")]
    #[case::punctuated("{\"inline\": true}\n")]
    #[case::parameters_without_media_type("; charset=utf-8\n  body\n")]
    fn other_first_lines_are_kept(#[case] docstring: &str) {
        assert_eq!(
            strip_media_type(docstring),
            docstring,
            "a non-media-type first line must be preserved: {docstring:?}"
        );
    }

    #[test]
    fn annotation_without_newline_matches_an_empty_bare_docstring() {
        assert_eq!(
            strip_media_type("json"),
            "\n",
            "a token-only annotation must match an empty bare docstring"
        );
    }

    #[test]
    fn dedent_keeps_relative_indentation() {
        assert_eq!(
            dedent("    a\n      b\n  \n    c"),
            "a\n  b\n\nc",
            "dedent must remove the shared prefix and empty whitespace-only lines"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// A generated media-type annotation strips to the bare-delimiter form.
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
            let stripped = strip_media_type(&annotated);
            prop_assert_eq!(
                stripped,
                bare,
                "the {} form must strip to the bare form",
                delimiter_line
            );
        }

        /// A first line outside the token grammar is returned unchanged.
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
            let docstring = format!("{token}\n  body\n");
            prop_assert_eq!(
                strip_media_type(&docstring),
                docstring.clone(),
                "a line outside the media-type grammar must be preserved"
            );
        }

        /// `dedent` keeps relative indentation and empties whitespace lines.
        #[test]
        fn generated_indentation_is_dedented_relatively(
            lines in prop::collection::vec((0usize..4, "[A-Za-z0-9]{0,6}"), 1..6),
        ) {
            let shared = lines
                .iter()
                .filter(|(_, text)| !text.is_empty())
                .map(|(indent, _)| *indent)
                .min()
                .unwrap_or(0);
            let input = lines
                .iter()
                .map(|(indent, text)| format!("    {}{text}", " ".repeat(*indent)))
                .collect::<Vec<_>>()
                .join("\n");
            let expected = lines
                .iter()
                .map(|(indent, text)| {
                    if text.is_empty() {
                        String::new()
                    } else {
                        format!("{}{text}", " ".repeat(indent - shared))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            prop_assert_eq!(
                dedent(&input),
                expected,
                "dedent must keep relative indentation for {:?}",
                lines
            );
        }
    }
}
