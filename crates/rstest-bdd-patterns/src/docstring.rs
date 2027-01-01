//! Locating Gherkin `DocString` arguments in feature source text.
//!
//! The Gherkin parser turns a `DocString` into a string and forgets where its
//! fences sat. Frontends that need a `DocString`'s opening annotation or its
//! source position therefore recover the argument from the same source
//! snapshot they parsed. This module owns that pure source recognition: given
//! a bounded byte range, it finds one `DocString` fence, its body range, its
//! indentation, and its opening suffix without reading past the range.
//!
//! The utility deliberately knows nothing about abstract syntax trees,
//! filesystems, runtime values, or format decoding. A frontend derives the
//! bounded search range from its own parser and passes it in; this module
//! never scans beyond it, so one step can never donate metadata to another.
//!
//! # Example
//!
//! ```
//! use rstest_bdd_patterns::docstring::{DocStringFence, find_doc_string};
//!
//! let source = concat!(
//!     "Feature: payloads\n",
//!     "  Scenario: s\n",
//!     "    When the payload arrives\n",
//!     "      \"\"\"application/json\n",
//!     "      {\"id\": 7}\n",
//!     "      \"\"\"\n",
//! );
//! let fence_start = source.find("\"\"\"").expect("fence exists");
//! let range_start = source[..fence_start]
//!     .rfind('\n')
//!     .map_or(0, |offset| offset + 1);
//! let doc =
//!     find_doc_string(source, range_start..source.len()).expect("the fence is inside the range");
//! assert_eq!(
//!     doc.fence(),
//!     DocStringFence::TripleQuotes,
//!     "the opening fence kind must be reported"
//! );
//! assert_eq!(
//!     doc.annotation(),
//!     Some("application/json"),
//!     "the opening suffix must be trimmed into the annotation"
//! );
//! assert_eq!(
//!     doc.body_source(source),
//!     Some("\n      {\"id\": 7}\n      "),
//!     "the body range must run from the opening line end to the closing fence"
//! );
//! ```

use std::ops::Range;

/// Which fence opens a Gherkin `DocString`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocStringFence {
    /// A triple-quote fence (`"""`).
    TripleQuotes,
    /// A triple-backtick fence (```` ``` ````).
    Backticks,
}

impl DocStringFence {
    /// Return the literal three-character fence text.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::docstring::DocStringFence;
    ///
    /// assert_eq!(
    ///     DocStringFence::TripleQuotes.delimiter(),
    ///     "\"\"\"",
    ///     "the triple-quote fence must render its three quote characters"
    /// );
    /// assert_eq!(
    ///     DocStringFence::Backticks.delimiter(),
    ///     "```",
    ///     "the backtick fence must render its three backticks"
    /// );
    /// ```
    #[must_use]
    pub const fn delimiter(self) -> &'static str {
        match self {
            Self::TripleQuotes => "\"\"\"",
            Self::Backticks => "```",
        }
    }

    /// Recognize the fence that opens `text`, when it starts with one.
    fn at_start(text: &str) -> Option<Self> {
        if text.starts_with(Self::TripleQuotes.delimiter()) {
            Some(Self::TripleQuotes)
        } else if text.starts_with(Self::Backticks.delimiter()) {
            Some(Self::Backticks)
        } else {
            None
        }
    }
}

/// A located `DocString` argument, expressed as byte ranges into the searched
/// source.
///
/// Ranges cover the opening fence, the body between the fences, the closing
/// fence, and the whole argument. They are always inside the bounded range the
/// caller supplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDocString {
    /// Fence kind that opened the `DocString`.
    fence: DocStringFence,
    /// Byte range of the opening fence characters only.
    opening: Range<usize>,
    /// Byte range of the body between the fences.
    body: Range<usize>,
    /// Byte range of the closing fence characters only.
    closing: Range<usize>,
    /// Byte range from the opening line's start through the closing fence.
    complete: Range<usize>,
    /// Leading ASCII spaces and tabs of the opening line.
    indent: String,
    /// Trimmed opening annotation, when the opening line carried one.
    annotation: Option<String>,
    /// Whether the closing fence shares the opening line.
    is_inline: bool,
}

