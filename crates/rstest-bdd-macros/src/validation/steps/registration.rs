//! Step-definition registry and shared ranking adapters.
//!
//! Attribute macros register compiled step patterns here during expansion.
//! This module owns the process registry, the per-crate index used by
//! validation, and the adapter that turns macro pattern matching into the
//! shared candidate-resolution ranks.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use rstest_bdd_patterns::{
    CandidateRank,
    CandidateResolution,
    MutexExt,
    SpecificityScore,
    resolve_candidates,
};

use super::crate_id::{current_crate_id, normalize_crate_id};
use crate::{
    StepKeyword,
    parsing::feature::ParsedStep,
    pattern::MacroPattern,
    utils::warnings::emit_warning,
};

/// Step definitions indexed by their normalized crate identifier.
pub(super) type Registry = HashMap<Box<str>, CrateDefs>;

/// Step patterns registered for one crate, grouped by semantic keyword.
#[derive(Default, Clone)]
pub(super) struct CrateDefs {
    /// Registered patterns indexed by their step keyword.
    pub(super) by_kw: HashMap<StepKeyword, Vec<&'static MacroPattern>>,
    /// Registered patterns indexed by their lexical step-library identity.
    pub(super) scoped_by_kw: HashMap<(Box<str>, StepKeyword), Vec<RegisteredStep>>,
}

/// One locally visible step definition and the library that owns it.
#[derive(Clone)]
pub(super) struct RegisteredStep {
    /// Compiled pattern registered by the step attribute macro.
    pub(super) pattern: &'static MacroPattern,
    /// Stable lexical library identity used during macro expansion.
    pub(super) library: Box<str>,
    /// Source coordinates rendered while the span is still thread-local.
    pub(super) source_location: String,
}

impl CrateDefs {
    /// Return patterns registered for one semantic keyword.
    pub(super) fn patterns(&self, kw: StepKeyword) -> &[&'static MacroPattern] {
        self.by_kw.get(&kw).map_or(&[], Vec::as_slice)
    }

    /// Determine whether this crate has no registered step patterns.
    pub(super) fn is_empty(&self) -> bool { self.by_kw.values().all(Vec::is_empty) }

    /// Return locally visible definitions selected by the supplied closed scope.
    ///
    /// Repeated scope entries name the same library and contribute its
    /// definitions once, so a repeated library cannot manufacture a tie.
    pub(super) fn scoped_patterns(
        &self,
        kw: StepKeyword,
        libraries: &[Box<str>],
    ) -> Vec<&RegisteredStep> {
        let mut seen: Vec<&str> = Vec::with_capacity(libraries.len());
        let mut selected = Vec::new();
        for library in libraries {
            if seen.contains(&library.as_ref()) {
                continue;
            }
            seen.push(library.as_ref());
            if let Some(definitions) = self.scoped_by_kw.get(&(library.clone(), kw)) {
                selected.extend(definitions.iter());
            }
        }
        selected
    }

    /// Return whether every selected library is visible to this macro.
    pub(super) fn knows_all_libraries(&self, libraries: &[Box<str>]) -> bool {
        libraries
            .iter()
            .all(|library| self.scoped_by_kw.keys().any(|(known, _)| known == library))
    }

    /// Return matching definitions that exist locally but outside the scope.
    pub(super) fn matching_unselected(
        &self,
        kw: StepKeyword,
        step: &ParsedStep,
        libraries: &[Box<str>],
    ) -> Vec<&RegisteredStep> {
        self.scoped_by_kw
            .iter()
            .filter(|((library, candidate_kw), _)| {
                *candidate_kw == kw && !libraries.iter().any(|selected| selected == library)
            })
            .flat_map(|(_, definitions)| definitions)
            .filter(|definition| {
                definition.pattern.as_str() == step.text.as_str()
                    || definition
                        .pattern
                        .regex(get_step_span(step))
                        .is_match(&step.text)
            })
            .collect()
    }
}

/// Global registry of step definitions.
///
/// Patterns are leaked into static memory and stored for the process lifetime.
/// Registration occurs during macro expansion and test initialization, so
/// total allocation is bounded by the step definitions registered in the
/// current compilation session. Entries are grouped by crate to enable
/// fast, crate-scoped lookups during validation.
pub(super) static REGISTERED: LazyLock<Mutex<Registry>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Lexical destination for a registered step definition.
#[derive(Clone, Copy)]
struct StepRegistrationScope<'a> {
    /// Identifies the crate that owns the step definition.
    crate_id: &'a str,
    /// Names the lexical library that contains the definition.
    library: &'a str,
    /// Controls whether the legacy global index receives the definition.
    add_to_global: bool,
}

