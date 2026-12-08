//! A scenario in a consumer that does not depend on `rstest`.
//!
//! Nothing in this source names `rstest`. The generated `#[scenario]` test
//! would carry a bare `#[rstest::rstest]` if the macro could not resolve the
//! dependency, and the consumer would see `unresolved import rstest` in code
//! it never wrote. The expected failure is the actionable
//! `rstest-bdd[E003]` diagnostic instead.

use rstest_bdd::prelude::*;

#[given("a precondition")]
fn a_precondition() {}

#[when("an action occurs")]
fn an_action_occurs() {}

#[then("the outcome is observed")]
fn the_outcome_is_observed() {}

#[scenario(path = "tests/features/counter.feature")]
fn counter_scenario() {}
