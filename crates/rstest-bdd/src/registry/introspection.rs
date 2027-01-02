//! Registry introspection helpers for diagnostic tooling.
//!
//! Exposes queries over the global step registry — unused steps, duplicate
//! definitions, and a JSON dump — consumed by `cargo bdd` and test-suite
//! health checks.

use hashbrown::HashMap;
use rstest_bdd_patterns::MutexExt;

use super::{Step, StepKey, USED_STEPS, all_steps, library_for_step};

/// Return registered steps that were never executed.
#[must_use]
pub fn unused_steps() -> Vec<&'static Step> {
    let used = USED_STEPS.lock_ignoring_poison();
    all_steps()
        .into_iter()
        .filter(|s| !used.contains(&(library_for_step(s), s.keyword, s.pattern.as_str())))
        .collect()
}

/// Group step definitions that share a keyword and pattern.
#[must_use]
pub fn duplicate_steps() -> Vec<Vec<&'static Step>> {
    let mut groups: HashMap<StepKey, Vec<&'static Step>> = HashMap::new();
    for step in all_steps() {
        groups
            .entry((library_for_step(step), step.keyword, step.pattern.as_str()))
            .or_default()
            .push(step);
    }
    groups.into_values().filter(|v| v.len() > 1).collect()
}

/// Serialize the registry to a JSON array.
///
/// Each entry records the step keyword, pattern, source location, and whether
/// the step has been executed. The JSON is intended for consumption by
/// diagnostic tooling such as `cargo bdd`.
///
/// # Errors
///
/// Returns an error if serialization fails.
///
/// # Examples
///
/// ```
/// use rstest_bdd::dump_registry;
///
/// let json = dump_registry().expect("serialize registry");
/// assert!(json.contains("\"steps\""));
/// ```
#[cfg(feature = "diagnostics")]
pub fn dump_registry() -> serde_json::Result<String> { super::diagnostics::dump_registry() }

#[cfg(test)]
mod tests {
    //! Unit tests for registry introspection queries.

    use super::{all_steps, duplicate_steps, unused_steps};
    use crate::{
        StepContext,
        StepError,
        StepExecution,
        StepFuture,
        StepKeyword,
        registry::{Step, StepKey, library_for_step},
        step,
    };

    const USED_PATTERN: &str = "introspection used step";
    const UNUSED_PATTERN: &str = "introspection unused step";
    const DUPLICATE_PATTERN: &str = "introspection duplicate step";

    #[expect(
        clippy::unnecessary_wraps,
        reason = "test handler must match the StepFn signature"
    )]
    fn noop_step(
        _context: &mut StepContext<'_>,
        _text: &str,
        _docstring: Option<crate::DocStringRef<'_>>,
        _table: Option<&[&[&str]]>,
    ) -> Result<StepExecution, StepError> {
        Ok(StepExecution::from_value(None))
    }

    fn noop_step_async<'ctx>(
        context: &'ctx mut StepContext<'_>,
        text: &'ctx str,
        docstring: Option<crate::DocStringRef<'ctx>>,
        table: Option<&'ctx [&'ctx [&'ctx str]]>,
    ) -> StepFuture<'ctx> {
        Box::pin(std::future::ready(noop_step(
            context, text, docstring, table,
        )))
    }

    fn step_key(step: &'static Step) -> StepKey {
        (library_for_step(step), step.keyword, step.pattern.as_str())
    }

    step!(
        StepKeyword::Given,
        USED_PATTERN,
        noop_step,
        noop_step_async,
        &[]
    );
    step!(
        StepKeyword::Given,
        UNUSED_PATTERN,
        noop_step,
        noop_step_async,
        &[]
    );
    step!(
        StepKeyword::When,
        DUPLICATE_PATTERN,
        noop_step,
        noop_step_async,
        &[]
    );
    step!(
        StepKeyword::When,
        DUPLICATE_PATTERN,
        noop_step,
        noop_step_async,
        &[]
    );

    #[test]
    fn unused_steps_exclude_a_known_used_step() {
        let used_step = all_steps()
            .into_iter()
            .find(|step| step.pattern.as_str() == USED_PATTERN)
            .expect("registered introspection used step should be present");
        super::super::mark_used(step_key(used_step));

        let unused_patterns: Vec<_> = unused_steps()
            .into_iter()
            .map(|step| step.pattern.as_str())
            .collect();
        assert!(unused_patterns.contains(&UNUSED_PATTERN));
        assert!(!unused_patterns.contains(&USED_PATTERN));
    }

    #[test]
    fn duplicate_steps_report_the_registered_pattern() {
        let duplicate_patterns: Vec<Vec<_>> = duplicate_steps()
            .into_iter()
            .map(|group| {
                group
                    .into_iter()
                    .map(|step| step.pattern.as_str())
                    .collect()
            })
            .collect();
        assert!(
            duplicate_patterns
                .iter()
                .any(|patterns| { patterns.as_slice() == [DUPLICATE_PATTERN, DUPLICATE_PATTERN] })
        );
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn dump_registry_serializes_step_state() {
        let used_step = all_steps()
            .into_iter()
            .find(|step| step.pattern.as_str() == USED_PATTERN)
            .expect("registered introspection used step should be present");
        super::super::mark_used(step_key(used_step));

        let json = super::dump_registry().expect("test setup should succeed");
        let dump: serde_json::Value =
            serde_json::from_str(&json).expect("test setup should succeed");
        let steps = dump
            .get("steps")
            .expect("registry dump should contain a steps field")
            .as_array()
            .expect("registry dump steps field should be an array");
        let dumped_used_step = steps
            .iter()
            .find(|step| step["pattern"] == USED_PATTERN)
            .expect("registry dump should contain the registered used step");
        assert_eq!(dumped_used_step["used"].as_bool(), Some(true));
        assert_eq!(dumped_used_step["bypassed"].as_bool(), Some(false));
    }
}