/// Leak, compile, and register a global step pattern for macro expansion.
fn register_step_inner(keyword: StepKeyword, pattern: &syn::LitStr, crate_id: impl AsRef<str>) {
    register_step_in_library_inner(
        keyword,
        pattern,
        StepRegistrationScope {
            crate_id: crate_id.as_ref(),
            library: "rstest_bdd::global",
            add_to_global: true,
        },
    );
}

/// Leak, compile, and register one step pattern in a named lexical library.
fn register_step_in_library_inner(
    keyword: StepKeyword,
    pattern: &syn::LitStr,
    scope: StepRegistrationScope<'_>,
) {
    let leaked: &'static str = Box::leak(pattern.value().into_boxed_str());
    let stored: &'static MacroPattern = Box::leak(Box::new(MacroPattern::new(leaked)));
    let _ = stored.regex(pattern.span());
    // Recover from a poisoned lock: entries are inserted atomically, so a
    // panicking macro expansion cannot leave the registry logically invalid.
    let mut reg = REGISTERED.lock_ignoring_poison();
    let crate_id = normalize_crate_id(scope.crate_id);
    let defs = reg.entry(crate_id).or_default();
    if scope.add_to_global {
        defs.by_kw.entry(keyword).or_default().push(stored);
    }
    defs.scoped_by_kw
        .entry((scope.library.into(), keyword))
        .or_default()
        .push(RegisteredStep {
            pattern: stored,
            library: scope.library.into(),
            source_location: format_span_location(pattern.span()),
        });
}

/// Record a step definition so scenarios can validate against it.
///
/// Steps are registered for the current crate.
pub(crate) fn register_step(keyword: StepKeyword, pattern: &syn::LitStr) {
    register_step_inner(keyword, pattern, current_crate_id());
}

/// Record an inline-library step definition without making it global.
pub(crate) fn register_step_in_library(keyword: StepKeyword, pattern: &syn::LitStr, library: &str) {
    let crate_id = current_crate_id();
    register_step_in_library_inner(
        keyword,
        pattern,
        StepRegistrationScope {
            crate_id,
            library,
            add_to_global: false,
        },
    );
}

#[cfg(test)]
pub(crate) fn register_step_for_crate(keyword: StepKeyword, literal: &str, crate_id: &str) {
    let lit = syn::LitStr::new(literal, proc_macro2::Span::call_site());
    register_step_inner(keyword, &lit, crate_id);
}

/// Return the diagnostic span for a step.
pub(super) fn get_step_span(step: &ParsedStep) -> proc_macro2::Span {
    #[cfg(feature = "compile-time-validation")]
    {
        step.span
    }
    #[cfg(not(feature = "compile-time-validation"))]
    {
        proc_macro2::Span::call_site()
    }
}

/// Compute one candidate's rank, warning when scoring fails.
pub(super) fn candidate_rank(pattern: &'static MacroPattern, text: &str) -> CandidateRank {
    let score = pattern.specificity().unwrap_or_else(|message| {
        emit_warning(
            proc_macro2::Span::call_site(),
            format!(
                "rstest-bdd: specificity calculation failed for pattern '{}': {message}",
                pattern.as_str()
            ),
            None,
        );
        SpecificityScore::default()
    });
    if pattern.as_str() == text {
        CandidateRank::exact(score)
    } else {
        CandidateRank::regex(score)
    }
}

/// Select the matching pattern identities through the shared resolution rule.
pub(super) fn resolve_pattern_matches<T>(
    step: &ParsedStep,
    candidates: &[T],
    pattern_of: impl Fn(&T) -> &'static MacroPattern,
) -> CandidateResolution {
    let ranks: Vec<CandidateRank> = candidates
        .iter()
        .map(|candidate| candidate_rank(pattern_of(candidate), step.text.as_str()))
        .collect();
    resolve_candidates(&ranks)
}

/// Render source coordinates, treating an unset coordinate pair as absent.
pub(super) fn format_location(line: usize, column: usize) -> String {
    match (line, column) {
        (0, 0) => String::new(),
        _ => format!("line {line}, column {column}"),
    }
}

/// Render the source coordinates available from the proc-macro span.
fn format_span_location(span: proc_macro2::Span) -> String {
    let location = span.start();
    format_location(location.line, location.column)
}
