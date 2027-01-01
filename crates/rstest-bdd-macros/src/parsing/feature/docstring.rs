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
//! The search range for a step runs from the line after its directive to the
//! next element in the enclosing container, so one step can never donate its
//! argument to a neighbour. A range whose first non-trivia line is not a fence
//! means the source and AST disagree; that is reported as a diagnostic rather
//! than silently producing a bare string.

use std::collections::HashMap;

use gherkin::{Feature, Rule, Scenario, Step};
use rstest_bdd_patterns::docstring::find_doc_string;
use textwrap::dedent;

/// One recovered `DocString`: normalized content plus attribution metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoweredDocString {
    /// Dedented body text, byte-identical to the bare-fence form.
    pub(crate) content: String,
    /// Trimmed opening annotation, when the opening line carried one.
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

/// The feature source snapshot a parsed AST was recovered from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SourceSnapshot<'a> {
    /// Original feature text, before any trailing-newline normalization.
    original: &'a str,
    /// Parser input: `original`, plus a newline when it lacked one.
    parsed: &'a str,
}

impl<'a> SourceSnapshot<'a> {
    /// Pair the original source with the exact text handed to the parser.
    pub(crate) fn new(original: &'a str, parsed: &'a str) -> Self { Self { original, parsed } }

    /// Borrow the parsed input text.
    fn parsed(self) -> &'a str { self.parsed }

    /// Length of the parser input.
    fn original_len(self) -> usize { self.original.len() }
}

/// Locate and lower the `DocString` of every step in `feature`.
///
/// Returns a map from each owning step's byte offset (`step.span.start`) to
/// its lowered metadata. Real parsed steps have distinct start offsets, so the
/// lookup identifies a step without relying on any synthetic zero spans.
///
/// # Errors
///
/// Returns a diagnostic message when an AST-confirmed `DocString` cannot be found
/// in its bounded source range, which means the snapshot and AST disagree.
pub(crate) fn lower_feature_docstrings(
    feature: &Feature,
    snapshot: SourceSnapshot<'_>,
) -> Result<HashMap<usize, LoweredDocString>, String> {
    let mut lowerer = DocstringLowerer {
        snapshot,
        recovered: HashMap::new(),
    };
    lowerer.walk_feature(feature)?;
    Ok(lowerer.recovered)
}

/// Traversal state recovering `DocString`s from one source snapshot.
struct DocstringLowerer<'a> {
    /// The parsed source snapshot.
    snapshot: SourceSnapshot<'a>,
    /// Lowered `DocString`s keyed by the owning step's start offset.
    recovered: HashMap<usize, LoweredDocString>,
}

impl DocstringLowerer<'_> {
    /// Visit every container of `feature` in source order.
    fn walk_feature(&mut self, feature: &Feature) -> Result<(), String> {
        let feature_end = self.clamp(feature.span.end);
        if let Some(background) = feature.background.as_ref() {
            self.walk_steps(&background.steps, feature_end)?;
        }
        for scenario in &feature.scenarios {
            self.walk_scenario(scenario, feature_end)?;
        }
        for rule in &feature.rules {
            self.walk_rule(rule, feature_end)?;
        }
        Ok(())
    }

    /// Visit a scenario's steps, bounded by its own end and examples.
    fn walk_scenario(&mut self, scenario: &Scenario, container_end: usize) -> Result<(), String> {
        let end = self.element_end(scenario.span.end, container_end);
        self.walk_steps(&scenario.steps, end)
    }

    /// Visit a rule's background and scenarios.
    fn walk_rule(&mut self, rule: &Rule, feature_end: usize) -> Result<(), String> {
        let end = self.element_end(rule.span.end, feature_end);
        if let Some(background) = rule.background.as_ref() {
            let background_end = self.element_end(background.span.end, end);
            self.walk_steps(&background.steps, background_end)?;
        }
        for scenario in &rule.scenarios {
            self.walk_scenario(scenario, end)?;
        }
        Ok(())
    }

    /// Visit a sequence of steps, each bounded before the next step's start.
    fn walk_steps(&mut self, steps: &[Step], container_end: usize) -> Result<(), String> {
        for (index, step) in steps.iter().enumerate() {
            let next_start = steps.get(index + 1).map(|next| next.span.start);
            let end = next_start.map_or(container_end, |start| start.min(container_end));
            self.walk_step(step, end)?;
        }
        Ok(())
    }

    /// Recover one step's `DocString`, when the AST carries one.
    fn walk_step(&mut self, step: &Step, end: usize) -> Result<(), String> {
        if step.docstring.is_none() {
            return Ok(());
        }
        let lowered = self.lower(step, end)?;
        let key = step.span.start;
        if let Some(existing) = self.recovered.insert(key, lowered) {
            let _ = existing;
        }
        Ok(())
    }

    /// Lower the `DocString` of `step`, bounded by `end` in the source.
    fn lower(&self, step: &Step, end: usize) -> Result<LoweredDocString, String> {
        let parsed = self.snapshot.parsed();
        let range = step_range(parsed, step, self.snapshot.original_len(), end);
        let Some(located) = find_doc_string(parsed, range.clone()) else {
            return Err(Self::disagreement(step, &range));
        };
        let content = dedent(reconstruct_body(parsed, &located));
        let source = location_of(parsed, located.opening().start);
        Ok(LoweredDocString {
            content,
            annotation: located.annotation().map(str::to_owned),
            source: Some(source),
        })
    }

    /// Build the diagnostic for an AST-confirmed `DocString` that the source
    /// does not carry at its bounded position.
    fn disagreement(step: &Step, range: &std::ops::Range<usize>) -> String {
        format!(
            "feature source and parsed AST disagree about the doc string of step \
             '{} {}' near byte {}..{}",
            step.keyword.trim(),
            step.value,
            range.start,
            range.end
        )
    }

    /// Clamp a parser offset to the original source length.
    fn clamp(&self, offset: usize) -> usize { offset.min(self.snapshot.original_len()) }

    /// Resolve an element's end, falling back to its container when the parser
    /// recorded no span (synthetic fixtures).
    fn element_end(&self, end: usize, container_end: usize) -> usize {
        if end == 0 {
            container_end
        } else {
            self.clamp(end)
        }
    }
}

/// Bounded byte range in `source` where `step`'s `DocString` must appear.
///
/// The range starts at the first byte of the line after the step directive and
/// ends at the next AST element or container boundary. The step's directive
/// line is excluded so the opener cannot be matched on the directive itself.
fn step_range(
    source: &str,
    step: &Step,
    original_len: usize,
    end: usize,
) -> std::ops::Range<usize> {
    let directive_end = step.span.end.min(original_len).min(source.len());
    let start = source
        .get(directive_end..)
        .and_then(|tail| tail.find('\n'))
        .map_or(directive_end, |offset| directive_end + offset + 1);
    start..end.max(start).min(source.len())
}

/// Borrow the equivalent bare-fence payload from the located source.
///
/// The body range begins immediately after the opening fence line's content,
/// or immediately after the opening fence for an inline `DocString`, so it is
/// already the exact text the parser receives for a bare fence: the opening
/// line's line ending (if any) followed by the raw body and closing
/// indentation.
fn reconstruct_body<'a>(
    source: &'a str,
    located: &'a rstest_bdd_patterns::docstring::SourceDocString,
) -> &'a str {
    located.body_source(source).unwrap_or("")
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