impl SourceDocString {
    /// Return the fence kind that opened this `DocString`.
    #[must_use]
    pub const fn fence(&self) -> DocStringFence { self.fence }

    /// Return the byte range of the opening fence characters.
    #[must_use]
    pub fn opening(&self) -> Range<usize> { self.opening.clone() }

    /// Return the byte range of the body between the fences.
    ///
    /// For a multiline `DocString` this starts at the end of the opening fence
    /// line's content, before its line terminator, and runs to the closing
    /// fence's indentation. The range therefore already includes the opening
    /// line's line terminator, so prepending another newline would alter the
    /// payload. For an inline `DocString` it is the text between the fences.
    #[must_use]
    pub fn body(&self) -> Range<usize> { self.body.clone() }

    /// Return the byte range of the closing fence characters.
    #[must_use]
    pub fn closing(&self) -> Range<usize> { self.closing.clone() }

    /// Return the byte range covering the whole argument.
    #[must_use]
    pub fn complete(&self) -> Range<usize> { self.complete.clone() }

    /// Return the leading spaces and tabs of the opening line.
    #[must_use]
    pub fn indent(&self) -> &str { &self.indent }

    /// Borrow the trimmed opening annotation, when one was present.
    ///
    /// An inline `DocString` such as `"""hello"""` has no annotation: its text
    /// is body content. A multiline `DocString` with a non-blank suffix reports
    /// that suffix trimmed, even when it is not a media type.
    #[must_use]
    pub fn annotation(&self) -> Option<&str> { self.annotation.as_deref() }

    /// Borrow the raw body text from `source`, when the stored range is valid.
    #[must_use]
    pub fn body_source<'a>(&'a self, source: &'a str) -> Option<&'a str> {
        source.get(self.body.clone())
    }

    /// Return whether the closing fence shared a line with the opening fence.
    #[must_use]
    pub const fn is_inline(&self) -> bool { self.is_inline }
}

/// One line of a searched slice, with its content range within that slice.
#[derive(Debug, Clone, Copy)]
struct Line<'a> {
    /// Line text without its `\r\n` or `\n` ending.
    text: &'a str,
    /// Offset of the line start within the slice.
    start: usize,
    /// Offset just past the line content within the slice.
    end: usize,
}

impl<'a> Line<'a> {
    /// Leading ASCII spaces and tabs of the line.
    fn indent(self) -> &'a str {
        let length = self.text.len() - self.text.trim_start_matches([' ', '\t']).len();
        self.text.get(..length).unwrap_or("")
    }

    /// Line text after its leading spaces and tabs.
    fn content(self) -> &'a str { self.text.trim_start_matches([' ', '\t']) }
}

/// Split `slice` into lines carrying offsets within `slice`.
fn lines_of(slice: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    for raw in slice.split_inclusive('\n') {
        let without_lf = raw.strip_suffix('\n').unwrap_or(raw);
        let text = without_lf.strip_suffix('\r').unwrap_or(without_lf);
        let end = start + text.len();
        lines.push(Line { text, start, end });
        start += raw.len();
    }
    lines
}

/// Find the opening fence among the first non-trivia lines of `lines`.
fn find_opening<'a>(lines: &[Line<'a>]) -> Option<(usize, DocStringFence, &'a str)> {
    for (index, line) in lines.iter().enumerate() {
        let line = *line;
        let content = line.content();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let fence = DocStringFence::at_start(content)?;
        let suffix = content.get(fence.delimiter().len()..).unwrap_or("");
        return Some((index, fence, suffix));
    }
    None
}

