//! Compile-fail fixture for conflicting harness-context borrows (D7).
//!
//! One fixture proves the check spans the marker and extractor spellings and
//! that ordinary parameters between the requests do not hide the conflict.

use rstest_bdd::{Harness, HarnessMut};
use rstest_bdd_macros::when;

/// The harness context type.
#[expect(
    dead_code,
    reason = "compile-fail fixture names the context type in step signatures"
)]
struct Ctx;

/// An ordinary fixture between two harness requests.
#[expect(
    dead_code,
    reason = "compile-fail fixture names the fixture type in step signatures"
)]
struct World;

#[when("two exclusive extractors conflict")]
fn two_exclusive(first: HarnessMut<Ctx>, second: HarnessMut<Ctx>) { let _ = (first, second); }

#[when("an exclusive extractor conflicts with the marker")]
fn exclusive_and_marker(first: HarnessMut<Ctx>, #[harness_context] second: &Ctx) {
    let _ = (first, second);
}

// @codescene(disable:"Excess Number of Function Arguments") The fixture must
// separate the conflicting harness borrows with three ordinary fixtures to
// prove ordinary parameters do not hide the conflict (ExecPlan 12.2.1); the
// five-parameter signature is the subject under test (2026-12-18).
#[when("a conflict is separated by ordinary parameters")]
fn separated(first: Harness<Ctx>, one: &World, two: &World, three: &World, last: HarnessMut<Ctx>) {
    let _ = (first, one, two, three, last);
}

fn main() {}
