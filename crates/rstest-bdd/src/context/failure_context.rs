//! Localized failure-context rendering for the runner bridge.
//!
//! When a step fails, the panic carries the localized `ExecutionError`
//! rendering followed by a source block naming the failing step's line, the
//! owning `Rule:`, the scenario, the selected outline example values, and the
//! authored keyword and executed text. Each block line is resolved through the
//! shared Fluent catalogue at the panic boundary, so the block is built only
//! on failure and cannot affect normal execution.
//!
//! The generated test supplies the compile-time data: the rule name, the
//! per-case example pairs and the authored `(keyword, text)` pairs. The plan
//! supplies the coordinates: the scenario path and each invocation's source
//! line. Keeping the rendering here rather than in generated code means one
//! renderer serves every scenario shape and the localized catalogues have one
//! consumer.

use crate::{
    localization::{message_with_loader, render_or_fallback},
    runner::{FailureSite, ScenarioFailure, ScenarioPlan, ScenarioSkip, SourceLocation},
};

/// Reporting used where no failure context exists, such as a pass record.
pub(super) const NO_REPORTING: FailureReporting<'static> = FailureReporting {
    rule_name: None,
    example_pairs: None,
    step_sources: &[],
};

/// Compile-time labels and author data a scenario's failure context needs.
#[derive(Debug, Clone, Copy)]
pub struct FailureReporting<'a> {
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    pub rule_name: Option<&'a str>,
    /// Rendered `header = "value"` pairs for the selected outline case.
    pub example_pairs: Option<&'a str>,
    /// Authored `(keyword, text)` pair for every planned step.
    pub step_sources: &'a [(&'a str, &'a str)],
}

impl FailureReporting<'_> {
    /// Failure-context input for a regular scenario with no rule or example
    /// values.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::__macro_support::FailureReporting;
    ///
    /// static SOURCES: &[(&str, &str)] = &[("Given", "a step")];
    /// let reporting = FailureReporting::new(None, None, SOURCES);
    /// assert!(reporting.rule_name.is_none());
    /// assert_eq!(reporting.step_sources.len(), 1);
    /// ```
    #[must_use]
    pub const fn new(
        rule_name: Option<&'static str>,
        example_pairs: Option<&'static str>,
        step_sources: &'static [(&'static str, &'static str)],
    ) -> FailureReporting<'static> {
        FailureReporting {
            rule_name,
            example_pairs,
            step_sources,
        }
    }

    /// Build the localized failure-context block for a step failure at `index`.
    ///
    /// Lines are appended only on the failure path, so a passing run never
    /// renders the catalogue block.
    fn context(&self, plan: &ScenarioPlan, index: usize) -> String {
        let mut context = String::new();
        let line = plan
            .steps()
            .get(index)
            .and_then(|invocation| invocation.source().map(SourceLocation::line));
        if let Some(line) = line {
            let location = format!("{}:{line}", plan.source());
            push_line(
                &mut context,
                "failure-context-at",
                &[("location", location)],
            );
        }
        if let Some(rule) = self.rule_name {
            push_line(
                &mut context,
                "failure-context-rule",
                &[("rule", rule.to_owned())],
            );
        }
        push_line(
            &mut context,
            "failure-context-scenario",
            &[("scenario", plan.name().to_owned())],
        );
        if let Some(pairs) = self.example_pairs {
            push_line(
                &mut context,
                "failure-context-example",
                &[("example", pairs.to_owned())],
            );
        }
        let (keyword, step) = self.step_sources.get(index).copied().unwrap_or(("", ""));
        push_line(
            &mut context,
            "failure-context-step",
            &[("keyword", keyword.to_owned()), ("step", step.to_owned())],
        );
        context
    }
}

/// Render a step failure as its localized error plus the context block.
///
/// The generated test's panic never carried the runner's
/// `scenario failed at step {index}: ` prefix, so the rendered error is
/// re-formatted through the shared Fluent catalogue without it. The failure
/// context block names the failing step's own line, the owning rule, the
/// scenario, the outline example, and the authored keyword and executed text.
pub(super) fn failure_message(
    plan: &ScenarioPlan,
    failure: &ScenarioFailure,
    index: usize,
    reporting: &FailureReporting<'_>,
) -> String {
    let rendered = render_or_fallback(|loader| {
        failure.error().map_or_else(String::new, |error| {
            let path = failure.step_source().map_or_else(
                || plan.source().to_owned(),
                |source| source.path().to_owned(),
            );
            error.format_with_loader_at(loader, Some(&path))
        })
    });
    let context = reporting.context(plan, index);
    format!("{rendered}{context}")
}

/// Panic with the pre-migration failure text or the runner's fold message.
pub(super) fn panic_with_failure(
    plan: &ScenarioPlan,
    failure: &ScenarioFailure,
    reporting: &FailureReporting<'_>,
) -> ! {
    match failure.site() {
        FailureSite::Step(index) => {
            let message = failure_message(plan, failure, index, reporting);
            panic!("{message}");
        }
        FailureSite::ForcedSkip(_) | FailureSite::ForcedPreconditionSkip => {
            let detail = failure
                .skip()
                .and_then(ScenarioSkip::message)
                .unwrap_or("scenario skipped")
                .to_owned();
            let suffix = failure.step_source().map_or_else(String::new, |source| {
                format!("\n  at {}:{}", source.path(), source.line())
            });
            panic!(
                "Scenario skipped with fail_on_skipped enabled: {detail}\n(feature: {}, scenario: {}){suffix}",
                plan.source(),
                plan.name(),
            );
        }
        FailureSite::EmptyPlan => {
            panic!("{failure}");
        }
    }
}

/// Append one localized line, prefixed by the two-space continuation indent.
fn push_line(context: &mut String, id: &str, args: &[(&str, String)]) {
    let line = render_or_fallback(|loader| {
        message_with_loader(loader, id, |fluent| {
            for (key, value) in args {
                fluent.set((*key).to_owned(), value.clone());
            }
        })
    });
    context.push_str("\n  ");
    context.push_str(&line);
}
