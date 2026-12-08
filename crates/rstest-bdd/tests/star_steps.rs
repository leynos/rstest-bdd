//! Behavioural regression tests for Gherkin `*` step lookup.
//!
//! `gherkin` types every `*` step as `Given`, so before this fix each bullet
//! looked up a `#[given]` definition regardless of context. These scenarios
//! use distinct step texts after `When` and after `Then`, so a lookup that
//! falls back to `Given` panics with `Step not found` instead of accidentally
//! matching another definition. Each step records a marker and the scenario
//! body asserts the complete sequence, so an omitted `*` step also fails.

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

#[scenario(path = "tests/features/star_steps.feature", name = "Bullet after When")]
fn bullet_after_when(star_log: StarLog) {
    assert_eq!(
        star_log.snapshot(),
        vec!["given", "when", "wildcard-when"],
        "the bullet after When must execute the When definition",
    );
}

#[scenario(path = "tests/features/star_steps.feature", name = "Bullet after Then")]
fn bullet_after_then(star_log: StarLog) {
    assert_eq!(
        star_log.snapshot(),
        vec!["given", "when", "then", "wildcard-then"],
        "the bullet after Then must execute the Then definition",
    );
}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Bullet before any primary keyword"
)]
fn bullet_before_any_primary_keyword(star_log: StarLog) {
    assert_eq!(
        star_log.snapshot(),
        vec!["given", "then"],
        "a leading bullet must execute the Given definition",
    );
}
