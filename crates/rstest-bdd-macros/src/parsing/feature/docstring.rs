//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token usually sits at column zero little or nothing is dedented, so the
//! step receives `json` followed by the body with much of its source
//! indentation.
//!
//! [`rewrite_source_if_needed`] removes the annotation from the delimiter
//! line before the feature is parsed for code generation. The parser then
//! sees the same input as a bare docstring and applies its own dedent to the
//! original body whitespace, so the result is byte-identical. Stripping the
//! parsed value instead could not reproduce this: the parser has already
//! erased whitespace-only lines whose content influenced its dedent prefix.
//!
//! The rewrite is driven by the first parse: only a step's own docstring
//! opener is rewritten, so description lines, comments containing the
//! delimiter, and body content are never mistaken for annotations. When no
//! opener is annotated, `parse_and_load_feature` reuses that first parse
//! without allocating or reparsing.
//!
//! Scope: this module is private to `parsing::feature` and is called only by
//! `parse_and_load_feature`, once per feature source. The test-only
//! [`strip_media_type_from_source`] helper mirrors the rewrite for table-driven
//! tests. Remove this rewrite once the pinned `gherkin` release parses
//! media-type annotations itself.
//!
//! The tests below pin the token grammar from both sides: the parameterized
//! cases name the accepted and rejected forms, and the `proptest` properties
//! sweep generated media-type tokens and out-of-grammar suffix text.

use std::collections::BTreeSet;

use gherkin::{Feature, Step};

/// Remove media-type annotations from docstring delimiter lines in `source`.
///
/// The source is parsed first to locate each step's docstring opener. A line
/// is rewritten when that opener's text after the delimiter is a single
/// media-type token beginning with an ASCII letter or digit, optionally
/// followed by `;` parameters. A same-line docstring is content and is left
/// unchanged. Bare delimiters, closing delimiters, description lines, and
/// body content are left untouched.
///
/// # Errors
///
/// Returns the parser error when `source` is not valid Gherkin. The caller
/// reports it with the feature path and runs the Examples validation over the
/// original source.
///
/// # Examples
///
/// ```rust,ignore
/// let source = concat!(
///     "Feature: f\n",
///     "  Scenario: s\n",
///     "    Given a step\n",
///     "      \"\"\"json\n",
///     "      body\n",
///     "      \"\"\"\n",
/// );
/// assert_eq!(
///     strip_media_type_from_source(source)?,
///     concat!(
///         "Feature: f\n",
///         "  Scenario: s\n",
///         "    Given a step\n",
///         "      \"\"\"\n",
///         "      body\n",
///         "      \"\"\"\n",
///     ),
///     "the annotation is removed and the body is left for gherkin to dedent"
/// );
/// ```
#[cfg(test)]
pub(crate) fn strip_media_type_from_source(source: &str) -> Result<String, gherkin::ParseError> {
    let feature = Feature::parse(source, gherkin::GherkinEnv::default())?;
    Ok(rewrite_source(source, &feature).unwrap_or_else(|| source.to_owned()))
}

/// Rewrite media-type annotations using an already parsed feature.
///
/// Returns `None` when no opener carries an annotation, so the caller can
/// reuse the parsed feature without allocating a second source buffer or
/// parsing again. Otherwise the derived source is temporary and only its
/// spans are interpreted against it.
pub(super) fn rewrite_source_if_needed(source: &str, feature: &Feature) -> Option<String> {
    rewrite_source(source, feature)
}

/// Build the rewritten source when at least one opener is annotated.
fn rewrite_source(source: &str, feature: &Feature) -> Option<String> {
    let lines = source.split_inclusive('\n').collect::<Vec<_>>();
    let annotated = annotated_opener_lines(feature, &lines);
    if annotated.is_empty() {
        return None;
    }
    let mut output = String::with_capacity(source.len());
    for (index, raw) in lines.iter().enumerate() {
        if annotated.contains(&(index + 1))
            && let Some(rewritten) = Line::new(raw).rewrite_marked()
        {
            output.push_str(&rewritten);
        } else {
            output.push_str(raw);
        }
    }
    Some(output)
}

/// Line numbers of docstring openers that carry a media-type annotation.
fn annotated_opener_lines(feature: &Feature, lines: &[&str]) -> BTreeSet<usize> {
    let mut openers = BTreeSet::new();
    let backgrounds = feature.background.iter().chain(
        feature
            .rules
            .iter()
            .filter_map(|rule| rule.background.as_ref()),
    );
    for background in backgrounds {
        collect_annotated_steps(&background.steps, lines, &mut openers);
    }
    for entry in super::scenario_view::iter_scenarios(feature) {
        collect_annotated_steps(&entry.scenario().steps, lines, &mut openers);
    }
    openers
}

