//! Resolving a scenario step to its single most specific definition.
//!
//! Translation happens in two stages, and the split between them is what this
//! module exists to keep visible. *Matching* asks which registered definitions
//! could accept the text: an exact pattern lookup, then a parameterized scan
//! over the selected libraries. *Selection* asks which of those matches to run,
//! and refuses when two are equally specific rather than guessing.
//!
//! The refusal is the point. `#[step_library]` makes it normal for several
//! libraries to define the same phrase, so a tie means the scenario's scope was
//! under-specified, and picking a winner by declaration order or first match
//! would silently run a step from a library the scenario never named. Instead
//! the tie is reported as [`StepLookupError`] carrying the scope and every
//! candidate's source location, so the diagnostic names the definitions the
//! author has to choose between.
//!
//! Matching and selection are also the two halves of the usage-marking
//! invariant. Resolution here is pure: it reads the registry and returns a
//! definition without recording anything. Recording happens in
//! [`super::ResolvedStep::new`], which the metadata lookups call on the way out
//! when a resolution succeeds. Keeping resolution side-effect free is what lets
//! the language server and preflight checks resolve steps without making them
//! look executed, while `cargo bdd unused` still reflects the steps that
//! actually ran.

use hashbrown::HashSet;
use rstest_bdd_patterns::{
    CandidateRank,
    CandidateResolution,
    SpecificityScore,
    resolve_candidates,
};

use super::{STEP_MAP, STEPS_BY_LIBRARY, Step, library::StepScope, library_for_step};
use crate::types::{PatternStr, StepKeyword, StepText};

/// Ambiguity found while resolving a scoped step.
#[derive(Clone, Debug)]
pub struct StepLookupError {
    /// Keyword used by the scenario step.
    pub keyword: StepKeyword,
    /// Scenario step text.
    pub text: String,
    /// Closed library list used for resolution.
    pub scope: StepScope,
    /// Equally specific matching definitions.
    pub candidates: Vec<&'static Step>,
}

impl std::fmt::Display for StepLookupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let selected = self
            .scope
            .libraries()
            .iter()
            .map(|library| library.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let candidates = self
            .candidates
            .iter()
            .map(|step| {
                format!(
                    "{} '{}' at {}:{}",
                    library_for_step(step).as_str(),
                    step.pattern.as_str(),
                    step.file,
                    step.line
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        write!(
            formatter,
            "ambiguous {} '{}'; selected libraries: [{}]; candidates: {}",
            self.keyword.as_str(),
            self.text,
            selected,
            candidates
        )
    }
}

impl std::error::Error for StepLookupError {}

/// Resolve a step whose registered pattern text exactly matches the input.
pub(super) fn resolve_exact_step(
    scope: StepScope,
    keyword: StepKeyword,
    pattern: PatternStr<'_>,
) -> Result<Option<&'static Step>, StepLookupError> {
    let matches = exact_matches(scope, keyword, pattern.as_str());
    resolve_matches(scope, keyword, pattern.as_str(), &matches)
}

/// Resolve the most specific registered step matching the supplied text.
pub(super) fn resolve_step(
    scope: StepScope,
    keyword: StepKeyword,
    text: StepText<'_>,
) -> Result<Option<&'static Step>, StepLookupError> {
    // Fast path: raw exact pattern text is its own top class, so no regex
    // scan is needed when at least one exact definition exists.
    let exact = exact_matches(scope, keyword, text.as_str());
    if !exact.is_empty() {
        return resolve_matches(scope, keyword, text.as_str(), &exact);
    }

    let matches: Vec<&'static Step> = scoped_steps(scope)
        .filter(|step| step.keyword == keyword && step.pattern.matches(text.as_str()))
        .collect();
    resolve_matches(scope, keyword, text.as_str(), &matches)
}

/// Look up exact pattern text in the selected libraries, deduplicating scope
/// references so a repeated library contributes its definition once.
fn exact_matches(scope: StepScope, keyword: StepKeyword, pattern: &str) -> Vec<&'static Step> {
    let mut seen_libraries = HashSet::new();
    scope
        .libraries()
        .iter()
        .filter(|library| seen_libraries.insert(**library))
        .filter_map(|library| STEP_MAP.get(&(*library, keyword, pattern)).copied())
        .collect()
}

/// Visit registered steps in selected libraries, once per selected library.
fn scoped_steps(scope: StepScope) -> impl Iterator<Item = &'static Step> {
    let mut seen_libraries = HashSet::new();
    scope
        .libraries()
        .iter()
        .filter(move |library| seen_libraries.insert(**library))
        .flat_map(|library| STEPS_BY_LIBRARY.get(library).into_iter().flatten().copied())
}

/// Compute the specificity score for a step, logging any errors.
///
/// A pattern that cannot be scored is treated as least specific rather than as
/// a hard failure: the pattern was already compiled by `STEP_MAP`, so a scoring
/// error here is a defect in one definition, and degrading that definition's
/// rank keeps every other scenario in the binary runnable.
fn step_specificity(step: &Step) -> SpecificityScore {
    step.pattern.specificity().unwrap_or_else(|e| {
        tracing::warn!(
            "specificity calculation failed for pattern '{}': {e}",
            step.pattern.as_str()
        );
        SpecificityScore::default()
    })
}

/// Select the unique maximally ranked candidate, or report every tied one.
///
/// Ranking delegates to the shared resolution operation: an exact raw pattern
/// outranks regex-only matches, and specificity orders those matches. Ties
/// retain every identity for the ambiguity diagnostic; no match is `Ok(None)`.
fn resolve_matches(
    scope: StepScope,
    keyword: StepKeyword,
    text: &str,
    matches: &[&'static Step],
) -> Result<Option<&'static Step>, StepLookupError> {
    let ranks: Vec<CandidateRank> = matches
        .iter()
        .copied()
        .map(|step| {
            let rank_score = step_specificity(step);
            if step.pattern.as_str() == text {
                CandidateRank::exact(rank_score)
            } else {
                CandidateRank::regex(rank_score)
            }
        })
        .collect();
    match resolve_candidates(&ranks) {
        CandidateResolution::Missing => Ok(None),
        CandidateResolution::Unique(index) => Ok(matches.get(index).copied()),
        CandidateResolution::Tied(indices) => {
            let mut candidates: Vec<&'static Step> = indices
                .into_iter()
                .filter_map(|index| matches.get(index).copied())
                .collect();
            candidates.sort_by_key(|step| {
                let library = library_for_step(step);
                (
                    library.as_str(),
                    step.pattern.as_str(),
                    step.file,
                    step.line,
                )
            });
            Err(StepLookupError {
                keyword,
                text: text.to_owned(),
                scope,
                candidates,
            })
        }
    }
}
