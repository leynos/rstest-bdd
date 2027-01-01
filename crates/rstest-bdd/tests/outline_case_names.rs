//! Behavioural tests for readable Scenario Outline case names.
//!
//! The generated tests are the system under test. This module binds both
//! macros to outlines whose labels exercise block prefixes, empty rows, tag
//! filtering, keyword and digit sanitization, and collisions. Its `#[test]`
//! helpers re-run the test binary with `--list` and `--exact`, so the names and
//! the name-to-row association are observed at the libtest boundary rather than
//! inferred from token strings.
//!
//! `#![deny(warnings)]` makes this binary a real lint oracle for the generated
//! `case::<label>` identifiers: this target compiles the `#[cfg(test)]` case
//! modules rstest emits, so a `non_snake_case` case name fails the build here
//! (the `outline_case_names_lint_clean` trybuild fixture builds a `--bin` and
//! so does not see cfg(test) code).

#![deny(warnings)]

use std::{cell::RefCell, ffi::OsStr, io::Write as _};

use rstest_bdd_macros::{given, scenario, scenarios};

#[path = "outline_case_names/support.rs"]
mod support;

use support::{
    ChildRun,
    TestName,
    assert_child_run,
    assert_failure_and_sibling,
    is_listed,
    listed_tests,
};

/// Marks only the child process that must observe a row failure.
const FAILURE_MARKER: &str = "RSTEST_BDD_OUTLINE_FAILURE_LABEL";
/// Marks a child process that must observe a specific generated scenario tag.
const SCENARIO_TAG_MARKER: &str = "RSTEST_BDD_SCENARIO_TAG";

