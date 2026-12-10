//! Handler utilities for LSP type conversions and path predicates.
//!
//! This module provides helper functions for converting between `gherkin` types
//! and LSP protocol types, particularly for span and position conversions, and
//! the canonical [`has_extension`] predicate handlers use to distinguish `.rs`
//! from `.feature` paths.
//!
//! Conversions use a cached [`LineIndex`] so request handling does not rescan
//! the source on every lookup. The source-taking adapters build a temporary
//! index for tests, doctests, and callers that have not cached one.
//!
//! Note: Fundamental UTF-16 conversion utilities are in [`crate::util`] to avoid
//! circular dependencies between modules.

use std::path::Path;

use gherkin::Span;
use line_index::{LineCol, LineIndex, TextRange, TextSize, WideEncoding, WideLineCol};

// Re-export for backwards compatibility
pub use crate::util::byte_col_to_utf16_col;
use crate::{
    indexing::FeatureFileIndex,
    lsp::{Position, Range},
    util::{MAX_LINE_INDEX_SOURCE_LEN, utf16_code_units},
};

/// Check whether `path` has the file extension `ext`, ignoring ASCII case.
///
/// This is the canonical extension predicate for handler code. Handlers
/// distinguishing `.rs` from `.feature` paths must call this helper rather
/// than reimplementing the check locally; see the developers' guide for the
/// ownership and composition rules.
///
/// `ext` is supplied without a leading dot. The comparison is
/// case-insensitive over ASCII only, matching how file extensions are
/// conventionally compared on case-preserving filesystems. Paths without an
/// extension never match.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use rstest_bdd_server::handlers::util::has_extension;
///
/// assert!(has_extension(Path::new("steps.rs"), "rs"));
/// assert!(has_extension(Path::new("demo.FEATURE"), "feature"));
/// assert!(!has_extension(Path::new("notes.txt"), "rs"));
/// assert!(!has_extension(Path::new("no_extension"), "rs"));
/// ```
#[must_use]
pub fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|actual| actual.eq_ignore_ascii_case(ext))
}

/// Convert a `gherkin::Span` (byte offsets) to an `lsp::Range` using a cached
/// line index.
///
/// The `gherkin` crate uses byte offsets for spans, while the LSP protocol uses
/// 0-based line and UTF-16 code unit character positions. Byte offsets past the
/// end of the indexed text clamp to the end of the text, and offsets inside a
/// multi-byte character snap forward to the next character boundary.
///
/// # Examples
///
/// ```
/// use gherkin::Span;
/// use line_index::LineIndex;
/// use rstest_bdd_server::handlers::util::span_to_lsp_range;
///
/// let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
/// let index = LineIndex::new(source);
/// let span = Span { start: 32, end: 44 }; // "Given a step"
///
/// let range = span_to_lsp_range(&index, span);
/// assert_eq!(range.start.line, 2, "the span starts on line 2");
/// assert_eq!(
///     range.start.character, 4,
///     "the step keyword starts at column 4"
/// );
/// assert_eq!(range.end.line, 2, "the span ends on line 2");
/// assert_eq!(
///     range.end.character, 16,
///     "the span ends after \"Given a step\""
/// );
/// ```
#[must_use]
pub fn span_to_lsp_range(index: &LineIndex, span: Span) -> Range {
    Range {
        start: byte_offset_to_position(index, span.start),
        end: byte_offset_to_position(index, span.end),
    }
}

/// Convert a `gherkin::Span` (byte offsets) to an `lsp::Range` (0-based line/col).
///
/// This adapter builds a temporary [`LineIndex`] from `source`. Callers that
/// already hold a feature index should call [`span_to_lsp_range`] instead.
///
/// # Arguments
///
/// * `source` - The full source text of the feature file
/// * `span` - The byte offset span to convert
///
/// # Examples
///
/// ```
/// use gherkin::Span;
/// use rstest_bdd_server::handlers::util::gherkin_span_to_lsp_range;
///
/// let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
/// let span = Span { start: 32, end: 44 }; // "Given a step"
/// let range = gherkin_span_to_lsp_range(source, span);
/// assert_eq!(range.start.line, 2);
/// assert_eq!(range.end.line, 2);
/// ```
#[must_use]
pub fn gherkin_span_to_lsp_range(source: &str, span: Span) -> Range {
    if needs_linear_fallback(source.len()) {
        return fallback_span_to_lsp_range(source, span);
    }
    span_to_lsp_range(&LineIndex::new(source), span)
}

