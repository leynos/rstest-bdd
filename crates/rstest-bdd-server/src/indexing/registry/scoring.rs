//! Cached specificity lookups for compiled step definitions.
//!
//! This child module keeps the scored scope query beside its bookkeeping so
//! `registry.rs` stays within the source-line budget. It reads the registry's
//! keyword buckets and cached scores directly.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gherkin::StepType;
use rstest_bdd_patterns::SpecificityScore;

use super::StepDefinitionRegistry;
use crate::indexing::CompiledStepDefinition;

impl StepDefinitionRegistry {
    /// Return keyword-compatible definitions with their cached specificity.
    ///
    /// The returned rows pair each definition identity with the cached score
    /// collected at indexing time, so diagnostics never rescan or rescore a
    /// pattern. Repeated library names contribute definitions once, and one
    /// bucket scan groups matching rows by library so each row is visited
    /// once regardless of how many libraries are selected.
    #[must_use]
    pub(crate) fn steps_for_keyword_in_scope_with_scores(
        &self,
        keyword: StepType,
        libraries: &[String],
    ) -> Vec<(&Arc<CompiledStepDefinition>, SpecificityScore)> {
        let Some(bucket) = self.steps_by_keyword.get(&keyword) else {
            return Vec::new();
        };
        let grouped = self.rows_by_library(bucket);
        let mut selected = Vec::new();
        for library in unique_libraries(libraries) {
            if let Some(rows) = grouped.get(library) {
                selected.extend(rows.iter().copied());
            }
        }
        selected
    }

    /// Group one keyword bucket's rows by library in one pass.
    fn rows_by_library<'a>(
        &'a self,
        bucket: &'a super::KeywordBucket,
    ) -> HashMap<&'a str, Vec<(&'a Arc<CompiledStepDefinition>, SpecificityScore)>> {
        let mut grouped: HashMap<
            &'a str,
            Vec<(&'a Arc<CompiledStepDefinition>, SpecificityScore)>,
        > = HashMap::new();
        for (step, id) in bucket.steps.iter().zip(bucket.ids.iter()) {
            let score = self.specificity_by_id.get(id).copied().unwrap_or_default();
            grouped
                .entry(step.library.as_str())
                .or_default()
                .push((step, score));
        }
        grouped
    }
}

/// Return selected library names once each, preserving first-seen order.
fn unique_libraries(libraries: &[String]) -> Vec<&str> {
    let mut seen: HashSet<&str> = HashSet::with_capacity(libraries.len());
    let mut ordered = Vec::with_capacity(libraries.len());
    for library in libraries {
        let name = library.as_str();
        if seen.insert(name) {
            ordered.push(name);
        }
    }
    ordered
}

/// Compute and cache a step pattern's specificity score at indexing time.
///
/// A scoring-only failure retains the default score and warns at the boundary;
/// the pattern itself already compiled through the registration error path.
pub(super) fn score_for_compiled(pattern: &str) -> SpecificityScore {
    SpecificityScore::calculate(pattern).unwrap_or_else(|err| {
        tracing::warn!(
            pattern = %pattern,
            error = %err,
            "specificity calculation failed for indexed step pattern"
        );
        SpecificityScore::default()
    })
}
