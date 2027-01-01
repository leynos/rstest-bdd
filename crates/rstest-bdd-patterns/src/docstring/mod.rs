//! Step-bounded DocString source recognition shared by the macros and the
//! language server.
//!
//! `gherkin` 0.16 exposes the dedented text of a DocString but no byte span
//! for it. Both the procedural macros (which split the opaque annotation off
//! the body and lower it) and the language server (which highlights the block)
//! must locate the opening fence, body, closing fence and annotation in the
//! original source. This module owns those decisions once, as pure functions
//! over a source string and a half-open byte range that the caller derives
//! from the parsed AST for the owning step.
//!
//! The scan never reads outside the supplied range, including a truncated
//! opening line whose suffix continues past the range end. A missing closer
//! is reported, never recovered from a later step, scenario, rule or table.
//! Coordinates are byte offsets into the parsed source.
//!
//! The fence rule follows the pinned `gherkin` grammar: an opening fence is
//! `"""` or ```` ``` ```` at the start of the trimmed line, and the rest of
//! that line is the opening suffix. The raw body starts immediately after the
//! opening fence and ends at the first occurrence of the same fence family
//! after it, even when that fence follows body text on a line. The fence
//! closes the block only when the rest of its line is spaces or tabs,
//! optionally followed by a `#` comment, and then a line ending or the end of
//! the source (or a same-line follower inside the step's range: the next step,
//! table, `Examples:` keyword or a tag list); otherwise the pinned parser
//! rejects the DocString and [`DocStringScanError::InvalidClosingFence`] is
//! reported. A same-line DocString (`"""json"""`) has its content on the
//! opener line and no annotation. A multiline opener's trimmed suffix is
//! reported verbatim as an opaque annotation (`annotation`), whatever it
//! spells: the locator does not validate a media-type grammar.

use std::ops::Range;

mod ast;
mod fence;
mod kernel;
mod locate;
mod scan;
mod splice;

pub use ast::{
    StepSearch,
    scenario_step_limit,
    step_search,
    step_search_in_sequence,
    step_searches,
};
pub use fence::Fence;
pub use locate::locate;
pub use splice::splice_removals;

/// Why an AST-confirmed DocString could not be located in its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocStringScanError {
    /// A line other than a blank line, comment or DocString opener appeared
    /// before the DocString; the source and AST disagree.
    UnexpectedStatement {
        /// Byte offset where the unexpected line starts.
        offset: usize,
    },
    /// The range ended before a matching closing fence was found.
    MissingClosingFence {
        /// Byte offset of the opening fence that was not closed.
        opener: usize,
        /// The fence family that was opened.
        fence: Fence,
    },
    /// The first matching fence after the opener is followed on its line by
    /// text that the pinned parser would not accept as a DocString close
    /// (anything other than spaces, tabs, an optional `#` comment and a line
    /// ending, or a same-line AST follower such as a next step, table,
    /// `Examples:` keyword or tag list).
    InvalidClosingFence {
        /// Byte offset where the offending closing fence run starts.
        offset: usize,
        /// The fence family that was opened and matched.
        fence: Fence,
    },
    /// A caller-supplied scan range was inverted or outside the source.
    InvalidRange {
        /// Start offset supplied by the caller.
        start: usize,
        /// Exclusive end offset supplied by the caller.
        end: usize,
    },
}

impl std::fmt::Display for DocStringScanError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedStatement { offset } => write!(
                formatter,
                "unexpected statement at byte {offset} before a DocString"
            ),
            Self::MissingClosingFence { opener, fence } => write!(
                formatter,
                "DocString opened with {} at byte {opener} has no closing fence in its range",
                fence.as_str()
            ),
            Self::InvalidClosingFence { offset, fence } => write!(
                formatter,
                concat!(
                    "DocString closing fence {} at byte {} is not followed by a ",
                    "line ending, trailing whitespace or a comment"
                ),
                fence.as_str(),
                offset
            ),
            Self::InvalidRange { start, end } => {
                write!(formatter, "invalid DocString scan range {start}..{end}")
            }
        }
    }
}

impl std::error::Error for DocStringScanError {}

