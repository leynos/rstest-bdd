//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token sits at column zero nothing is dedented, so the step receives
//! `json` followed by the body with its source indentation.
//!
//! [`strip_media_type_from_source`] removes the annotation from the delimiter
//! line before the feature is parsed for code generation. The parser then
//! sees the same input as a bare docstring and applies its own dedent to the
//! original body whitespace, so the result is byte-identical. Stripping the
//! parsed value instead could not reproduce this: the parser has already
//! erased whitespace-only lines whose content influenced its dedent prefix.
//!
//! The rewrite is driven by a first parse: only a step's own docstring opener
//! is rewritten, so description lines, comments containing the delimiter, and
//! body content are never mistaken for annotations.
//!
//! Scope: this module is private to `parsing::feature` and is called only by
//! `parse_and_load_feature`, once per feature source. Remove it once the
//! pinned `gherkin` release parses media-type annotations itself.
//!
//! The tests below pin the token grammar from both sides: the parameterized
//! cases name the accepted and rejected forms, and the `proptest` properties
//! sweep generated media-type tokens and out-of-grammar suffix text.

use std::collections::BTreeSet;

use gherkin::{Feature, GherkinEnv, Step};

/// Remove media-type annotations from docstring delimiter lines in `source`.
///
/// The source is parsed first to locate each step's docstring opener. A line
/// is rewritten when that opener's text after the delimiter is a single
/// media-type token, optionally followed by `;` parameters. A same-line
/// docstring whose content is such a token is reduced to the bare same-line
/// form. Bare delimiters, closing delimiters, description lines, and body
/// content are left untouched.
///
/// When the source does not parse, it is returned unchanged so the caller's
/// parse reports the original diagnostic.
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
    let Ok(feature) = Feature::parse(source, GherkinEnv::default()) else {
        return source.to_owned();
    };
    let annotated = annotated_opener_lines(&feature);
    let mut output = String::with_capacity(source.len());
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if annotated.contains(&(index + 1))
            && let Some(rewritten) = rewrite_marked_line(line)
        {
            output.push_str(&rewritten);
        } else {
            output.push_str(line);
        }
    }
    output
}

/// Line numbers of docstring openers that carry a media-type annotation.
fn annotated_opener_lines(feature: &Feature) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let backgrounds = feature.background.iter().chain(
        feature
            .rules
            .iter()
            .filter_map(|rule| rule.background.as_ref()),
    );
    for background in backgrounds {
        collect_annotated_steps(&background.steps, &mut lines);
    }
    let scenarios = feature
        .scenarios
        .iter()
        .chain(feature.rules.iter().flat_map(|rule| &rule.scenarios));
    for scenario in scenarios {
        collect_annotated_steps(&scenario.steps, &mut lines);
    }
    lines
}

/// Record the opener line after each step whose docstring is annotated.
fn collect_annotated_steps(steps: &[Step], lines: &mut BTreeSet<usize>) {
    for step in steps {
        if step.docstring.as_deref().is_some_and(is_annotation_value) {
            lines.insert(step.position.line + 1);
        }
    }
}

/// Return whether a parsed docstring begins with a media-type annotation.
///
/// A bare multiline docstring starts with the newline ending its delimiter
/// line, so its first line is empty and never matches. A bare same-line
/// docstring likewise parses to an empty (or non-token) value.
fn is_annotation_value(docstring: &str) -> bool {
    is_media_type(
        docstring
            .split_once('\n')
            .map_or(docstring, |(first, _)| first),
    )
}

/// Rewrite a marked opener line, or return `None` to leave it unchanged.
fn rewrite_marked_line(line: &str) -> Option<String> {
    let (body, ending) = split_line_ending(line);
    let indent_length = body.len() - body.trim_start_matches([' ', '\t']).len();
    let indent = body.get(..indent_length)?;
    let delimiter = Delimiter::opening(body.get(indent_length..)?)?;
    let after = body.get(indent_length + delimiter.text().len()..)?;
    same_line_content(after, delimiter).map_or_else(
        || Some(without_annotation(indent, delimiter, after, ending, line)),
        |content| {
            is_media_type(content)
                .then(|| format!("{indent}{}{}{ending}", delimiter.text(), delimiter.text()))
        },
    )
}

/// Remove an annotation from an opening delimiter line, when present.
fn without_annotation(
    indent: &str,
    delimiter: Delimiter,
    after: &str,
    ending: &str,
    line: &str,
) -> String {
    if is_media_type(after) {
        format!("{indent}{}{ending}", delimiter.text())
    } else {
        line.to_owned()
    }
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
        return (body, "\r\n");
    }
    line.strip_suffix('\n')
        .map_or((line, ""), |body| (body, "\n"))
}

/// Return the text between an opening and a closing delimiter on one line.
///
/// Returns `None` when no closing delimiter follows, or when anything but
/// whitespace follows it, which keeps the original line untouched.
fn same_line_content(after: &str, delimiter: Delimiter) -> Option<&str> {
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
/// Gherkin trims the annotation; ASCII whitespace is the part a media-type
/// annotation can carry without introducing a non-token character in the
/// middle.
fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|ch: char| ch.is_ascii_whitespace())
}

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
