//! Behavioural regression tests for Gherkin `*` step lookup.
//!
//! `gherkin` types every `*` step as `Given`, so before this fix each bullet
//! looked up a `#[given]` definition regardless of context. These scenarios
//! use distinct step texts after `When` and after `Then`, so a lookup that
//! falls back to `Given` panics with `Step not found` instead of accidentally
//! matching another definition.

use rstest_bdd_macros::{given, scenario, then, when};

#[given("an open ledger")]
fn open_ledger() {}

#[when("the invoice is paid")]
fn invoice_paid() {}

#[then("a late fee is charged")]
fn late_fee_charged() {}

#[when("the ledger balances after the action")]
fn ledger_balances_after_when() {}

#[then("a fee note is posted")]
fn fee_note_posted() {}

#[scenario(path = "tests/features/star_steps.feature", name = "Bullet after When")]
fn bullet_after_when() {}

#[scenario(path = "tests/features/star_steps.feature", name = "Bullet after Then")]
fn bullet_after_then() {}

#[scenario(
    path = "tests/features/star_steps.feature",
    name = "Bullet before any primary keyword"
)]
fn bullet_before_any_primary_keyword() {}
