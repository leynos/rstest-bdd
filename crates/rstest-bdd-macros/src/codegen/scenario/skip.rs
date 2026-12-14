//! Scenario skip eligibility.
//!
//! `scenario_allows_skip` is the boundary's `@allow_skipped` decision. It lives
//! apart from the assembly path so callers that only need the tag rule do not
//! depend on code generation.

/// Determine whether inherited scenario tags permit skipping the scenario.
pub(crate) fn scenario_allows_skip(tags: &[String]) -> bool {
    tags.iter().any(|tag| tag == "@allow_skipped")
}
