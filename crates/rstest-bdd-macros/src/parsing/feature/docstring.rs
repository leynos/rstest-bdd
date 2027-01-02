//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token usually sits at column zero little or nothing is dedented, so the
//! step receives `json` followed by the body with much of its source
//! indentation.
//!
//! `rewrite_source_if_needed` removes the annotation from the delimiter
//! line before the feature is parsed for code generation. The parser then
//! sees the same input as a bare docstring and applies its own dedent to the
//! original body whitespace, so the result is byte-identical. Stripping the
//! parsed value instead could not reproduce this: the parser has already
//! erased whitespace-only lines whose content influenced its dedent prefix.
//!
//! The rewrite is driven by a first parse: only a step's own docstring opener
//! is rewritten, so description lines, comments containing the delimiter, and
//! body content are never mistaken for annotations. Delimiter recognition,
//! annotation grammar, and the byte ranges rewritten are owned by
//! [`rstest_bdd_patterns::docstring`], shared with the language server; this
//! module only derives each step's bounded search range from the AST.
//!
//! Scope: this module is private to `parsing::feature` and is called only by
//! `parse_and_load_feature` (or alongside it from tests) once per feature
//! source. Remove it once the pinned `gherkin` release parses media-type
//! annotations itself.

use std::fmt;

use gherkin::{Feature, Span};
use rstest_bdd_patterns::docstring::{self, DocStringScanError, StepSearch, locate};

/// Why a DocString annotation could not be located or removed.
///
/// The loader fails with a diagnostic naming the feature path instead of
/// treating a source/AST disagreement as an unannotated feature.
#[derive(Debug)]
pub(crate) enum StripError {
    /// The source is not valid Gherkin. Only the test-only convenience wrapper
    /// parses a source itself; the loader maps its leading parse error through
    /// the feature-path parse diagnostic before calling the rewrite.
    #[cfg(test)]
    Parse(gherkin::ParseError),
    /// The pinned parser accepted the source, then its AST and the source
    /// disagreed about a step's DocString.
    Locate {
        /// Span of the step whose DocString could not be found.
        step: Span,
        /// What the bounded scan reported inside that step's search range.
        error: DocStringScanError,
    },
    /// The AST and source disagree about the step's DocString: its range lies
    /// outside the source or the range contains no opening fence even though
    /// the AST reports a DocString.
    LocateMismatch {
        /// Span of the step whose DocString could not be found.
        step: Span,
        /// The range that was searched.
        search: std::ops::Range<usize>,
    },
    /// The located annotation ranges were not disjoint and ordered, so the
    /// splice refused them.
    SpliceFailed {
        /// Span of the first step whose annotation could not be spliced.
        step: Span,
    },
}

impl fmt::Display for StripError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(test)]
            Self::Parse(error) => write!(formatter, "{error}"),
            Self::Locate { step, error } => write!(
                formatter,
                "cannot locate the DocString of step at bytes {}..{}: {error}",
                step.start, step.end
            ),
            Self::LocateMismatch { step, search } => write!(
                formatter,
                "the DocString of step at bytes {}..{} was not found in the searched range \
                 {}..{}",
                step.start, step.end, search.start, search.end
            ),
            Self::SpliceFailed { step } => write!(
                formatter,
                "the annotations starting at the step at bytes {}..{} could not be removed \
                 from the source",
                step.start, step.end
            ),
        }
    }
}

impl std::error::Error for StripError {}

/// Remove media-type annotations from docstring delimiter lines in `source`.
///
/// The source is parsed first to locate each step's docstring opener. A line
/// is rewritten when that opener's text after the delimiter is a single
/// media-type token beginning with an ASCII letter or digit, optionally
/// followed by `;` parameters. A same-line docstring is content and is left
/// unchanged. Bare delimiters, closing delimiters, description lines, and
/// body content are left untouched.
///
/// This convenience wrapper parses `source` itself. The feature loader calls
/// [`rewrite_source_if_needed`] with the feature it already parsed so the
/// source is parsed at most once before deciding whether to rewrite.
///
/// # Errors
///
/// Returns a [`StripError`]: the parser error when `source` is not valid
/// Gherkin, or a location/splice error when the parsed AST and the source
/// disagree. The loader reports it with the feature path; a parse error runs
/// the Examples validation over the original source.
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
pub(crate) fn strip_media_type_from_source(source: &str) -> Result<String, StripError> {
    let feature =
        Feature::parse(source, gherkin::GherkinEnv::default()).map_err(StripError::Parse)?;
    Ok(rewrite_source(source, &feature)?.unwrap_or_else(|| source.to_owned()))
}