/// Record the opener line after each step whose docstring is annotated.
fn collect_annotated_steps(steps: &[Step], lines: &[&str], openers: &mut BTreeSet<usize>) {
    for step in steps {
        if step
            .docstring
            .as_deref()
            .is_some_and(|docstring| Line::new(docstring).is_annotation_value())
            && let Some(opener) = find_opener(lines, step.position.line)
        {
            openers.insert(opener);
        }
    }
}

/// Return the 1-based line number of the docstring opener after `step_line`.
///
/// Blank, whitespace-only and comment lines between the step and its
/// docstring are skipped: `gherkin` accepts them before the delimiter.
fn find_opener(lines: &[&str], step_line: usize) -> Option<usize> {
    for (index, raw) in lines.iter().enumerate().skip(step_line) {
        let body = trim_line_ending(raw);
        let content = body.trim_start_matches([' ', '\t']);
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        return Delimiter::opening(Line::new(content))
            .is_some()
            .then_some(index + 1);
    }
    None
}

/// Strip a trailing line ending from `line`.
fn trim_line_ending(line: &str) -> &str { line.trim_end_matches(['\n', '\r']) }

/// A line of feature source.
#[derive(Clone, Copy)]
struct Line<'a>(&'a str);

impl<'a> Line<'a> {
    /// Wrap a line of source text.
    fn new(text: &'a str) -> Self { Self(text) }

    /// Split the line into its content and its line ending.
    fn split_ending(self) -> (Self, &'a str) {
        if let Some(body) = self.0.strip_suffix("\r\n") {
            return (Self(body), "\r\n");
        }
        self.0
            .strip_suffix('\n')
            .map_or((self, ""), |body| (Self(body), "\n"))
    }

    /// Split the line into indentation, delimiter, trailing text, and ending.
    ///
    /// Returns `None` when the line does not open a docstring.
    fn parts(self) -> Option<Parts<'a>> {
        let (body, ending) = self.split_ending();
        let indent_length = body.0.len() - body.0.trim_start_matches([' ', '\t']).len();
        let indent = body.0.get(..indent_length)?;
        let delimiter = Delimiter::opening(Self(body.0.get(indent_length..)?))?;
        let after = body.0.get(indent_length + delimiter.text().len()..)?;
        Some(Parts {
            indent: Self(indent),
            delimiter,
            after: Self(after),
            ending,
        })
    }

    /// Rewrite a marked opener line, or return `None` to leave it unchanged.
    fn rewrite_marked(self) -> Option<String> { Some(self.parts()?.without_annotation()) }

    /// Return whether the line is a single media-type token at its start.
    fn is_media_type(self) -> bool {
        let token = self
            .0
            .split_once(';')
            .map_or(self.0, |(media_type, _)| media_type)
            .trim_matches(|ch: char| ch.is_ascii_whitespace());
        token
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
            && token
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-' | '_' | '/'))
    }

    /// Return whether a parsed docstring begins with a media-type annotation.
    ///
    /// A bare docstring starts with the newline ending its delimiter line, so
    /// its first line is empty. A same-line docstring has no newline at all
    /// and is content, not an annotation.
    fn is_annotation_value(self) -> bool {
        self.0
            .split_once('\n')
            .is_some_and(|(first, _)| Self(first).is_media_type())
    }
}

/// A delimiter line split into its parts.
struct Parts<'a> {
    /// Indentation before the delimiter.
    indent: Line<'a>,
    /// The delimiter that opens the docstring.
    delimiter: Delimiter,
    /// Text after the delimiter, up to the line ending.
    after: Line<'a>,
    /// The line ending.
    ending: &'a str,
}

impl Parts<'_> {
    /// The line with any annotation after the delimiter removed.
    fn without_annotation(&self) -> String {
        if self.after.is_media_type() {
            format!("{}{}{}", self.indent.0, self.delimiter.text(), self.ending)
        } else {
            format!(
                "{}{}{}{}",
                self.indent.0,
                self.delimiter.text(),
                self.after.0,
                self.ending
            )
        }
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
    /// Return the delimiter that opens `line`, when it starts with one.
    fn opening(line: Line<'_>) -> Option<Self> {
        if line.0.starts_with(Self::Quotes.text()) {
            Some(Self::Quotes)
        } else if line.0.starts_with(Self::Backticks.text()) {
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

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
