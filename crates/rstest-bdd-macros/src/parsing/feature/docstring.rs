//! Media-type annotations on docstrings.
//!
//! Gherkin lets a docstring name its media type after the opening delimiter,
//! as in `"""json`. `gherkin` 0.16 does not recognize the annotation: it keeps
//! the token as the first content line and then dedents, and because the
//! token usually sits at column zero little or nothing is dedented, so the
//! step receives `json` followed by the body with much of its source
//! indentation.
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
//! body content are never mistaken for annotations. Delimiter recognition,
//! annotation grammar, and the byte ranges rewritten are owned by
//! [`rstest_bdd_patterns::docstring`], shared with the language server; this
//! module only derives each step's bounded search range from the AST.
//!
//! Scope: this module is private to `parsing::feature` and is called only by
//! `parse_and_load_feature` (or alongside it from tests) once per feature
//! source. Remove it once the pinned `gherkin` release parses media-type
//! annotations itself.

use std::ops::Range;

use gherkin::{Feature, GherkinEnv};
use rstest_bdd_patterns::docstring::{self, locate};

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
pub(crate) fn strip_media_type_from_source(source: &str) -> Result<String, gherkin::ParseError> {
    let feature = Feature::parse(source, GherkinEnv::default())?;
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
///
/// Each step's DocString is located only within the step-bounded search range
/// derived from the AST, so an unclosed opener is never repaired by a later
/// step's closing fence. Recognised annotation ranges are checked for order
/// and disjointness and spliced into one buffer in source order.
fn rewrite_source(source: &str, feature: &Feature) -> Option<String> {
    let mut deletions: Vec<Range<usize>> = annotated_docstrings(source, feature)
        .filter_map(|located| located.annotation)
        .collect();
    if deletions.is_empty() {
        return None;
    }
    deletions.sort_by_key(|range| range.start);
    if !deletions_disjoint(&deletions) {
        return None;
    }
    Some(splice_deletions(source, &deletions))
}

/// Locate the DocString of every step that the parsed AST reports as
/// carrying one, inside its step-bounded search range.
///
/// A synthetic fixture whose spans do not describe `source` cannot supply a
/// search range; such steps are skipped rather than scanned unboundedly.
fn annotated_docstrings<'a>(
    source: &'a str,
    feature: &'a Feature,
) -> impl Iterator<Item = docstring::LocatedDocString> + 'a {
    let source_len = source.len();
    docstring::step_searches(feature, source_len)
        .into_iter()
        .filter(|entry| entry.step.docstring.is_some())
        .filter_map(move |entry| {
            let bounded = entry.search.end <= source_len;
            bounded
                .then(|| locate(source, entry.search))
                .and_then(Result::ok)
                .flatten()
        })
}

/// Whether `deletions`, sorted by start, never overlap.
fn deletions_disjoint(deletions: &[Range<usize>]) -> bool {
    deletions.windows(2).all(|pair| {
        pair.first()
            .zip(pair.get(1))
            .is_some_and(|(a, b)| a.end <= b.start)
    })
}

/// Copy `source`, skipping each deletion range in source order.
fn splice_deletions(source: &str, deletions: &[Range<usize>]) -> String {
    let removed: usize = deletions.iter().map(Range::len).sum();
    let mut output = String::with_capacity(source.len().saturating_sub(removed));
    let mut cursor = 0;
    for deletion in deletions {
        if let Some(before) = source.get(cursor..deletion.start) {
            output.push_str(before);
        }
        cursor = deletion.end;
    }
    if let Some(tail) = source.get(cursor..) {
        output.push_str(tail);
    }
    output
}

#[cfg(test)]
#[path = "docstring/tests.rs"]
mod tests;
