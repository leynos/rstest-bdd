//! Gherkin `.feature` file indexing support.
//!
//! [`index_feature_source`] and [`index_feature_source_owned`] turn one
//! `.feature` buffer into a [`FeatureFileIndex`] of steps, scenario outlines,
//! and example columns for the language server. Admission runs through the
//! shared `rstest_bdd_patterns::source` helpers under
//! `SERVER_FEATURE_SOURCE_LIMITS`: the raw byte length and UTF-8 are checked
//! before any copy, and a missing terminal line feed is appended in place.
//! Owned callers in `indexing/workspace.rs` and the document handlers pass
//! save or disk text through the owned entry point so that the same buffer is
//! parsed, scanned for spans, and retained by `FeatureFileIndex::new` for
//! cached line indexing. `docstring`, `outline`, and `table` extract
//! expression spans from that retained text, so spans and the line index
//! cannot drift apart.

use std::{ops::Range, path::PathBuf};

use gherkin::{GherkinEnv, StepType};
use rstest_bdd_patterns::source::{
    AdmissionError,
    SERVER_FEATURE_SOURCE_LIMITS,
    SourceLimits,
    check_feature_memory,
    ensure_feature_terminal_lf,
};

use super::{
    FeatureFileIndex,
    FeatureIndexError,
    FeatureIndexParts,
    IndexedDocstring,
    IndexedScenarioOutline,
    IndexedStep,
    IndexedTable,
};

mod outline;
mod table;

use outline::{
    ScenarioStepIndices,
    build_scenario_outline,
    extract_example_columns,
    is_scenario_outline,
};
use rstest_bdd_patterns::docstring;

/// Accumulates indexed steps and scenario outlines during feature indexing.
///
/// Groups the mutable output vectors together to reduce parameter count in
/// `process_scenarios` and `process_rule`.
struct IndexingAccumulators<'a> {
    /// Indexed steps accumulated for the current feature.
    steps: &'a mut Vec<IndexedStep>,
    /// Scenario outlines accumulated for the current feature.
    scenario_outlines: &'a mut Vec<IndexedScenarioOutline>,
}

/// Borrowed feature source used by the span scanners.
#[derive(Clone, Copy, Debug)]
struct FeatureSource<'a>(&'a str);

