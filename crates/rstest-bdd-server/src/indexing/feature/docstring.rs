//! Docstring span detection helpers.
//!
//! Fence recognition lives in the shared `rstest-bdd-patterns::docstring`
//! utility so the macros and the language server agree on what a `DocString` is.
//! This module supplies the per-step source bounds the server derives from the
//! parsed AST and turns the located range into a `gherkin::Span`.

use gherkin::{Background, Feature, Rule, Scenario, Span, Step, Table};
use rstest_bdd_patterns::docstring::find_doc_string;

use super::FeatureSource;

/// Lightweight wrapper for trimmed line content during table scanning.
#[derive(Clone, Copy, Debug)]
pub(super) struct LineContent<'a>(&'a str);

impl<'a> LineContent<'a> {
    /// Wrap a borrowed line for scanning.
    pub(super) fn new(line: &'a str) -> Self { Self(line) }

    /// Return the unmodified line content.
    pub(super) fn as_str(&self) -> &'a str { self.0 }

    /// Return the line content with leading whitespace removed.
    pub(super) fn trim_start(&self) -> &'a str { self.0.trim_start() }
}

impl AsRef<str> for LineContent<'_> {
    fn as_ref(&self) -> &str { self.0 }
}

/// Bounded source range in which a step's `DocString` must appear.
///
/// The range starts at the first byte of the line after the step directive and
/// ends at the next AST element or container boundary, so one step can never
/// donate its `DocString` to another.
pub(super) fn docstring_search_range(
    source: FeatureSource<'_>,
    step: &Step,
    container_end: usize,
) -> Option<std::ops::Range<usize>> {
    let text = source.as_str();
    let directive_end = step.span.end.min(text.len());
    let line_end = text.get(directive_end..)?.find('\n')?;
    let start = directive_end.checked_add(line_end)?.checked_add(1)?;
    let end = docstring_end_bound(step, container_end, text.len());
    Some(start..end.max(start))
}

/// Pick the earliest boundary after `step` within its container.
///
/// A `DocString` precedes any data table in the grammar, so a table bounds the
/// search.
fn docstring_end_bound(step: &Step, container_end: usize, source_len: usize) -> usize {
    let table_start = step
        .table
        .as_ref()
        .map_or(usize::MAX, |table: &Table| table.span.start);
    table_start.min(container_end).min(source_len)
}

/// Find the span of `step`'s `DocString` within `container_end`.
///
/// Returns the complete argument span, from the opening line's first byte
/// through the closing fence.
pub(super) fn find_docstring_span(
    source: FeatureSource<'_>,
    step: &Step,
    container_end: usize,
) -> Option<Span> {
    let range = docstring_search_range(source, step, container_end)?;
    let located = find_doc_string(source.as_str(), range)?;
    let complete = located.complete();
    Some(Span {
        start: complete.start,
        end: complete.end,
    })
}

/// Resolve the container end for a background span within its owner.
pub(super) fn background_end(
    background: &Background,
    owner_end: usize,
    source_len: usize,
) -> usize {
    boundary(background.span.end, owner_end, source_len)
}

/// Resolve the container end for a scenario, bounded before its Examples.
pub(super) fn scenario_end(scenario: &Scenario, owner_end: usize, source_len: usize) -> usize {
    let examples_start = scenario
        .examples
        .first()
        .map_or(scenario.span.end, |examples| examples.span.start);
    boundary(examples_start, owner_end, source_len)
}

/// Resolve the container end for a rule within the feature.
pub(super) fn rule_end(rule: &Rule, owner_end: usize, source_len: usize) -> usize {
    boundary(rule.span.end, owner_end, source_len)
}

/// Resolve a feature-level container end.
pub(super) fn feature_end(feature: &Feature, source_len: usize) -> usize {
    boundary(feature.span.end, source_len, source_len)
}

/// Choose the smaller positive boundary, clamped to the source length.
fn boundary(span_end: usize, owner_end: usize, source_len: usize) -> usize {
    let candidate = if span_end == 0 { owner_end } else { span_end };
    candidate.min(owner_end).min(source_len)
}
