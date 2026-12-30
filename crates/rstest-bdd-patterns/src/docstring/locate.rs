//! Bounded DocString location and annotation recognition.

use std::ops::Range;

use super::scan::{
    ClosingLine, OpeningLine, find_closing, first_statement_line, parse_opening, range_within,
    without_line_ending,
};
use super::{DocStringScanError, LocatedDocString};

/// Locate the DocString in `source` that starts inside `search`.
///
/// `search` is the owning step's search range: it begins at the start of the
/// line after the step directive line and ends at the next AST element (the
/// next step, the enclosing container boundary, or the attached table's
/// start). Blank and comment lines are skipped; the first other line must
/// open a DocString, whose matching closing fence must also lie inside
/// `search`.
///
/// The function never reads outside `search`.
///
/// # Errors
///
/// Returns [`DocStringScanError::InvalidRange`] when `search` is inverted or
/// outside `source`, [`DocStringScanError::UnexpectedStatement`] when a line
/// that is not blank, comment or opener precedes the DocString, and
/// [`DocStringScanError::MissingClosingFence`] when the range ends first.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::docstring::{DocStringScanError, locate};
///
/// let source = concat!(
///     "Feature: f\n",
///     "  Scenario: s\n",
///     "    Given a step\n",
///     "      ```text\n",
///     "      body\n",
///     "      ```\n",
///     "    And another\n",
/// );
/// let start = source.find("```text").expect("opener is present");
/// let end = source.find("And another").expect("next step is present");
/// let location = locate(source, start..end)
///     .expect("scan succeeds")
///     .expect("a DocString is present");
/// assert_eq!(location.annotation_text(source), Some("text"));
/// assert_eq!(
///     location.block.clone().and_then(|range| source.get(range)),
///     Some("      ```text\n      body\n      ```"),
///     "the block covers the opening line through the closing fence line"
/// );
///
/// // A step range that ends before the closer never borrows a later fence.
/// let Err(error) = locate(source, start..end - 1) else {
///     panic!("the truncated range has no closing fence");
/// };
/// assert!(matches!(error, DocStringScanError::MissingClosingFence { .. }));
/// ```
pub fn locate(
    source: &str,
    search: Range<usize>,
) -> Result<Option<LocatedDocString>, DocStringScanError> {
    let invalid = DocStringScanError::InvalidRange {
        start: search.start,
        end: search.end,
    };
    if search.start > search.end || search.start > source.len() || search.end > source.len() {
        return Err(invalid);
    }
    let Some(window) = source.get(search.clone()) else {
        return Err(invalid);
    };
    let Some(statement_start) = first_statement_line(window, search.start) else {
        return Ok(None);
    };
    let unexpected = DocStringScanError::UnexpectedStatement {
        offset: statement_start,
    };
    let Some(opener) = parse_opening(source, statement_start) else {
        return Err(unexpected);
    };
    scan_after_opener(source, &opener, &search).map(Some)
}

/// Scan from the opening line to its matching closer, inside `search`.
fn scan_after_opener(
    source: &str,
    opening: &OpeningLine,
    search: &Range<usize>,
) -> Result<LocatedDocString, DocStringScanError> {
    let unexpected = DocStringScanError::UnexpectedStatement {
        offset: opening.line_start,
    };
    let opener_end = opening.fence_start + opening.fence.as_str().len();
    let opener = range_within(source, search, opening.fence_start, opener_end).ok_or(unexpected)?;
    let suffix = range_within(source, search, opener_end, opening.line_body_end).ok_or(unexpected)?;
    let indent = range_within(source, search, opening.line_start, opening.fence_start).ok_or(unexpected)?;
    let suffix_text = source.get(suffix.clone()).ok_or(unexpected)?;

    if let Some((content, closer)) = same_line_closing(source, search, &opener, suffix_text, opening)
    {
        let block = range_within(source, search, opening.line_start, opening.line_body_end)
            .ok_or(unexpected)?;
        return Ok(LocatedDocString {
            fence: opening.fence,
            opener,
            closer,
            content,
            is_same_line: true,
            block,
            indent,
            suffix,
            annotation: None,
        });
    }

    let closing = find_closing(source, opening, search)?;
    let content = range_within(source, search, opening.line_end, closing.line_start)
        .ok_or(unexpected)?;
    let block_end = closing_block_end(source, &closing).ok_or(unexpected)?;
    let block = range_within(source, search, opening.line_start, block_end).ok_or(unexpected)?;
    let annotation = annotation_in_suffix(source, search, suffix_text, suffix.start);
    Ok(LocatedDocString {
        fence: opening.fence,
        opener,
        closer: closing.fence,
        content,
        is_same_line: false,
        block,
        indent,
        suffix,
        annotation,
    })
}

/// End of a closing fence line's body: the fence line without its ending.
fn closing_block_end(source: &str, closing: &ClosingLine) -> Option<usize> {
    let raw = source.get(closing.line_start..closing.line_body_end)?;
    Some(closing.line_start + without_line_ending(raw).len())
}

/// Detect a same-line close such as `"""json"""`.
///
/// Mirrors `gherkin`'s rule: the body runs until the first occurrence of the
/// matching fence, which must be followed only by optional spaces or tabs to
/// the end of the line.
fn same_line_closing(
    source: &str,
    search: &Range<usize>,
    opener: &Range<usize>,
    suffix_text: &str,
    opening: &OpeningLine,
) -> Option<(Range<usize>, Range<usize>)> {
    let fence = opening.fence.as_str();
    let index = suffix_text.find(fence)?;
    let closer_start = opener.end + index;
    let closer_end = closer_start + fence.len();
    let after = suffix_text.get(index + fence.len()..)?;
    if !after.trim_matches([' ', '\t']).is_empty() {
        return None;
    }
    let closer = range_within(source, search, closer_start, closer_end)?;
    let content = range_within(source, search, opener.end, closer.start)?;
    Some((content, closer))
}

/// Recognise the annotation grammar in a multiline opening suffix.
///
/// The grammar is the one established for the `gherkin` 0.16 workaround:
/// optional ASCII spaces or tabs, a single token starting with an ASCII
/// alphanumeric and continuing with ASCII alphanumerics or `.`, `+`, `-`,
/// `_`, `/`, optional whitespace, and optional parameters after the first
/// `;` whose contents are not validated. The returned range covers the whole
/// trimmed suffix, parameters included.
fn annotation_in_suffix(
    source: &str,
    search: &Range<usize>,
    suffix_text: &str,
    suffix_start: usize,
) -> Option<Range<usize>> {
    let leading = suffix_text.len() - suffix_text.trim_start_matches([' ', '\t']).len();
    let trimmed = suffix_text.get(leading..)?.trim_end_matches([' ', '\t']);
    let token = trimmed.split_once(';').map_or(trimmed, |(token, _)| token);
    let token = token.trim_matches([' ', '\t']);
    let accepted = token
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric())
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-' | '_' | '/'));
    if !accepted {
        return None;
    }
    let start = suffix_start + leading;
    let end = start + trimmed.len();
    range_within(source, search, start, end)
}
