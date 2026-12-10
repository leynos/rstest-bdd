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
        if close_docstring(line, &mut open) {
            output.push_str(line);
            continue;
        }
        push_opening_line(&mut output, line, &mut open);
    }
    output
}

/// Close an open docstring when `line` contains its delimiter.
///
/// Returns `true` while a docstring is, or was, open, so the caller leaves the
/// line untouched.
fn close_docstring(line: &str, open: &mut Option<Delimiter>) -> bool {
    let Some(delimiter) = *open else {
        return false;
    };
    if line.contains(delimiter.text()) {
        *open = None;
    }
    true
}

/// Rewrite `line` when it opens a docstring, recording the new state.
fn push_opening_line(output: &mut String, line: &str, open: &mut Option<Delimiter>) {
    let Some(opening) = opening_line(line) else {
        output.push_str(line);
        return;
    };
    output.push_str(&opening.text);
    if !opening.closes_on_line {
        *open = Some(opening.delimiter);
    }
}

/// A docstring opener, rewritten with any annotation removed.
struct Opening {
    /// The line to emit.
    text: String,
    /// The delimiter that opened the docstring.
    delimiter: Delimiter,
    /// Whether the docstring also closes on this line.
    closes_on_line: bool,
}

/// Rewrite `line` when it opens a docstring.
///
/// Returns `None` for a line that is not a docstring opener, and for a
/// same-line docstring whose content is not a media type. Both are emitted
/// unchanged and leave no docstring open.
fn opening_line(line: &str) -> Option<Opening> {
    let (body, ending) = split_line_ending(line);
    let indent_length = body.len() - body.trim_start_matches([' ', '\t']).len();
    let indent = body.get(..indent_length)?;
    let delimiter = Delimiter::opening(body.get(indent_length..)?)?;
    let after = body.get(indent_length + delimiter.text().len()..)?;
    match same_line_content(after, delimiter) {
        Some(content) if is_media_type(content) => Some(Opening {
            text: format!("{indent}{}{}{ending}", delimiter.text(), delimiter.text()),
            delimiter,
            closes_on_line: true,
        }),
        Some(_) => None,
        None => Some(Opening {
            text: without_annotation(indent, delimiter, after, ending, line),
            delimiter,
            closes_on_line: false,
        }),
    }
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
/// `gherkin` trims the annotation with `str::trim`; ASCII whitespace is the
/// part a media-type annotation can carry without introducing a non-token
/// character in the middle.
fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|ch: char| ch.is_ascii_whitespace())
}

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
