//! Behavioural coverage for scenarios declared under Gherkin `Rule:` blocks.
//!
//! The mixed fixture gives a feature-level case and a rule-owned case the same
//! display title. That makes generated identifiers, tag inheritance,
//! background ordering, and selection observable independently, so a dropped
//! or conflated rule case cannot pass.

use std::{cell::RefCell, rc::Rc};

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, scenarios, then, when};
use serial_test::serial;

/// Ordered record of the steps that actually ran.
#[derive(Clone, Default)]
struct ExecutionLog(Rc<RefCell<Vec<String>>>);

impl ExecutionLog {
    /// Append one observable step marker.
    fn record(&self, entry: &str) { self.0.borrow_mut().push(entry.to_owned()); }

    /// Render the recorded markers as a comma-separated sequence.
    fn joined(&self) -> String { self.0.borrow().join(",") }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn execution_log() -> ExecutionLog { ExecutionLog::default() }

#[given("the feature background ran")]
fn feature_background_ran(execution_log: &ExecutionLog) { execution_log.record("feature"); }

#[given("the rule background ran")]
fn rule_background_ran(execution_log: &ExecutionLog) { execution_log.record("rule"); }

#[given("a skipped rule step")]
fn skipped_rule_step() {
    rstest_bdd::skip!("rule-owned scenario permits skipping");
}

#[given("a feature-level skipped step")]
fn feature_level_skipped_step() {
    // The child process selected by the control test forces the skip; an
    // ordinary suite run takes the no-op path.
    if std::env::var_os("RSTEST_BDD_SKIP_CONTROL_CHILD").is_some() {
        rstest_bdd::skip!("a feature-level skip must fail under fail-on-skipped");
    }
}

#[when("the scenario step ran")]
fn scenario_step_ran(execution_log: &ExecutionLog) { execution_log.record("scenario"); }

#[when("the scenario step ran with {value}")]
fn scenario_step_ran_with_value(execution_log: &ExecutionLog, value: String) {
    // The Examples row value only selects the case; the log records the
    // outline's own marker.
    let _ = value;
    execution_log.record("outline");
}

#[when("the feature selection case ran")]
fn feature_selection_case_ran(execution_log: &ExecutionLog) {
    execution_log.record("feature-selection");
}

#[when("the rule selection case ran")]
fn rule_selection_case_ran(execution_log: &ExecutionLog) { execution_log.record("rule-selection"); }

#[when("the rule-only selection case ran")]
fn rule_only_selection_case_ran(execution_log: &ExecutionLog) { execution_log.record("rule-only"); }

#[when("the rule outline case ran with {value}")]
fn rule_outline_case_ran_with_value(execution_log: &ExecutionLog, value: String) {
    // Only rows matching the combined rule and Examples filter may execute.
    assert!(
        matches!(value.as_str(), "one" | "two"),
        "a non-matching Examples row must be filtered out, got {value}",
    );
    execution_log.record("outline");
}

#[when("the rule-only scenario case ran")]
fn rule_only_scenario_case_ran(execution_log: &ExecutionLog) {
    execution_log.record("rule-only-scenario");
}

#[when("the untagged feature case runs")]
fn untagged_feature_case_runs() {
    panic!("the untagged feature case must be excluded by the rule-tag filter");
}

#[then("the execution log is {expected:string}")]
fn execution_log_is(execution_log: &ExecutionLog, expected: &str) {
    assert_eq!(
        execution_log.joined(),
        expected,
        "executed step order should match the scenario declaration",
    );
}

scenarios!(
    "tests/features/rule_support/mixed",
    fixtures = [execution_log: ExecutionLog]
);

/// Each tag filter selects exactly the case carrying that tag.
///
/// The direct and rule cases share their display title, and the rule outline
/// shares it too, so a filter that conflated ownership or tag composition
/// would fail to generate the expected case.
mod mixed_tag_filters {
    //! Tag-filtered expansions over the shared-title mixed fixture.

    use super::*;

    mod direct {
        //! The direct case carries `@direct-tag`.

        use super::*;

        scenarios!(
            "tests/features/rule_support/mixed",
            tags = "@direct-tag",
            fixtures = [execution_log: ExecutionLog]
        );
    }

    mod rule_case {
        //! The rule-owned scenario carries `@rule-case-tag`.

        use super::*;

        scenarios!(
            "tests/features/rule_support/mixed",
            tags = "@rule-case-tag",
            fixtures = [execution_log: ExecutionLog]
        );
    }

    mod outline {
        //! The rule-owned outline carries `@outline-tag`.

        use super::*;