/// Where a DocString lies, in original-source byte coordinates.
///
/// Every range is half-open and lies inside the caller's scan range.
/// `block` covers the opening fence line through the end of the closing
/// fence line's body (excluding its line ending), which is the diagnostic
/// coverage the language server reports. `content` is the raw body: exactly
/// the bytes between the opening and closing fence runs, which is the slice
/// the pinned `gherkin` parser passes to `textwrap::dedent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedDocString {
    /// The delimiter family.
    pub fence: Fence,
    /// The opening fence run (`"""` or ```` ``` ````), without indentation.
    pub opener: Range<usize>,
    /// The closing fence run.
    pub closer: Range<usize>,
    /// The raw body: the bytes between the opening and closing fence runs,
    /// including the opening suffix, any newlines and the closing line's
    /// indentation. The pinned parser dedents exactly this slice.
    pub content: Range<usize>,
    /// Whether the closing fence lies on the opener line (`"""json"""`).
    pub is_same_line: bool,
    /// The opening fence line through the end of the closing line's body,
    /// excluding its line ending. A trailing comment or spaces after the
    /// closing fence are part of the closing line's body and of this range; a
    /// same-line follower inside the search range ends it at the follower.
    pub block: Range<usize>,
    /// The indentation before the opening fence on its line.
    pub indent: Range<usize>,
    /// The opening suffix: text between the opener and the end of its line,
    /// excluding the line ending.
    pub suffix: Range<usize>,
    /// The opaque annotation: the trimmed opening-line suffix when a
    /// multiline opener carries a non-blank suffix. `None` for a blank suffix
    /// or a same-line DocString.
    pub annotation: Option<Range<usize>>,
}

impl LocatedDocString {
    /// The opaque annotation text, trimmed, when the multiline opening suffix
    /// is non-blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::docstring::locate;
    ///
    /// let source = concat!(
    ///     "Feature: f\n",
    ///     "  Scenario: s\n",
    ///     "    Given s\n",
    ///     "      \"\"\"json\n",
    ///     "      b\n",
    ///     "      \"\"\"\n",
    /// );
    /// let start = source.find("Given s").expect("the directive is present");
    /// let location = locate(source, start..source.len())
    ///     .expect("scan succeeds")
    ///     .expect("present");
    /// assert_eq!(
    ///     location.annotation_text(source),
    ///     Some("json"),
    ///     "the located annotation must be `json`"
    /// );
    /// ```
    #[must_use]
    pub fn annotation_text<'a>(&self, source: &'a str) -> Option<&'a str> {
        source.get(self.annotation.as_ref()?.clone())
    }

    /// The annotation's byte range, which [`Self::rewrite`] removes to make
    /// the DocString bare.
    #[must_use]
    pub const fn deletion(&self) -> Option<&Range<usize>> { self.annotation.as_ref() }

    /// Produce a copy of `source` with the recognized annotation removed.
    ///
    /// Returns `None` when there is no annotation to remove. Every byte
    /// outside the deletion range is copied unchanged, so the indentation,
    /// the fence, the line ending (including CRLF) and every other byte of
    /// the source are preserved.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::docstring::locate;
    ///
    /// let source = concat!(
    ///     "Feature: f\n",
    ///     "  Scenario: s\n",
    ///     "    Given a step\n",
    ///     "      \"\"\"json\n",
    ///     "      body\n",
    ///     "      \"\"\"\n",
    /// );
    /// let start = source
    ///     .find("Given a step")
    ///     .expect("the directive is present");
    /// let location = locate(source, start..source.len())
    ///     .expect("scan succeeds")
    ///     .expect("a DocString is present");
    /// let rewritten = location.rewrite(source).expect("annotation removed");
    /// assert_eq!(
    ///     rewritten,
    ///     source.replace("\"\"\"json", "\"\"\""),
    ///     "only the annotation bytes are removed"
    /// );
    /// ```
    #[must_use]
    pub fn rewrite(&self, source: &str) -> Option<String> {
        let deletion = self.annotation.as_ref()?;
        let before = source.get(..deletion.start)?;
        let after = source.get(deletion.end..)?;
        let mut output = String::with_capacity(source.len().saturating_sub(deletion.len()));
        output.push_str(before);
        output.push_str(after);
        Some(output)
    }
}

#[cfg(test)]
mod kernel_tests;
#[cfg(test)]
mod props;
#[cfg(test)]
mod tests;
