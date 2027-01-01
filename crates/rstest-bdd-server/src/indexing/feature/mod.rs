//! Gherkin `.feature` file indexing support.

use std::{borrow::Cow, ops::Range, path::PathBuf};

use gherkin::{GherkinEnv, StepType};

use super::{
    FeatureFileIndex,
    FeatureIndexError,
    FeatureIndexParts,
    IndexedDocstring,
    IndexedScenarioOutline,
    IndexedStep,
    IndexedTable,
};

mod docstring;
mod outline;
mod table;

use docstring::{background_end, feature_end, find_docstring_span, rule_end, scenario_end};
use outline::{
    ScenarioStepIndices,
    build_scenario_outline,
    extract_example_columns,
    is_scenario_outline,
};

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
    fn new(source: &'a str) -> Self { Self(source) }

    /// Return the complete source text.
    fn as_str(&self) -> &'a str { self.0 }

    /// Borrow a source range when its bounds are valid.
    fn get(&self, range: Range<usize>) -> Option<&'a str> { self.0.get(range) }
}

/// Bounded source window for one feature container.
#[derive(Clone, Copy)]
struct ContainerView<'a> {
    /// Feature source text.
    source: FeatureSource<'a>,
    /// Exclusive end offset of the container in the source.
    end: usize,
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
    // Reject an oversized source before normalization copies it.
    check_source_len(
        normalized_source_len(source),
        crate::util::MAX_LINE_INDEX_SOURCE_LEN,
    )?;
    let source = normalize_source_text(source);
    index_feature_text(path, FeatureSource::new(source.as_ref()))
}

/// Parse and index an owned `.feature` source buffer.
///
/// Disk-backed callers use this entry point so a missing trailing newline is
/// appended in place before the index takes its required owned source copy.
///
/// # Errors
///
/// Returns an error when the feature text cannot be parsed as valid Gherkin.
pub(crate) fn index_feature_source_owned(
    path: PathBuf,
    mut source: String,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    // Reject an oversized source before the missing-newline append can
    // reallocate and copy it.
    check_source_len(
        normalized_source_len(&source),
        crate::util::MAX_LINE_INDEX_SOURCE_LEN,
    )?;
    if !source.ends_with('\n') {
        source.push('\n');
    }
    index_feature_text(path, FeatureSource::new(&source))
}

/// Parse and index normalized feature text.
fn index_feature_text(
    path: PathBuf,
    source: FeatureSource<'_>,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    index_feature_text_with_limit(path, source, crate::util::MAX_LINE_INDEX_SOURCE_LEN)
}

