//! Behavioural coverage for scoped Rule `Background:` execution.
//!
//! The journal fixture records every step that actually runs, in execution
//! order. An exact journal assertion therefore rejects a missing, duplicated,
//! reordered, or leaked background in one observation. The feature-level
//! control and the sibling rule make leakage observable, and the outline rows
//! prove that each row starts with a fresh fixture.

use std::{cell::RefCell, rc::Rc};

use rstest::fixture;
use rstest_bdd::reporting::{ScenarioStatus, drain as drain_reports};
use rstest_bdd_macros::{given, scenario, scenarios, then, when};
use serial_test::serial;

/// Ordered record of the steps that actually ran.
#[derive(Clone, Default)]
struct Journal(Rc<RefCell<Vec<String>>>);

impl Journal {
    /// Append one observable step marker.
    fn append(&self, entry: &str) { self.0.borrow_mut().push(entry.to_owned()); }

    /// Render the recorded markers as a comma-separated sequence.
    fn joined(&self) -> String { self.0.borrow().join(",") }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> Journal { Journal::default() }

#[given("the journal contains {entry:string}")]
fn seed_journal(journal: &Journal, entry: String) { journal.append(&entry); }

#[given("I append {entry:string} to the journal")]
fn rule_background_appends(journal: &Journal, entry: String) { journal.append(&entry); }

#[when("I append {entry:string} to the journal")]
fn outline_row_appends(journal: &Journal, entry: String) { journal.append(&entry); }

#[then("the journal contains exactly {expected:string}")]
fn journal_contains_exactly(journal: &Journal, expected: String) {
    assert_eq!(
        journal.joined(),
        expected,
        "executed steps must be the feature background, the owning rule \
         background, then the case's own steps",
    );
}

#[then("the journal is empty")]
fn journal_is_empty(journal: &Journal) {
    let joined = journal.joined();
    assert!(
        joined.is_empty(),
        "an empty background must not contribute a step; got `{joined}`",
    );
}

#[given("the untagged feature case runs")]
fn untagged_feature_case_runs() {
    panic!("the untagged feature case must be excluded by the rule-tag filter");
}

#[given("the excluded case must not run")]
fn excluded_case_must_not_run() {
    panic!("a case outside the tag filter must not be generated or executed");
}

#[given("the feature background ran")]
fn feature_background_ran() {}

#[given("the feature background fails")]
fn feature_background_fails() -> Result<(), &'static str> { Err("feature background failed") }

#[given("the feature background skips")]
fn feature_background_skips() {
    rstest_bdd::skip!("feature background skip");
}

#[given("the rule background fails")]
fn rule_background_fails() -> Result<(), &'static str> { Err("rule background failed") }

#[given("the rule background skips")]
fn rule_background_skips() {
    rstest_bdd::skip!("rule background skip");
}

#[given("the late rule background must not run")]
fn late_rule_background_must_not_run() {
    panic!("the late rule background ran after termination");
}

#[then("a trailing background step must not run")]
fn trailing_background_step_must_not_run() {
    panic!("a trailing background step ran after termination");
}

#[then("a trailing scenario step must not run")]
fn trailing_scenario_step_must_not_run() {
    panic!("a trailing scenario step ran after termination");
}

/// Forces skipped scenarios to fail unless `@allow_skipped` is in effect.
struct FailOnSkippedGuard;

impl FailOnSkippedGuard {
    /// Enable the fail-on-skipped policy for the current thread's test.
    fn enable() -> Self {
        rstest_bdd::config::set_fail_on_skipped(true);
        Self
    }

    /// Disable the fail-on-skipped policy for the current thread's test.
    fn disable() -> Self {
        rstest_bdd::config::set_fail_on_skipped(false);
        Self
    }
}

impl Drop for FailOnSkippedGuard {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_enabled() -> FailOnSkippedGuard { FailOnSkippedGuard::enable() }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn fail_on_disabled() -> FailOnSkippedGuard { FailOnSkippedGuard::disable() }

scenarios!(
    "tests/features/rule_background/journal",
    fixtures = [journal: Journal]
);

scenarios!(
    "tests/features/rule_background/edge",
    fixtures = [journal: Journal]
);

scenarios!(
    "tests/features/rule_background/tagged",
    tags = "@late",
    fixtures = [journal: Journal]
);

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    index = 0
)]
fn selects_feature_control_by_index(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature",
        "index 0 must keep selecting the feature-level control",
    );
}

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    index = 1
)]
fn selects_late_rule_case_by_index(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature,late-rule",
        "index 1 must select the late rule's case and run both backgrounds",
    );
}

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    index = 2
)]
fn selects_rule_outline_by_index(journal: Journal, row: String) {
    let joined = journal.joined();
    assert_eq!(
        joined,
        format!("feature,late-rule,{row}"),
        "each outline row must start from both backgrounds and add its own row",
    );
}

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    index = 3
)]
fn selects_sibling_rule_case_by_index(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature,early-rule",
        "index 3 must select the sibling rule's case without leaking the \
         late rule background",
    );
}

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    name = "Rule-owned case"
)]
fn selects_rule_case_by_name(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature,late-rule",
        "a rule-owned case must be selectable by its own title",
    );
}