/// Convert an LSP position to a byte offset in an indexed feature file.
///
/// The conversion uses the index's cached [`LineIndex`] and the exact source
/// text it was built from, so the two cannot be supplied inconsistently.
///
/// The LSP specification defines character positions as UTF-16 code unit
/// offsets. Characters outside the BMP (code points > 0xFFFF) require two
/// UTF-16 code units (a surrogate pair), so they contribute 2 to the column
/// count, not 1. A column inside a surrogate pair snaps forward to the next
/// character boundary. For example, character 6 in `"hello😀world"` is inside
/// the emoji's surrogate pair and resolves to the start of `world`.
///
/// A column past the end of the line clamps to the line's content end,
/// excluding the newline. A line past the end of the text clamps to the end of
/// the text.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// use rstest_bdd_server::{
///     handlers::util::position_to_byte_offset,
///     indexing::index_feature_source,
///     lsp::Position,
/// };
///
/// let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
/// let index = index_feature_source(PathBuf::from("demo.feature"), source).expect("valid feature");
///
/// // Line 2, column 4 is where "Given" starts.
/// let offset = position_to_byte_offset(&index, Position::new(2, 4));
/// assert_eq!(offset, 32, "\"Given\" starts at byte 32");
/// ```
#[must_use]
pub fn position_to_byte_offset(index: &FeatureFileIndex, position: Position) -> usize {
    position_to_byte_offset_in(index.line_index(), index.source(), position)
}

/// Convert an LSP position using a line index and the source it covers.
fn position_to_byte_offset_in(index: &LineIndex, source: &str, position: Position) -> usize {
    let line = position.line;
    let Some(line_range) = index.line(line) else {
        return usize::from(index.len());
    };
    let line_start = usize::from(line_range.start());
    let content_end = line_content_end(index, line, line_range, source);
    let content_col = u32::try_from(content_end.saturating_sub(line_start)).unwrap_or(u32::MAX);
    let wide_content_col = index
        .to_wide(
            WideEncoding::Utf16,
            LineCol {
                line,
                col: content_col,
            },
        )
        .map_or(content_col, |wide| wide.col);
    let clamped = WideLineCol {
        line,
        col: position.character.min(wide_content_col),
    };
    // The clamp above prevents the overflow that is `to_utf8`'s only failure
    // mode; fall back to the content column so this function remains total.
    let fallback_line_col = LineCol {
        line,
        col: wide_content_col,
    };
    let line_col = index
        .to_utf8(WideEncoding::Utf16, clamped)
        .unwrap_or(fallback_line_col);
    let byte_offset =
        line_start.saturating_add(usize::try_from(line_col.col).unwrap_or(usize::MAX));
    usize::from(snap_to_char_boundary(index, byte_offset.min(content_end)))
}

/// Convert an LSP Position to a byte offset in the source text.
///
/// This is the inverse of `byte_offset_to_position`. It builds a temporary
/// [`LineIndex`] from `source`; callers that already hold a feature index
/// should call [`position_to_byte_offset`] instead.
///
/// The clamping and surrogate-pair behaviour matches [`position_to_byte_offset`].
///
/// # Arguments
///
/// * `source` - The full source text
/// * `position` - The LSP position (0-based line and character)
///
/// # Examples
///
/// ```
/// use rstest_bdd_server::{handlers::util::lsp_position_to_byte_offset, lsp::Position};
///
/// let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
/// // Line 2, column 4 is where "Given" starts
/// let offset = lsp_position_to_byte_offset(source, Position::new(2, 4));
/// assert_eq!(offset, 32);
/// ```
#[must_use]
pub fn lsp_position_to_byte_offset(source: &str, position: Position) -> usize {
    if needs_linear_fallback(source.len()) {
        return fallback_position_to_byte_offset(source, position);
    }
    position_to_byte_offset_in(&LineIndex::new(source), source, position)
}

/// Return whether `source_len` exceeds the line index's supported length.
fn needs_linear_fallback(source_len: usize) -> bool { source_len >= MAX_LINE_INDEX_SOURCE_LEN }

/// Convert a span with the linear scan used before the line index.
///
/// The source-taking adapters use this for sources that `line-index` 0.1.2
/// cannot index without panicking.
fn fallback_span_to_lsp_range(source: &str, span: Span) -> Range {
    Range {
        start: fallback_byte_offset_to_position(source, span.start),
        end: fallback_byte_offset_to_position(source, span.end),
    }
}

