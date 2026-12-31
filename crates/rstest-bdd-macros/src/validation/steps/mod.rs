//! Compile-time step registration and validation.
//!
//! Per-crate definitions enable local strict validation while retaining
//! cross-crate warnings. Attribute macros register definitions here, and the
//! scenario macro rejects Gherkin steps without a corresponding definition.

mod crate_id;
mod messages;
mod registration;
mod scoped;
#[cfg(test)]
mod test_support;

use crate_id::current_crate_id;
use messages::{format_ambiguous_step_error, format_missing_step_error};
#[cfg(test)]
pub(crate) use registration::register_step_for_crate;
use registration::{CrateDefs, REGISTERED, get_step_span, resolve_pattern_matches};
pub(crate) use registration::{register_step, register_step_in_library};
use rstest_bdd_patterns::{CandidateResolution, MutexExt};
pub(crate) use scoped::validate_steps_exist_in_scope;
#[cfg(test)]
pub(crate) use test_support::clear_registered_steps_for_tests;

use crate::{
    StepKeyword,
    parsing::feature::ParsedStep,
    pattern::MacroPattern,
    utils::warnings::emit_warning,
};

/// Select the matching pattern identities through the shared resolution rule.
fn resolve_pattern_matches_for_step(
    step: &ParsedStep,
    candidates: &[&'static MacroPattern],
) -> CandidateResolution {
    resolve_pattern_matches(step, candidates, |pattern| *pattern)
}

/// Validate a single step against registered definitions.
fn validate_single_step(
    step: &ParsedStep,
    kw: StepKeyword,
    defs: Option<&CrateDefs>,
) -> Result<Option<(proc_macro2::Span, String)>, syn::Error> {
    let patterns = defs.map_or(&[][..], |d| d.patterns(kw));
    let span = get_step_span(step);
    let eligible: Vec<&'static MacroPattern> = patterns
        .iter()
        .copied()
        .filter(|pattern| {
            pattern.as_str() == step.text.as_str() || pattern.matches(span, step.text.as_str())
        })
        .collect();
    match resolve_pattern_matches_for_step(step, &eligible) {
        CandidateResolution::Missing => {
            let msg = defs.map_or_else(
                || format_missing_step_error(kw, step, &CrateDefs::default()),
                |d| format_missing_step_error(kw, step, d),
            );
            Ok(Some((span, msg)))
        }
        CandidateResolution::Unique(_) => Ok(None),
        CandidateResolution::Tied(indices) => {
            let matches: Vec<&'static MacroPattern> = indices
                .iter()
                .filter_map(|index| eligible.get(*index).copied())
                .collect();
            let libraries: Vec<(&str, &str)> = matches
                .iter()
                .map(|pattern| ("rstest_bdd::global", pattern.as_str()))
                .collect();
            Err(format_ambiguous_step_error(&matches, step, &libraries))
        }
    }
}

/// Decision on whether to validate steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistryDecision {
    /// Continue validating against the available registry entries.
    Continue,
    /// Skip validation because no local definitions are available.
    Skip,
    /// Skip validation after emitting a registry warning.
    WarnAndSkip,
}

/// Check whether the registry holds definitions for the current crate.
fn validate_registry_state(
    defs: Option<&CrateDefs>,
    crate_id_str: &str,
    strict: bool,
) -> RegistryDecision {
    match defs {
        Some(d) if d.is_empty() && !strict => RegistryDecision::Skip,
        Some(_) => RegistryDecision::Continue,
        None => {
            if strict {
                RegistryDecision::Continue
            } else {
                emit_warning(
                    proc_macro2::Span::call_site(),
                    format!(
                        "step registry has no definitions for crate ID '{crate_id_str}'. This may indicate a registry issue."
                    ),
                    None,
                );
                RegistryDecision::WarnAndSkip
            }
        }
    }
}

/// Validate each step and collect missing ones.
fn validate_individual_steps(
    steps: &[ParsedStep],
    defs: Option<&CrateDefs>,
) -> Result<Vec<(proc_macro2::Span, String)>, syn::Error> {
    steps
        .iter()
        .zip(resolve_keywords(steps))
        .map(|(step, kw)| validate_single_step(step, kw, defs))
        .collect::<Result<Vec<_>, _>>()
        .map(|res| res.into_iter().flatten().collect())
}

/// Ensure all parsed steps have matching definitions.
pub(crate) fn validate_steps_exist(steps: &[ParsedStep], strict: bool) -> Result<(), syn::Error> {
    // Recover from a poisoned lock: entries are inserted atomically, so a
    // panicking macro expansion cannot leave the registry logically invalid.
    let reg = REGISTERED.lock_ignoring_poison();
    let current = current_crate_id();
    let defs_owned = reg.get(current).cloned();
    match validate_registry_state(defs_owned.as_ref(), current, strict) {
        RegistryDecision::Continue => {}
        RegistryDecision::Skip | RegistryDecision::WarnAndSkip => return Ok(()),
    }
    drop(reg);
    let missing = validate_individual_steps(steps, defs_owned.as_ref())?;
    handle_validation_result(&missing, strict)
}

/// Convert missing-step results into strict errors or non-strict warnings.
fn handle_validation_result(
    missing: &[(proc_macro2::Span, String)],
    strict: bool,
) -> Result<(), syn::Error> {
    if missing.is_empty() {
        return Ok(());
    }

    if strict {
        create_strict_mode_error(missing)
    } else {
        emit_non_strict_warnings(missing);
        Ok(())
    }
}

/// Build a strict-mode error from one or more missing steps.
fn create_strict_mode_error(missing: &[(proc_macro2::Span, String)]) -> Result<(), syn::Error> {
    let msg = match missing {
        [(span, only)] => {
            return Err(syn::Error::new(*span, only.clone()));
        }
        _ => missing
            .iter()
            .map(|(_, m)| format!("  - {m}"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let span = missing
        .first()
        .map_or_else(proc_macro2::Span::call_site, |(s, _)| *s);
    Err(syn::Error::new(span, msg))
}

/// Emit non-strict diagnostics for missing step definitions.
fn emit_non_strict_warnings(missing: &[(proc_macro2::Span, String)]) {
    for (span, msg) in missing {
        let loc = span.start();
        if loc.line == 0 && loc.column == 0 {
            emit_warning(
                proc_macro2::Span::call_site(),
                format!("rstest-bdd[non-strict]: {msg}"),
                Some("location unavailable (synthetic or default span)"),
            );
        } else {
            emit_warning(*span, format!("rstest-bdd[non-strict]: {msg}"), None);
        }
    }
}

/// Resolve textual conjunctions ("And"/"But") to the semantic keyword of the
/// preceding step.
///
/// Seeds the chain with the first primary keyword, defaulting to `Given` when
/// none is found.
/// Returns an iterator yielding one keyword per input step.
pub(crate) fn resolve_keywords(
    steps: &[ParsedStep],
) -> impl ExactSizeIterator<Item = crate::StepKeyword> + '_ {
    let mut prev = Some(
        steps
            .iter()
            .find_map(|s| match s.keyword {
                crate::StepKeyword::And | crate::StepKeyword::But => None,
                other => Some(other),
            })
            .unwrap_or(crate::StepKeyword::Given),
    );
    let resolved = steps.iter().map(move |s| s.keyword.resolve(&mut prev));
    debug_assert_eq!(resolved.len(), steps.len());
    resolved
}

#[cfg(test)]
mod tests;