impl<'a> FeatureSource<'a> {
    /// Wrap feature source text without taking ownership.
    const fn new(source: &'a str) -> Self { Self(source) }

    /// Borrow a source range when its bounds are valid.
    fn get(self, range: Range<usize>) -> Option<&'a str> { self.0.get(range) }

    /// Return the source length in bytes.
    fn len(self) -> usize { self.0.len() }

    /// Return the complete source text.
    fn as_str(&self) -> &'a str { self.0 }
}

/// Parse and index a `.feature` file from source text.
///
/// This is primarily intended for language-server integrations that receive
/// the saved document contents from the client and want to avoid a race with
/// filesystem writes.
///
/// # Errors
///
/// Returns an error when the feature text cannot be parsed as valid Gherkin.
///
/// # Examples
///
/// ```rust,no_run
/// use std::path::PathBuf;
///
/// use rstest_bdd_server::indexing::{FeatureIndexError, index_feature_source};
///
/// # fn main() -> Result<(), FeatureIndexError> {
/// let feature = "Feature: demo\n  Scenario: s\n    Given a message\n";
/// let index = index_feature_source(PathBuf::from("demo.feature"), feature)?;
/// assert_eq!(index.steps.len(), 1);
/// # Ok(())
/// # }
/// ```
pub fn index_feature_source(
    path: PathBuf,
    source: &str,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    index_feature_source_with_limits(path, source, SERVER_FEATURE_SOURCE_LIMITS)
}

/// Admit and copy borrowed feature text under an explicit admission policy.
///
/// Admission happens before copying, so a rejected source never allocates a
/// second buffer. The one retained buffer includes room for the optional LF.
fn index_feature_source_with_limits(
    path: PathBuf,
    source: &str,
    limits: SourceLimits,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    check_feature_memory(source, limits).map_err(feature_admission_error)?;
    // Reserve exactly for the optional synthetic LF; no second copy is made.
    let mut buffer = String::with_capacity(source.len() + usize::from(!source.ends_with('\n')));
    buffer.push_str(source);
    ensure_feature_terminal_lf(&mut buffer);
    index_feature_text(path, buffer)
}

/// Parse and index an owned `.feature` source buffer.
///
/// Disk-backed callers and supplied save text use this entry point so the
/// admitted buffer is retained without a redundant copy: a missing trailing
/// newline is appended in place after admission, parsing and scanning borrow
/// the same allocation, and the constructor moves it into the lined index.
///
/// # Errors
///
/// Returns an error when the source is too large, is not valid UTF-8, or
/// cannot be parsed as valid Gherkin.
pub(crate) fn index_feature_source_owned(
    path: PathBuf,
    source: String,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    index_feature_source_owned_with_limits(path, source, SERVER_FEATURE_SOURCE_LIMITS)
}

/// Parse and index an owned feature buffer with an explicit admission policy.
///
/// The limits are injectable so tests can exercise small boundaries without
/// allocating multi-megabyte fixtures.
fn index_feature_source_owned_with_limits(
    path: PathBuf,
    mut source: String,
    limits: SourceLimits,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    check_feature_memory(&source, limits).map_err(feature_admission_error)?;
    ensure_feature_terminal_lf(&mut source);
    index_feature_text(path, source)
}

/// Parse and index feature text while retaining one owned buffer.
fn index_feature_text(
    path: PathBuf,
    source: String,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    let feature = gherkin::Feature::parse(&source, GherkinEnv::default())?;
    let source_text = FeatureSource::new(&source);

    let mut steps = Vec::new();
    let mut scenario_outlines = Vec::new();

    // Index feature-level background steps and track their indices. The last
    // primary keyword is carried into every following step sequence so a `*`
    // bullet continues the keyword that actually preceded it.
    let mut feature_last_primary = None;
    let feature_background_start = steps.len();
    if let Some(background) = feature.background.as_ref() {
        steps.extend(index_steps_for_container(
            source_text,
            &background.steps,
            background.span.end,
            &mut feature_last_primary,
        )?);
    }
    let feature_background_end = steps.len();
    let feature_background_indices: Vec<usize> =
        (feature_background_start..feature_background_end).collect();

    let mut accumulators = IndexingAccumulators {
        steps: &mut steps,
        scenario_outlines: &mut scenario_outlines,
    };

    let background = BackgroundContext {
        step_indices: &feature_background_indices,
        last_primary: feature_last_primary,
    };
    process_scenarios(
        source_text,
        &feature.scenarios,
        &mut accumulators,
        background,
    )?;

    for rule in &feature.rules {
        process_rule(source_text, rule, &mut accumulators, background)?;
    }

    let example_columns = extract_example_columns(source_text, &feature);

    // Retain the exact normalized text used for parsing. The constructor
    // builds the line index from that same buffer, so cached conversions
    // cannot drift from the spans recorded during indexing.
    Ok(FeatureFileIndex::new(
        path,
        source,
        FeatureIndexParts {
            steps,
            example_columns,
            scenario_outlines,
        },
    ))
}

/// Map shared source-admission failures to feature-index errors.
fn feature_admission_error(error: AdmissionError) -> FeatureIndexError {
    match error {
        AdmissionError::TooLarge {
            len,
            limit,
            domain: _,
        } => FeatureIndexError::SourceTooLarge { len, max: limit },
        AdmissionError::InvalidUtf8 { valid_up_to } => {
            FeatureIndexError::Read(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("feature source is not valid UTF-8 at byte {valid_up_to}"),
            ))
        }
        AdmissionError::Io(error) => FeatureIndexError::Read(error),
    }
}

/// Background steps and inherited keyword for the scenarios of one container.
#[derive(Clone, Copy)]
struct BackgroundContext<'a> {
    /// Indices of background steps in the shared step list.
    step_indices: &'a [usize],
    /// Primary keyword a leading `*` or conjunction inherits.
    last_primary: Option<StepType>,
}