/// Convert an LSP position with the linear scan used before the line index.
///
/// The clamping matches the indexed path: columns past a line's content clamp
/// to its content end, and positions beyond the text clamp to the text end.
fn fallback_position_to_byte_offset(source: &str, target: Position) -> usize {
    let Some((line_start, line_len)) = line_bounds(source, target.line) else {
        return source.len();
    };
    line_column_to_byte_offset(source, line_start, line_len, target.character)
}

/// Return the start offset and content length of `line`, if it exists.
fn line_bounds(source: &str, line: u32) -> Option<(usize, usize)> {
    let target = usize::try_from(line).unwrap_or(usize::MAX);
    let mut line_start = 0usize;
    for (index, segment) in source.split_inclusive('\n').enumerate() {
        if index == target {
            let line_len = segment
                .strip_suffix("\r\n")
                .or_else(|| segment.strip_suffix('\n'))
                .map_or(segment.len(), str::len);
            return Some((line_start, line_len));
        }
        line_start += segment.len();
    }
    None
}

/// Convert a UTF-16 column within one line to a byte offset.
fn line_column_to_byte_offset(
    source: &str,
    line_start: usize,
    line_len: usize,
    character: u32,
) -> usize {
    let line_end = line_start.saturating_add(line_len);
    let content = source.get(line_start..line_end).unwrap_or("");
    let mut byte_offset = line_start;
    let mut column = 0u64;
    for ch in content.chars() {
        if column >= u64::from(character) {
            break;
        }
        column += u64::from(utf16_code_units(ch));
        byte_offset += ch.len_utf8();
    }
    byte_offset
}

/// Clamp a wide counter to the LSP's `u32` position components.
fn saturating_u32(value: u64) -> u32 { u32::try_from(value).unwrap_or(u32::MAX) }

/// Convert a byte offset with the linear scan used before the line index.
fn fallback_byte_offset_to_position(source: &str, byte_offset: usize) -> Position {
    let mut line = 0u64;
    let mut col = 0u64;
    let mut current_byte = 0usize;

    for ch in source.chars() {
        if current_byte >= byte_offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += u64::from(utf16_code_units(ch));
        }
        current_byte += ch.len_utf8();
    }

    Position::new(saturating_u32(line), saturating_u32(col))
}

/// Return the byte offset of the end of `line`, excluding its line terminator.
///
/// A line ends with a terminator exactly when a subsequent line exists in the
/// index, so the line range can drop its final byte in that case. A `\n`
/// preceded by `\r` drops both bytes, matching how LSP clients count CRLF
/// line endings.
fn line_content_end(index: &LineIndex, line: u32, line_range: TextRange, source: &str) -> usize {
    let has_terminator = line
        .checked_add(1)
        .is_some_and(|next| index.line(next).is_some());
    let end = usize::from(line_range.end());
    if !has_terminator {
        return end;
    }
    let before_newline = end.saturating_sub(1);
    if source.as_bytes().get(before_newline.saturating_sub(1)) == Some(&b'\r') {
        before_newline.saturating_sub(1)
    } else {
        before_newline
    }
}

/// Snap `byte_offset` forward to the next character boundary.
///
/// Offsets past the end of the indexed text clamp to the end of the text.
/// Offsets that fall inside a multi-byte character advance until the index
/// accepts the position, preserving the forward-snapping behaviour of the
/// linear scan this conversion replaced.
fn snap_to_char_boundary(index: &LineIndex, byte_offset: usize) -> TextSize {
    let mut offset =
        TextSize::try_from(byte_offset).map_or(index.len(), |offset| offset.min(index.len()));
    while offset < index.len() && index.try_line_col(offset).is_none() {
        offset += TextSize::from(1u32);
    }
    offset
}

/// Convert a byte offset to an LSP Position (0-based line and character).
///
/// The LSP specification defines character positions as UTF-16 code unit
/// offsets, so characters outside the BMP contribute 2 to the column count.
/// Offsets past the end of the text clamp to the end of the text, and offsets
/// inside a multi-byte character snap forward to the next boundary.
fn byte_offset_to_position(index: &LineIndex, byte_offset: usize) -> Position {
    let offset = snap_to_char_boundary(index, byte_offset);
    // Snapping guarantees a valid boundary, so these fallbacks are defensive.
    let (line, col) = index
        .try_line_col(offset)
        .map_or((0, 0), |line_col| (line_col.line, line_col.col));
    let wide_line_col = index
        .to_wide(WideEncoding::Utf16, LineCol { line, col })
        .unwrap_or(WideLineCol { line, col });
    Position::new(wide_line_col.line, wide_line_col.col)
}

#[cfg(test)]
mod tests;