#[scenario(
    path = "tests/features/rule_background/journal/journal.feature",
    name = "Feature-level control"
)]
fn selects_feature_case_by_name(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature",
        "a feature-level case must not inherit any rule background",
    );
}

#[scenario(
    path = "tests/features/rule_background/edge/duplicate_names.feature",
    index = 0
)]
fn selects_first_duplicate_name_by_index(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature,late-rule",
        "index 0 must select the late rule's shared-name case",
    );
}

#[scenario(
    path = "tests/features/rule_background/edge/duplicate_names.feature",
    index = 1
)]
fn selects_second_duplicate_name_by_index(journal: Journal) {
    assert_eq!(
        journal.joined(),
        "feature,early-rule",
        "index 1 must select the early rule's shared-name case",
    );
}

#[scenario(
    path = "tests/features/rule_background/failure/feature_failure.feature",
    name = "feature background failure"
)]
#[should_panic(expected = "feature_failure.feature:4")]
fn feature_background_failure_stops_remaining_steps() {}

#[scenario(
    path = "tests/features/rule_background/failure/failure.feature",
    name = "rule background failure"
)]
#[should_panic(expected = "failure.feature:8")]
fn rule_background_failure_stops_remaining_steps() {}

#[scenario(
    path = "tests/features/rule_background/skip/feature_skip.feature",
    name = "feature background skip"
)]
#[serial(skip_reporting)]
fn feature_background_skip_stops_remaining_steps(fail_on_disabled: FailOnSkippedGuard) {
    let _ = &fail_on_disabled;
    panic!("the scenario body must not run after a feature background skip");
}

#[scenario(
    path = "tests/features/rule_background/skip/rule_skip.feature",
    name = "rule background skip"
)]
#[serial(skip_reporting)]
fn rule_background_skip_stops_remaining_steps(fail_on_disabled: FailOnSkippedGuard) {
    let _ = &fail_on_disabled;
    panic!("the scenario body must not run after a rule background skip");
}

#[scenario(
    path = "tests/features/rule_background/skip/feature_skip.feature",
    name = "feature background skip"
)]
#[serial(skip_reporting)]
#[should_panic(expected = "feature_skip.feature:4")]
fn feature_background_skip_reports_its_line(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
}

#[scenario(
    path = "tests/features/rule_background/skip/rule_skip.feature",
    name = "rule background skip"
)]
#[serial(skip_reporting)]
#[should_panic(expected = "rule_skip.feature:5")]
fn rule_background_skip_reports_its_line(fail_on_enabled: FailOnSkippedGuard) {
    let _ = &fail_on_enabled;
}

#[test]
#[serial(skip_reporting)]
fn rule_background_skip_records_its_line() {
    let _ = drain_reports();
    let guard = FailOnSkippedGuard::disable();
    rule_background_skip_stops_remaining_steps();
    drop(guard);
    let records = drain_reports();
    // The report store is process-wide, and unrelated scenarios can finish
    // between the two drains. Count only the case this test invoked.
    let matching: Vec<_> = records
        .iter()
        .filter(|record| record.scenario_name() == "rule background skip")
        .collect();
    assert_eq!(
        matching.len(),
        1,
        "the rule background skip must record exactly one scenario; got {} matching records",
        matching.len(),
    );
    let Some(record) = matching.first().copied() else {
        panic!("the recorded skip scenario should be present");
    };
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!("the rule background case must be recorded as skipped");
    };
    assert_eq!(
        details.terminal_line(),
        Some(5),
        "a permitted skip must report the rule background step's own line",
    );
}