/// Process a list of scenarios, indexing their steps and building scenario outlines.
///
/// Each scenario resolves independently from the inherited background context,
/// so a leading `*` bullet continues the right keyword.
fn process_scenarios(
    source: FeatureSource<'_>,
    scenarios: &[gherkin::Scenario],
    accumulators: &mut IndexingAccumulators<'_>,
    background: BackgroundContext<'_>,
) -> Result<(), FeatureIndexError> {
    for scenario in scenarios {
        let mut last_primary = background.last_primary;
        let step_start_index = accumulators.steps.len();
        accumulators.steps.extend(index_steps_for_container(
            source,
            &scenario.steps,
            docstring::scenario_step_limit(scenario),
            &mut last_primary,
        )?);
        let step_end_index = accumulators.steps.len();

        if is_scenario_outline(scenario) {
            let indices = ScenarioStepIndices {
                start: step_start_index,
                end: step_end_index,
                background: background.step_indices.to_vec(),
            };
            let outline = build_scenario_outline(source, scenario, indices);
            accumulators.scenario_outlines.push(outline);
        }
    }
    Ok(())
}

/// Process a rule, indexing its background (if present) and scenarios.
fn process_rule(
    source: FeatureSource<'_>,
    rule: &gherkin::Rule,
    accumulators: &mut IndexingAccumulators<'_>,
    feature_background: BackgroundContext<'_>,
) -> Result<(), FeatureIndexError> {
    // A rule background runs after the feature background, so it inherits the
    // feature background's last primary keyword.
    let mut last_primary = feature_background.last_primary;
    let rule_background_start = accumulators.steps.len();
    if let Some(background) = rule.background.as_ref() {
        accumulators.steps.extend(index_steps_for_container(
            source,
            &background.steps,
            background.span.end,
            &mut last_primary,
        )?);
    }
    let rule_background_end = accumulators.steps.len();

    // Combine feature-level and rule-level background indices
    let mut combined_background_indices = feature_background.step_indices.to_vec();
    combined_background_indices.extend(rule_background_start..rule_background_end);

    process_scenarios(
        source,
        &rule.scenarios,
        accumulators,
        BackgroundContext {
            step_indices: &combined_background_indices,
            last_primary,
        },
    )
}

/// Index the steps belonging to one feature or rule container.
///
/// `last_primary` carries the primary keyword from preceding containers and
/// receives the last primary keyword indexed here. Indexed steps keep the raw
/// textual keyword for display, while `step_type` is the resolved keyword used
/// for matching. Resolution goes through the shared
/// [`rstest_bdd_patterns::resolve_step_type`] helper, so the language server
/// and the macros agree on wildcard and conjunction semantics.
fn index_steps_for_container(
    source: FeatureSource<'_>,
    steps: &[gherkin::Step],
    container_limit: usize,
    last_primary: &mut Option<StepType>,
) -> Result<Vec<IndexedStep>, FeatureIndexError> {
    let mut indexed = Vec::with_capacity(steps.len());
    for (index, step) in steps.iter().enumerate() {
        let table = step.table.as_ref().map(|t| IndexedTable {
            rows: t.rows.clone(),
            span: t.span,
        });

        let docstring = match step.docstring.as_ref() {
            Some(value) => {
                let search =
                    docstring::step_search_in_sequence(source.len(), steps, index, container_limit)
                        .ok_or(FeatureIndexError::DocstringSpanNotFound(step.span))?;
                let span = docstring::locate(source.as_str(), search)
                    .map_err(|_| FeatureIndexError::DocstringSpanNotFound(step.span))?
                    .ok_or(FeatureIndexError::DocstringSpanNotFound(step.span))?
                    .block;
                Some(IndexedDocstring {
                    value: value.clone(),
                    span: gherkin::Span {
                        start: span.start,
                        end: span.end,
                    },
                })
            }
            None => None,
        };

        indexed.push(IndexedStep {
            keyword: step.keyword.clone(),
            step_type: rstest_bdd_patterns::resolve_step_type(&step.keyword, step.ty, last_primary),
            text: step.value.clone(),
            span: step.span,
            docstring,
            table,
        });
    }
    Ok(indexed)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "background_tests.rs"]
mod background_tests;