thread_local! {
    /// Label substituted into the step that ran on this test thread.
    static RECORDED_LABEL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Records the substituted label so the scenario body can compare it with the
/// case parameters rstest supplied for the same row.
#[given("the label {label} is recorded")]
fn record_label(label: String) { RECORDED_LABEL.with(|slot| *slot.borrow_mut() = Some(label)); }

/// Fails only when the parent deliberately injects this row's label into the
/// child process, keeping the normal suite green.
#[given("the label {label} is checked")]
fn check_label(label: String) {
    assert!(
        std::env::var_os(FAILURE_MARKER).as_deref() != Some(OsStr::new(label.as_str())),
        "intentional failure for row `{label}`",
    );
}

/// Shared step used by the Examples-backed scenario without placeholders.
#[given("a precondition")]
fn precondition() {}

/// Asserts the selected generated test runs the scenario tagged `tag`.
///
/// The colliding feature scenarios carry distinct tags equal to their expected
/// generated names, so a name assigned to the wrong scenario fails here and a
/// marker line proves the step actually ran.
#[given("the scenario tag {tag} runs")]
fn scenario_tag(tag: String) {
    let Some(expected) = std::env::var_os(SCENARIO_TAG_MARKER) else {
        return;
    };
    let expected = expected.to_string_lossy();
    assert!(
        expected == tag,
        "selected scenario must run tag `{expected}`, but ran `{tag}`",
    );
    let _ = writeln!(std::io::stderr(), "RSTEST_BDD_SCENARIO_TAG_RAN: {tag}");
}

/// Unfiltered placeholder outline: covers the empty row and the two colliding
/// `Repeated` labels.
#[scenario(path = "tests/features/outline_case_names/placeholder.feature")]
fn placeholder_all(label: &'static str) { assert_recorded_label(label); }

/// Filtered placeholder outline: the first `Repeated` row is pruned, so the
/// survivor must keep its `_2` suffix while rstest renumbers the prefix.
#[scenario(
    path = "tests/features/outline_case_names/placeholder.feature",
    tags = "@fast"
)]
fn placeholder_fast(label: &'static str) { assert_recorded_label(label); }

/// Examples-backed scenario whose steps contain no placeholders.
#[scenario(path = "tests/features/outline_case_names/regular.feature")]
fn regular_rows(label: &'static str) { let _ = label; }

/// Failure fixture for the `#[scenario]` macro; the normal suite passes because
/// the failure marker is absent.
#[scenario(path = "tests/features/outline_case_names_failure/failure.feature")]
fn failure_rows(label: &'static str) { let _ = label; }

/// Compare the label recorded by the executed step with the case parameter.
fn assert_recorded_label(expected: &str) {
    let recorded = RECORDED_LABEL.with(|slot| slot.borrow_mut().take());
    assert_eq!(
        recorded.as_deref(),
        Some(expected),
        "the substituted step must run with the same row as its case parameters",
    );
}

scenarios!("tests/features/outline_case_names");
scenarios!("tests/features/outline_case_names_failure");

#[test]
fn libtest_lists_readable_names_for_both_macros() {
    let names = listed_tests();

    for case in [
        TestName("placeholder_all::case_1_alpha_basic"),
        TestName("placeholder_all::case_2_alpha_pro"),
        TestName("placeholder_all::case_3_repeated_same"),
        TestName("placeholder_all::case_4_repeated_same_2"),
        TestName("placeholder_fast::case_1_repeated_same_2"),
        TestName("regular_rows::case_1_type_"),
        TestName("regular_rows::case_2_v_5"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_1_alpha_basic"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_3_repeated_same"),
        TestName("outline_case_names_scenarios::placeholder_running_rows::case_4_repeated_same_2"),
        TestName("outline_case_names_scenarios::regular_rows_without_placeholders::case_1_type_"),
        TestName("outline_case_names_scenarios::regular_rows_without_placeholders::case_2_v_5"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_1"),
        TestName("outline_case_names_scenarios::occupied_scenario_pay_2"),
        TestName("outline_case_names_scenarios::billing_late_pay"),
        TestName("outline_case_names_scenarios::billing_late_pay_1"),
        TestName("outline_case_names_scenarios::occupied_rows::case_1_same_2"),
        TestName("outline_case_names_scenarios::occupied_rows::case_2_same"),
        TestName("outline_case_names_scenarios::occupied_rows::case_3_same_3"),
    ] {
        assert!(
            is_listed(&names, case),
            "libtest should list `{case}`; listed names: {names:?}",
        );
    }

    for absent in [
        TestName("placeholder_fast::case_1_repeated_same"),
        TestName("placeholder_all::case_2"),
    ] {
        assert!(
            !is_listed(&names, absent),
            "libtest should not list `{absent}`; listed names: {names:?}",
        );
    }
}

#[test]
fn the_case_after_an_empty_row_runs_its_own_substituted_steps() {
    assert_child_run(ChildRun::passing(TestName(
        "placeholder_all::case_2_alpha_pro",
    )));
}

#[test]
fn a_filtered_row_keeps_its_collision_suffix() {
    assert_child_run(ChildRun::passing(TestName(
        "placeholder_fast::case_1_repeated_same_2",
    )));
}

#[test]
fn the_regular_path_names_keywords_and_digits() {
    assert_child_run(ChildRun::passing(TestName("regular_rows::case_1_type_")));
    assert_child_run(ChildRun::passing(TestName("regular_rows::case_2_v_5")));
}

#[test]
fn cross_file_rule_feature_collision_keeps_feature_level_names() {
    for (case, tag) in [
        (
            TestName("outline_case_names_scenarios::occupied_scenario_pay"),
            "occupied_scenario_pay",
        ),
        (
            TestName("outline_case_names_scenarios::occupied_scenario_pay_1"),
            "occupied_scenario_pay_1",
        ),
        (
            TestName("outline_case_names_scenarios::occupied_scenario_pay_2"),
            "occupied_scenario_pay_2",
        ),
        (
            TestName("outline_case_names_scenarios::billing_late_pay"),
            "billing_late_pay",
        ),
        (
            TestName("outline_case_names_scenarios::billing_late_pay_1"),
            "billing_late_pay_1",
        ),
    ] {
        assert_child_run(ChildRun::tagged(case, tag));
    }
}

#[test]
fn occupied_literal_suffix_outline_keeps_first_free_names() {
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::occupied_rows::case_2_same",
    )));
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::occupied_rows::case_3_same_3",
    )));
}

#[test]
fn scenarios_macro_runs_the_case_after_an_empty_row() {
    assert_child_run(ChildRun::passing(TestName(
        "outline_case_names_scenarios::placeholder_running_rows::case_2_alpha_pro",
    )));
}

#[test]
fn a_failing_scenario_case_reports_its_row_name() {
    assert_failure_and_sibling(
        TestName("failure_rows::case_2_broken"),
        TestName("failure_rows::case_1_fine"),
    );
}

#[test]
fn a_failing_scenarios_case_reports_its_row_name() {
    assert_failure_and_sibling(
        TestName("outline_case_names_failure_scenarios::failure_a_row_checks::case_2_broken"),
        TestName("outline_case_names_failure_scenarios::failure_a_row_checks::case_1_fine"),
    );
}
