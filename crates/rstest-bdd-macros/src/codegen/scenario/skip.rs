//! Scenario skip eligibility.
//!
//! `scenario_allows_skip` reads the inherited tags for the `@allow_skipped`
//! marker. Outline substitution no longer lives here: the header-aware check
//! in `mod.rs` decides whether an outline needs the substitution path.

/// Determine whether inherited scenario tags permit skipping the scenario.
pub(crate) fn scenario_allows_skip(tags: &[String]) -> bool {
    tags.iter().any(|tag| tag == "@allow_skipped")
}