/// Column of the first closing fence in `text` that Gherkin treats as a closer.
///
/// The parser reads everything from the first `#` on a body line as a comment,
/// so a delimiter at or after that column cannot close the `DocString`. After
/// a closing fence only blanks and an optional trailing `#` comment are
/// allowed before the line ending.
fn closing_column(text: &str, delimiter: &str) -> Option<usize> {
    let comment_start = text.find('#').unwrap_or(text.len());
    let mut search = 0usize;
    while search < comment_start {
        let relative = text.get(search..comment_start)?.find(delimiter)?;
        let column = search + relative;
        let after = text.get(column + delimiter.len()..)?;
        let trailing = after.trim_start_matches([' ', '\t']);
        if trailing.is_empty() || trailing.starts_with('#') {
            return Some(column);
        }
        search = column + delimiter.len();
    }
    None
}

/// Absolute offset of the closing fence after the opening line.
fn find_closing(lines: &[Line<'_>], opening: usize, fence: DocStringFence) -> Option<usize> {
    let delimiter = fence.delimiter();
    for line in lines.iter().skip(opening.saturating_add(1)).copied() {
        if let Some(column) = closing_column(line.content(), delimiter) {
            return Some(line.start + line.indent().len() + column);
        }
    }
    None
}

/// Find the `DocString` fence in `source[range]`.
///
/// Only blank, whitespace-only, and `#` comment lines may precede the opening
/// fence inside `range`. Any other line means the range does not start with
/// the `DocString`, and the function returns `None` rather than searching for a
/// later argument. The returned ranges are absolute byte offsets into
/// `source`, always inside `range`.
///
/// # Panics
///
/// Does not panic; out-of-range or non-boundary inputs return `None`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::docstring::find_doc_string;
///
/// let source = "    Given a step\n      ```json\n      []\n      ```\n";
/// let fence_start = source.find("```").expect("fence exists");
/// let range_start = source[..fence_start]
///     .rfind('\n')
///     .map_or(0, |offset| offset + 1);
/// let found = find_doc_string(source, range_start..source.len()).expect("a fence is found");
/// assert_eq!(
///     found.annotation(),
///     Some("json"),
///     "the backtick opener's annotation must be trimmed from the suffix"
/// );
/// assert_eq!(
///     found.body_source(source),
///     Some("\n      []\n      "),
///     "the body range must keep the opening line terminator and closing indentation"
/// );
/// assert_eq!(
///     found.indent(),
///     "      ",
///     "the opening line indentation must be reported"
/// );
/// ```
#[must_use]
pub fn find_doc_string(source: &str, range: Range<usize>) -> Option<SourceDocString> {
    let slice = source.get(range.clone())?;
    let lines = lines_of(slice);
    let (opening_index, fence, suffix) = find_opening(&lines)?;
    let opening_line = *lines.get(opening_index)?;
    let delimiter = fence.delimiter();
    let delimiter_len = delimiter.len();
    let opening_start = range.start + opening_line.start + opening_line.indent().len();
    let opening_end = opening_start + delimiter_len;
    // Gherkin closes a fence at the first occurrence of the delimiter after the
    // opener, including the one that begins a run of repeated quotes such as
    // six quotes, which closes the six-character opener immediately. The
    // opening line follows the same comment rule as body lines: a delimiter
    // after the first `#` is part of that comment and does not close the fence.
    let opener_comment_start = suffix.find('#').unwrap_or(suffix.len());
    let same_line_close = suffix
        .get(..opener_comment_start)
        .and_then(|text| text.find(delimiter))
        .map(|column| opening_end + column + delimiter_len);
    let is_inline = same_line_close.is_some();
    let closing_start = match same_line_close {
        Some(close_end) => close_end - delimiter_len,
        None => range.start + find_closing(&lines, opening_index, fence)?,
    };
    let body_start = if is_inline {
        opening_end
    } else {
        range.start + opening_line.end
    };
    let annotation = if is_inline {
        None
    } else {
        let trimmed = suffix.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    let closing_end = closing_start.checked_add(delimiter_len)?;
    let complete_start = range.start + opening_line.start;
    Some(SourceDocString {
        fence,
        opening: opening_start..opening_end,
        body: body_start..closing_start,
        closing: closing_start..closing_end,
        complete: complete_start..closing_end,
        indent: opening_line.indent().to_owned(),
        annotation,
        is_inline,
    })
}