        scenarios!(
            "tests/features/rule_support/mixed",
            tags = "@outline-tag",
            fixtures = [execution_log: ExecutionLog]
        );
    }
}

scenarios!(
    "tests/features/rule_support/tagged",
    tags = "@rule-tag",
    fixtures = [execution_log: ExecutionLog]
);

scenarios!(
    "tests/features/rule_support/tagged_outline",
    tags = "@rule-tag and @examples-tag",
    fixtures = [execution_log: ExecutionLog]
);

scenarios!(
    "tests/features/rule_support/scenarios_rule_only",
    fixtures = [execution_log: ExecutionLog]
);

#[scenario(
    path = "tests/features/rule_support/tagged/tagged.feature",
    name = "Tagged rule case",
    tags = "@rule-tag"
)]
fn selects_tagged_rule_case(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "scenario",
        "a rule tag must satisfy an attribute-level filter",
    );
}

#[scenario(
    path = "tests/features/rule_support/tagged_outline/tagged_outline.feature",
    name = "Tagged outline",
    tags = "@rule-tag and @examples-tag"
)]
fn selects_rule_outline_rows_by_tag(execution_log: ExecutionLog, value: String) {
    // The Examples row value selects the case; the log records the outline's
    // own marker.
    let _ = value;
    assert_eq!(
        execution_log.joined(),
        "outline",
        "rule and Examples tags must both participate in row filtering",
    );
}

#[scenario(
    path = "tests/features/rule_support/selection/selection.feature",
    index = 0
)]
fn selects_feature_case_by_index(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "feature-selection",
        "index 0 must keep selecting the feature-level case",
    );
}

#[scenario(
    path = "tests/features/rule_support/selection/selection.feature",
    index = 1
)]
fn selects_rule_case_by_index(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "rule-selection",
        "rule cases must be appended after feature-level cases",
    );
}

#[scenario(
    path = "tests/features/rule_support/selection/selection.feature",
    name = "Rule second"
)]
fn selects_rule_case_by_name(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "rule-selection",
        "a rule-owned case must be selectable by its title",
    );
}

#[scenario(
    path = "tests/features/rule_support/mixed/mixed.feature",
    index = 0,
    tags = "@direct-tag"
)]
fn selects_direct_case_by_its_own_tag(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "feature,scenario",
        "a feature-level case must match its own tag without inheriting the rule tag",
    );
}

#[scenario(
    path = "tests/features/rule_support/rule_only/rule_only.feature",
    name = "Rule-only case"
)]
fn selects_rule_only_case_by_name(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "rule-only",
        "a rule-only feature must expose its case by title",
    );
}

#[scenario(
    path = "tests/features/rule_support/rule_only/rule_only.feature",
    index = 0
)]
fn selects_rule_only_case_by_index(execution_log: ExecutionLog) {
    assert_eq!(
        execution_log.joined(),
        "rule-only",
        "a rule-only feature must expose its case at index 0",
    );
}

/// Forces skipped scenarios to fail unless `@allow_skipped` is in effect.
struct FailOnSkippedGuard;

impl FailOnSkippedGuard {
    /// Enable the fail-on-skipped policy for the current thread's test.
    fn enable() -> Self {
        rstest_bdd::config::set_fail_on_skipped(true);
        Self
    }
}

impl Drop for FailOnSkippedGuard {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_enabled() -> FailOnSkippedGuard { FailOnSkippedGuard::enable() }

#[scenario(
    path = "tests/features/rule_support/skip/skip.feature",
    name = "Rule allows skipping"
)]
#[serial(skip_reporting)]
fn rule_tag_allows_skip(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
    panic!("scenario body must not run after a rule-tagged permitted skip");
}

#[scenario(
    path = "tests/features/rule_support/skip/skip.feature",
    name = "Feature-level skip control"
)]
fn feature_level_skip_control() {}

/// The direct control must fail when fail-on-skipped is enabled, because the
/// rule's `@allow_skipped` tag is not inherited by the feature-level case.
#[test]
fn feature_level_skip_is_rejected_under_fail_on_skipped() -> Result<(), Box<dyn std::error::Error>>
{
    let exe = std::env::current_exe()?;
    let output = std::process::Command::new(exe)
        .args(["--exact", "feature_level_skip_control", "--nocapture"])
        .env("RSTEST_BDD_SKIP_CONTROL_CHILD", "1")
        .env("RSTEST_BDD_FAIL_ON_SKIPPED", "1")
        .output()?;
    assert!(
        !output.status.success(),
        "the feature-level scenario must fail when its skip is forced: status={:?}, stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
    );
    Ok(())
}
