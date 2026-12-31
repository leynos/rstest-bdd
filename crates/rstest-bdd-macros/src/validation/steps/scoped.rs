//! Scope-aware compile-time step validation and diagnostics.

use std::fmt::Write;

use rstest_bdd_patterns::{CandidateRank, CandidateResolution, MutexExt, resolve_candidates};

use super::{
    CrateDefs,
    REGISTERED,
    current_crate_id,
    get_step_span,
    handle_validation_result,
    registration::{RegisteredStep, candidate_rank},
    resolve_keywords,
};
use crate::{StepKeyword, parsing::feature::ParsedStep};

/// Validate steps against the exact lexical libraries selected by a scenario.
///
/// Unknown libraries can come from another crate or an out-of-line module, so
/// runtime lookup remains authoritative in that case.
pub(crate) fn validate_steps_exist_in_scope(
    steps: &[ParsedStep],
    libraries: &[Box<str>],
    strict: bool,
) -> Result<(), syn::Error> {
    let reg = REGISTERED.lock_ignoring_poison();
    let defs_owned = reg.get(current_crate_id()).cloned();
    let Some(defs) = defs_owned.as_ref() else {
        return Ok(());
    };
    if !defs.knows_all_libraries(libraries) {
        return Ok(());
    }
    drop(reg);
    let missing = steps
        .iter()
        .zip(resolve_keywords(steps))
        .map(|(step, keyword)| validate_scoped_step(step, keyword, defs, libraries))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    handle_validation_result(&missing, strict)
}

/// Validate one step against locally visible definitions in the selected scope.
fn validate_scoped_step(
    step: &ParsedStep,
    keyword: StepKeyword,
    defs: &CrateDefs,
    libraries: &[Box<str>],
) -> Result<Option<(proc_macro2::Span, String)>, syn::Error> {
    let span = get_step_span(step);
    let eligible: Vec<&RegisteredStep> = defs
        .scoped_patterns(keyword, libraries)
        .into_iter()
        .filter(|definition| {
            definition.pattern.as_str() == step.text.as_str()
                || definition.pattern.matches(span, step.text.as_str())
        })
        .collect();
    let ranks: Vec<CandidateRank> = eligible
        .iter()
        .map(|definition| candidate_rank(definition.pattern, step.text.as_str()))
        .collect();
    match resolve_candidates(&ranks) {
        CandidateResolution::Missing => Ok(Some((
            span,
            format_scoped_missing_step_error(step, keyword, defs, libraries),
        ))),
        CandidateResolution::Unique(_) => Ok(None),
        CandidateResolution::Tied(indices) => {
            let matches: Vec<&RegisteredStep> = indices
                .iter()
                .filter_map(|index| eligible.get(*index).copied())
                .collect();
            Err(format_scoped_ambiguity_error(
                step, keyword, libraries, &matches,
            ))
        }
    }
}

/// Format a missing-step diagnostic that explains the closed selected scope.
fn format_scoped_missing_step_error(
    step: &ParsedStep,
    keyword: StepKeyword,
    defs: &CrateDefs,
    libraries: &[Box<str>],
) -> String {
    let selected = format_library_list(libraries);
    let mut message = format!(
        "No matching step definition found for '{} {}'. Selected libraries: [{selected}]",
        keyword.as_str(),
        step.text,
    );
    let candidates = defs.matching_unselected(keyword, step, libraries);
    if !candidates.is_empty() {
        message.push_str("\nMatching definitions exist only in unselected libraries:");
        for candidate in candidates {
            let _ = write!(
                message,
                "\n  - {}: '{}' ({})",
                candidate.library,
                candidate.pattern.as_str(),
                candidate.source_location,
            );
        }
        let _ = write!(
            message,
            "\nAdd the required library to libraries = [{selected}, …]."
        );
    }
    message
}

/// Format ambiguity without allowing selected-library order to decide.
fn format_scoped_ambiguity_error(
    step: &ParsedStep,
    keyword: StepKeyword,
    libraries: &[Box<str>],
    candidates: &[&RegisteredStep],
) -> syn::Error {
    let selected = format_library_list(libraries);
    let mut message = format!(
        "Ambiguous step definition for '{} {}'. Selected libraries: [{selected}]",
        keyword.as_str(),
        step.text,
    );
    let mut ordered: Vec<&RegisteredStep> = candidates.to_vec();
    ordered.sort_by(|left, right| {
        left.library
            .cmp(&right.library)
            .then_with(|| left.pattern.as_str().cmp(right.pattern.as_str()))
            .then_with(|| left.source_location.cmp(&right.source_location))
    });
    for candidate in ordered {
        let _ = write!(
            message,
            "\n  - {}: '{}' ({})",
            candidate.library,
            candidate.pattern.as_str(),
            candidate.source_location,
        );
    }
    syn::Error::new(get_step_span(step), message)
}

/// Render selected libraries in declaration order for diagnostics.
fn format_library_list(libraries: &[Box<str>]) -> String {
    libraries
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<_>>()
        .join(", ")
}
