//! A callable scenario in a consumer that does not depend on `rstest`.
//!
//! `tests/scenario.rs` in this package is the compile-fail half: an ordinary
//! `#[scenario]` emits a `#[rstest::rstest]` attribute and must fail with the
//! actionable `rstest-bdd[E003]` diagnostic. Callable emission generates no
//! test attribute and suppresses that diagnostic, so this target must compile
//! and run in the same manifest, where no `rstest` dependency exists at all.

use rstest_bdd::prelude::*;

#[given("a callable precondition")]
fn callable_precondition() {}

#[when("a callable action occurs")]
fn callable_action() {}

#[then("the callable outcome is observed")]
fn callable_outcome() {}

#[scenario(path = "tests/features/callable.feature", attributes = [])]
fn callable_scenario() {}

#[test]
fn callable_scenario_runs_without_rstest() { callable_scenario(); }
