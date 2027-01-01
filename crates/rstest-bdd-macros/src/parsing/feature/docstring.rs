//! Recovering attributed `DocString`s from feature source text.
//!
//! The pinned `gherkin` 0.16 parser keeps an opening annotation as the first
//! line of the docstring value and then dedents, so an annotation such as
//! `"""json` contaminates the body and usually defeats dedenting. Rather than
//! rewriting the source before parsing, the loader parses the original
//! snapshot once and lowers each AST-confirmed `DocString` from the same bytes:
//! the shared `rstest_bdd_patterns::docstring` locator finds the bounded fence
//! range, this module splits off the opaque annotation, reconstructs the
//! equivalent bare-fence payload, and applies the parser's own dedent.
//!
//! The search range for a step is derived from the parsed AST by the shared
//! `step_searches` helper, so one step can never donate its argument to a
//! neighbour. A range whose first non-trivia line is not a fence, or whose
//! scan fails, means the source and AST disagree; that is reported as a
//! diagnostic rather than silently producing a bare string.

use std::collections::HashMap;

use gherkin::Feature;
use rstest_bdd_patterns::docstring::{self, LocatedDocString, StepSearch};
use textwrap::dedent;

/// One recovered `DocString`: normalized content plus attribution metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoweredDocString {
    /// Dedented body text, byte-identical to the bare-fence form.
    pub(crate) content: String,
    /// Trimmed opaque opening annotation, when the opening line carried one.
    pub(crate) annotation: Option<String>,
    /// One-based opening-fence location, as a `(line, column)` pair.
    pub(crate) source: Option<(u32, u32)>,
}

impl LoweredDocString {
    /// Borrow the normalized body.
    pub(crate) fn content(&self) -> &str { &self.content }

    /// Borrow the opaque annotation, when present.
    pub(crate) fn annotation(&self) -> Option<&str> { self.annotation.as_deref() }
}

/// Why a `DocString` annotation could not be located or lowered.
///
/// The loader fails with a diagnostic naming the feature path instead of
/// treating a source/AST disagreement as an unannotated feature.
#[derive(Debug)]
pub(crate) enum LowerError {
    /// The bounded scan reported an error within a step's search range.
    Locate {
        /// Span of the step whose DocString could not be located.
        step: gherkin::Span,
        /// What the bounded scan reported inside that step's search range.
        error: docstring::DocStringScanError,
    },
    /// The AST and source disagree about the step's DocString: its range lies
    /// outside the source or the range contains no opening fence even though
    /// the AST reports a DocString.
    Mismatch {
        /// Span of the step whose DocString could not be found.
        step: gherkin::Span,
        /// The range that was searched.
        search: std::ops::Range<usize>,
    },
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Locate { step, error } => write!(
                formatter,
                "cannot locate the DocString of step at bytes {}..{}: {error}",
                step.start, step.end
            ),
            Self::Mismatch { step, search } => write!(
                formatter,
                "the DocString of step at bytes {}..{} was not found in the searched range \
                 {}..{}",
                step.start, step.end, search.start, search.end
            ),
        }
    }
}

impl std::error::Error for LowerError {}

/// Locate and lower the `DocString` of every step in `feature`.
///
/// Returns a map from each owning step's byte offset (`step.span.start`) to
/// its lowered metadata. Real parsed steps have distinct start offsets, so the
/// lookup identifies a step without relying on any synthetic zero spans.
///
/// # Errors
///
/// Returns [`LowerError`] when an AST-confirmed `DocString` cannot be located
/// in its bounded source range, which means the snapshot and AST disagree.
pub(crate) fn lower_feature_docstrings(
    feature: &Feature,
    source: &str,
) -> Result<HashMap<usize, LoweredDocString>, LowerError> {
    let mut recovered = HashMap::new();
    for entry in docstring::step_searches(feature, source.len())
        .into_iter()
        .filter(|entry| entry.step.docstring.is_some())
    {
        let lowered = lower_step(source, &entry)?;
        recovered.insert(entry.step.span.start, lowered);
    }
    Ok(recovered)
}

/// Lower one AST-confirmed step's `DocString` inside its bounded search range.
///
/// # Errors
///
/// Returns [`LowerError::Mismatch`] when the search range holds no opening
/// fence, and [`LowerError::Locate`] when the bounded scan fails.
fn lower_step(source: &str, entry: &StepSearch<'_>) -> Result<LoweredDocString, LowerError> {
    let span = entry.step.span;
    let search = entry.search.clone();
    let located = locate_in(source, span, &search)?;
    let content = dedent(reconstruct_body(source, &located));
    let location = location_of(source, located.opener.start);
    Ok(LoweredDocString {
        content,
        annotation: located.annotation_text(source).map(str::to_owned),
        source: Some(location),
    })
}

/// Locate the step's `DocString`, mapping scan errors and mismatches.
fn locate_in(
    source: &str,
    step: gherkin::Span,
    search: &std::ops::Range<usize>,
) -> Result<LocatedDocString, LowerError> {
    let found = docstring::locate(source, search.clone())
        .map_err(|error| LowerError::Locate { step, error })?;
    found.ok_or_else(|| LowerError::Mismatch {
        step,
        search: search.clone(),
    })
}

/// Borrow the equivalent bare-fence payload from the located source.
///
/// The raw body begins immediately after the opening fence, so for a
/// multiline block it carries the opening line's suffix, its line ending,
/// the body and the closing line's indentation; for a same-line block it is
/// the enclosed text. Removing only the opening line's suffix leaves exactly
/// the text the parser receives for a bare fence: the opening line's line
/// ending, the raw body and the closing indentation. A body line resembling a
/// label is never touched.
fn reconstruct_body<'a>(source: &'a str, located: &'a LocatedDocString) -> &'a str {
    let Some(content) = source.get(located.content.clone()) else {
        return "";
    };
    if located.is_same_line {
        return content;
    }
    let Some(suffix) = source.get(located.suffix.clone()) else {
        return content;
    };
    content.strip_prefix(suffix).unwrap_or(content)
}

/// Convert a byte offset into a one-based `(line, column)` Unicode-scalar
/// location.
fn location_of(source: &str, offset: usize) -> (u32, u32) {
    let clamped = offset.min(source.len());
    let prefix = source.get(..clamped).unwrap_or("");
    let line = prefix
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        .saturating_add(1);
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let column = source
        .get(line_start..clamped)
        .map_or(1, |text| text.chars().count().saturating_add(1));
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
