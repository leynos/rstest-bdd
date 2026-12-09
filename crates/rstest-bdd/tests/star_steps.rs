//! Behavioural regression tests for Gherkin `*` step lookup.
//!
//! `gherkin` types every `*` step as `Given`, so before this fix each bullet
//! looked up a `#[given]` definition regardless of context. These scenarios
//! use distinct step texts under each primary keyword, so a lookup that falls
//! back to `Given` panics with `Step not found` instead of accidentally
//! matching another definition. Each step records a marker and the scenario
//! body asserts the complete sequence, so an omitted `*` step also fails.
//!
//! The background-backed feature also pins inheritance from a background, a
//! chain of consecutive bullets, an English conjunction after a bullet, and a
//! substituted bullet in an outline row. The standalone feature pins the
//! default before any primary keyword and the context reset between cases.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

/// Ordered markers proving which step definitions executed.
#[derive(Default)]
struct StarLog(RefCell<Vec<&'static str>>);

impl StarLog {
    /// Append one executed-step marker.
    fn push(&self, marker: &'static str) { self.0.borrow_mut().push(marker); }

    /// Snapshot the markers recorded so far.
    fn snapshot(&self) -> Vec<&'static str> { self.0.borrow().clone() }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn star_log() -> StarLog { StarLog::default() }

#[given("an open ledger")]
fn open_ledger(star_log: &StarLog) { star_log.push("given"); }

#[when("the invoice is paid")]
fn invoice_paid(star_log: &StarLog) { star_log.push("when"); }

#[then("a late fee is charged")]
fn late_fee_charged(star_log: &StarLog) { star_log.push("then"); }

#[when("the ledger balances after the action")]
fn ledger_balances_after_when(star_log: &StarLog) { star_log.push("wildcard-when"); }

#[then("a fee note is posted")]
fn fee_note_posted(star_log: &StarLog) { star_log.push("wildcard-then"); }

#[when("a second balance check is posted")]
fn second_balance_check_posted(star_log: &StarLog) { star_log.push("wildcard-when-2"); }

#[when("a conjunction note is posted")]
fn conjunction_note_posted(star_log: &StarLog) { star_log.push("conjunction-when"); }

#[when("a row note is posted for {value}")]
fn row_note_posted(star_log: &StarLog, value: String) {
    // The row value only selects the case; the log records the outline's own
    // marker.
    let _ = value;
    star_log.push("wildcard-row");
}

fn assert_markers(star_log: &StarLog, expected: &[&'static str], context: &str) {
    assert_eq!(
        star_log.snapshot(),
        expected,
        "{context} should execute the expected step definitions",
    );
}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Bullet inherits the background keyword"
)]
fn bullet_inherits_the_background_keyword(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given", "when", "wildcard-when"],
        "a bullet after the background's When",
    );
}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Consecutive bullets"
)]
fn consecutive_bullets_continue_the_same_keyword(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given", "when", "wildcard-when", "wildcard-when-2"],
        "consecutive bullets",
    );
}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Conjunction after a bullet"
)]
fn conjunction_after_a_bullet_continues_the_same_keyword(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given", "when", "wildcard-when", "conjunction-when"],
        "an English conjunction after a bullet",
    );
}

#[scenario(path = "tests/features/star_steps.feature", name = "Bullet after Then")]
fn bullet_after_then(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given", "when", "then", "wildcard-then"],
        "a bullet after Then",
    );
}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Bullet in an outline row"
)]
fn bullet_in_an_outline_row(star_log: StarLog, value: String) {
    // The Examples row value selects the case; the step definition records the
    // executed marker.
    let _ = value;
    assert_markers(
        &star_log,
        &["given", "when", "wildcard-row", "then"],
        "a substituted bullet in an outline row",
    );
}

#[scenario(
    path = "tests/features/star_steps_standalone.feature",
    name = "Bullet before any primary keyword"
)]
fn bullet_before_any_primary_keyword(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given"],
        "a leading bullet without a background",
    );
}

#[scenario(
    path = "tests/features/star_steps_standalone.feature",
    name = "Scenario ending with Then"
)]
fn scenario_ending_with_then(star_log: StarLog) {
    assert_markers(&star_log, &["then"], "a scenario ending with Then");
}

#[scenario(
    path = "tests/features/star_steps_standalone.feature",
    name = "Leading bullet after a previous Then"
)]
fn leading_bullet_after_a_previous_then(star_log: StarLog) {
    assert_markers(
        &star_log,
        &["given"],
        "a leading bullet must reset between cases",
    );
}