/// Rewrite media-type annotations using an already parsed feature.
///
/// Returns `Ok(None)` when no opener carries an annotation, so the caller can
/// reuse the parsed feature without allocating a second source buffer or
/// parsing again. Otherwise the derived source is temporary and only its
/// spans are interpreted against it.
///
/// # Errors
///
/// Returns [`StripError`] when the AST and source disagree about a step's
/// DocString or the annotation splice is refused.
pub(super) fn rewrite_source_if_needed(
    source: &str,
    feature: &Feature,
) -> Result<Option<String>, StripError> {
    rewrite_source(source, feature)
}

/// Build the rewritten source when at least one opener is annotated.
///
/// Each step's DocString is located only within the step-bounded search range
/// derived from the AST, so an unclosed opener is never repaired by a later
/// step's closing fence. Recognized annotation ranges are checked for order
/// and disjointness and spliced into one buffer in source order.
///
/// # Errors
///
/// Returns [`StripError`] for a step whose DocString cannot be located in its
/// bounded search range, or when the splice refuses the collected ranges.
fn rewrite_source(source: &str, feature: &Feature) -> Result<Option<String>, StripError> {
    let mut deletions = Vec::new();
    let mut first_step = None;
    for located in step_docstrings(source, feature)? {
        let Some(annotation) = located.located.annotation else {
            continue;
        };
        if first_step.is_none() {
            first_step = Some(located.step);
        }
        deletions.push(annotation);
    }
    let Some(step) = first_step else {
        return Ok(None);
    };
    docstring::splice_removals(source, deletions)
        .map(Some)
        .ok_or(StripError::SpliceFailed { step })
}

/// A located step DocString paired with the owning step's span for diagnostics.
#[derive(Clone, Debug)]
struct LocatedStepDocString {
    /// Span of the step whose DocString was located; span offsets are source
    /// byte offsets.
    step: Span,
    /// The DocString within the step's bounded search range.
    located: docstring::LocatedDocString,
}

/// Locate the DocString of every step that the parsed AST reports as
/// carrying one, inside its step-bounded search range.
///
/// # Errors
///
/// Returns [`StripError::Locate`] when the scan reports an error within a
/// step's range and [`StripError::LocateMismatch`] when a step the AST reports
/// as carrying a DocString has no opening fence in its range. The splice
/// itself rejects overlapping or out-of-order ranges as
/// [`StripError::SpliceFailed`].
fn step_docstrings(
    source: &str,
    feature: &Feature,
) -> Result<Vec<LocatedStepDocString>, StripError> {
    let source_len = source.len();
    let mut located = Vec::new();
    for entry in docstring::step_searches(feature, source_len)
        .into_iter()
        .filter(|entry| entry.step.docstring.is_some())
    {
        located.push(locate_step_docstring(source, &entry)?);
    }
    Ok(located)
}

/// Locate one step's DocString and pair it with the owning step's span.
///
/// The caller supplies only steps whose AST entry carries a DocString, so a
/// missing opener is a source/AST mismatch and therefore an error rather than
/// an absent annotation.
///
/// # Errors
///
/// Returns [`StripError::Locate`] when the bounded scan fails and
/// [`StripError::LocateMismatch`] when the AST reports a DocString that the
/// range does not contain.
fn locate_step_docstring(
    source: &str,
    entry: &StepSearch<'_>,
) -> Result<LocatedStepDocString, StripError> {
    let step = entry.step.span;
    let source_len = source.len();
    let search = &entry.search;
    if search.start > search.end || search.end > source_len {
        return Err(StripError::LocateMismatch {
            step,
            search: search.clone(),
        });
    }
    let found =
        locate(source, search.clone()).map_err(|error| StripError::Locate { step, error })?;
    let located = found.ok_or_else(|| StripError::LocateMismatch {
        step,
        search: search.clone(),
    })?;
    Ok(LocatedStepDocString { step, located })
}

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