/// Parse and index normalized feature text with an explicit source-size limit.
///
/// The limit is a parameter so tests can exercise the guard without allocating
/// a multi-gigabyte source.
fn index_feature_text_with_limit(
    path: PathBuf,
    source: FeatureSource<'_>,
    max_source_len: usize,
) -> Result<FeatureFileIndex, FeatureIndexError> {
    // Reject unindexable sources before parsing or copying them, so an
    // oversized invalid source reports the size limit rather than a parse
    // failure.
    check_source_len(source.as_str().len(), max_source_len)?;
    let feature = gherkin::Feature::parse(source.as_str(), GherkinEnv::default())?;

    let mut steps = Vec::new();
    let mut scenario_outlines = Vec::new();

    // Index feature-level background steps and track their indices. The last
    // primary keyword is carried into every following step sequence so a `*`
    // bullet continues the keyword that actually preceded it.
    let mut feature_last_primary = None;
    let feature_background_start = steps.len();
    let source_len = source.as_str().len();
    let feature_limit = feature_end(&feature, source_len);
    if let Some(background) = feature.background.as_ref() {
        let end = background_end(background, feature_limit, source_len);
        steps.extend(index_steps_for_container(
            source,
            &background.steps,
            end,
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
    let feature_view = ContainerView {
        source,
        end: feature_limit,
    };

    let background = BackgroundContext {
        step_indices: &feature_background_indices,
        last_primary: feature_last_primary,
    };
    process_scenarios(
        feature_view,
        &feature.scenarios,
        &mut accumulators,
        background,
    )?;

    for rule in &feature.rules {
        process_rule(feature_view, rule, &mut accumulators, background)?;
    }

    let example_columns = extract_example_columns(source, &feature);

    // Retain the exact normalized text used for parsing. The constructor
    // builds the line index from that same buffer, so cached conversions
    // cannot drift from the spans recorded during indexing.
    let source_text = source.as_str().to_owned();

    Ok(FeatureFileIndex::new(
        path,
        source_text,
        FeatureIndexParts {
            steps,
            example_columns,
            scenario_outlines,
        },
    ))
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
    view: ContainerView<'_>,
    scenarios: &[gherkin::Scenario],
    accumulators: &mut IndexingAccumulators<'_>,
    background: BackgroundContext<'_>,
) -> Result<(), FeatureIndexError> {
    let source = view.source;
    let source_len = source.as_str().len();
    for scenario in scenarios {
        let mut last_primary = background.last_primary;
        let step_start_index = accumulators.steps.len();
        let end = scenario_end(scenario, view.end, source_len);
        accumulators.steps.extend(index_steps_for_container(
            source,
            &scenario.steps,
            end,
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
    view: ContainerView<'_>,
    rule: &gherkin::Rule,
    accumulators: &mut IndexingAccumulators<'_>,
    feature_background: BackgroundContext<'_>,
) -> Result<(), FeatureIndexError> {
    let source = view.source;
    let source_len = source.as_str().len();
    let this_rule_end = rule_end(rule, view.end, source_len);
    // A rule background runs after the feature background, so it inherits the
    // feature background's last primary keyword.
    let mut last_primary = feature_background.last_primary;
    let rule_background_start = accumulators.steps.len();
    if let Some(background) = rule.background.as_ref() {
        let end = background_end(background, this_rule_end, source_len);
        accumulators.steps.extend(index_steps_for_container(
            source,
            &background.steps,
            end,
            &mut last_primary,
        )?);
    }
    let rule_background_end = accumulators.steps.len();

    // Combine feature-level and rule-level background indices
    let mut combined_background_indices = feature_background.step_indices.to_vec();
    combined_background_indices.extend(rule_background_start..rule_background_end);

    process_scenarios(
        ContainerView {
            source,
            end: this_rule_end,
        },
        &rule.scenarios,
        accumulators,
        BackgroundContext {
            step_indices: &combined_background_indices,
            last_primary,
        },
    )
}

/// Reject source lengths that the line index cannot represent.
///
/// `line-index` 0.1.2 asserts that the indexed text is shorter than
/// `u32::MAX`; indexing a longer source would panic instead of returning a
/// recoverable error.
fn check_source_len(len: usize, max: usize) -> Result<(), FeatureIndexError> {
    if len >= max {
        return Err(FeatureIndexError::SourceTooLarge { len, max });
    }
    Ok(())
}

/// Return the source length after the trailing-newline normalization.
///
/// The length is computed without copying, so the entry points can reject an
/// oversized source before normalization allocates.
fn normalized_source_len(source: &str) -> usize {
    if source.ends_with('\n') {
        source.len()
    } else {
        source.len().saturating_add(1)
    }
}

/// Ensure feature source text ends with a newline for stable span scanning.
fn normalize_source_text(source: &str) -> Cow<'_, str> {
    if source.ends_with('\n') {
        return Cow::Borrowed(source);
    }
    Cow::Owned(format!("{source}\n"))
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
    container_end: usize,
    last_primary: &mut Option<StepType>,
) -> Result<Vec<IndexedStep>, FeatureIndexError> {
    let mut indexed = Vec::with_capacity(steps.len());
    for (step_index, step) in steps.iter().enumerate() {
        let table = step.table.as_ref().map(|t| IndexedTable {
            rows: t.rows.clone(),
            span: t.span,
        });

        let docstring = match step.docstring.as_ref() {
            Some(value) => {
                let end = steps
                    .get(step_index + 1)
                    .map_or(container_end, |next| next.span.start.min(container_end));
                let span = find_docstring_span(source, step, end)
                    .ok_or(FeatureIndexError::DocstringSpanNotFound(step.span))?;
                Some(IndexedDocstring {
                    value: value.clone(),
                    span,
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
