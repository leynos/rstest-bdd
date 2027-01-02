//! Scenario extraction from a flattened scenario entry.
//!
//! `extract_scenario_steps` selects an entry by flattened index, while
//! `extract_entry_steps` consumes a borrowed [`ScenarioEntry`] directly so
//! callers that already iterate `scenario_view::iter_scenarios` visit each
//! entry once instead of re-traversing the feature.

use gherkin::{Feature, Step};

use super::{
    ParsedStep,
    ScenarioData,
    scenario_view::{ScenarioEntry, scenario_at, scenario_count},
};
use crate::utils::errors::error_to_tokens;

/// Extract the scenario data for the given feature and flattened index.
///
/// The index addresses the selection order documented by
/// `scenario_view::iter_scenarios`: feature-level scenarios first, then
/// rule-owned scenarios.
pub(crate) fn extract_scenario_steps(
    feature: &Feature,
    index: Option<usize>,
) -> Result<ScenarioData, proc_macro2::TokenStream> {
    let idx = index.unwrap_or(0);
    let Some(entry) = scenario_at(feature, idx) else {
        let msg = format!(
            "scenario index out of range: {} (available: {})",
            idx,
            scenario_count(feature)
        );
        let err = syn::Error::new(proc_macro2::Span::call_site(), msg);
        return Err(error_to_tokens(&err));
    };
    extract_entry_steps(entry)
}

/// Extract the scenario data for a borrowed flattened scenario entry.
///
/// Callers that already iterate `scenario_view::iter_scenarios` pass the entry
/// directly, so each entry is visited once instead of re-traversing the
/// feature to reach a flattened index.
pub(crate) fn extract_entry_steps(
    entry: ScenarioEntry<'_>,
) -> Result<ScenarioData, proc_macro2::TokenStream> {
    let scenario = entry.scenario();
    let scenario_name = scenario.name.clone();
    let scenario_line = u32::try_from(scenario.position.line).map_err(|_| {
        let msg = format!(
            "scenario line number out of range: {} (maximum supported: u32::MAX = 4,294,967,295)",
            scenario.position.line,
        );
        error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), msg))
    })?;

    let steps = iter_parsed_steps_with_background(entry)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| error_to_tokens(&err))?;
    let step_lines: Vec<Option<u32>> = steps.iter().map(|step| step.source.line).collect();
    debug_assert_eq!(
        steps.len(),
        step_lines.len(),
        "every extracted step must carry exactly one source line",
    );

    let base_tags = entry.base_tags();
    let examples = crate::parsing::examples::extract_examples(scenario, &base_tags)?;

    Ok(ScenarioData {
        name: scenario_name,
        rule_name: entry.rule_name().map(str::to_owned),
        steps,
        step_lines,
        examples,
        tags: base_tags,
        line: scenario_line,
    })
}

/// Return scenario steps with their source lines, prefixing the backgrounds.
///
/// The entry already owns the background composition, so this helper appends
/// the scenario's own steps and converts each one, resolving `*` wildcards
/// against the step sequence that actually executes. Each step keeps its own
/// authored keyword and line, so a feature or rule background step names
/// itself rather than the scenario it precedes.
fn iter_parsed_steps_with_background(
    entry: ScenarioEntry<'_>,
) -> impl Iterator<Item = Result<ParsedStep, syn::Error>> + '_ {
    let mut last_primary = None;
    entry
        .background_steps()
        .chain(entry.scenario().steps.iter())
        .map(move |step| parsed_step_with_resolved_keyword(step, &mut last_primary))
}

/// Convert one Gherkin step, resolving its effective primary keyword.
///
/// The shared resolver in `rstest-bdd-patterns` recognizes `*` from the raw
/// keyword and carries the preceding primary type through the composed
/// backgrounds and steps. Textual English `And` and `But` keep their
/// conjunction variant for the existing look-ahead fold; every other step
/// takes the resolved primary type.
fn parsed_step_with_resolved_keyword(
    step: &Step,
    last_primary: &mut Option<gherkin::StepType>,
) -> Result<ParsedStep, syn::Error> {
    let mut parsed = ParsedStep::try_from(step)?;
    let effective = rstest_bdd_patterns::resolve_step_type(&step.keyword, step.ty, last_primary);
    if !matches!(
        parsed.keyword,
        crate::StepKeyword::And | crate::StepKeyword::But
    ) {
        parsed.keyword = crate::StepKeyword::try_from(effective).map_err(|err| {
            syn::Error::new(
                proc_macro2::Span::call_site(),
                format!("unsupported step keyword in feature file: {err}"),
            )
        })?;
    }
    Ok(parsed)
}
