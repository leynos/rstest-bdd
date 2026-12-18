//! Compile-pass fixture: callable emission expands to a plain callable.
//!
//! With `attributes = []`, `#[scenario]` emits no test wrapper, so the module
//! can call the binding like any other function. The fixture also checks the
//! steps stay registered and the feature resolves in the trybuild crate.
#![deny(warnings)]

use rstest_bdd_macros::{given, scenario, then, when};

#[given("a precondition")]
fn precondition() {}

#[when("an action occurs")]
fn action() {}

#[then("a result is produced")]
fn result() {}

#[scenario(path = "basic.feature", attributes = [])]
fn callable_emission() {}

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("basic.feature");

fn main() {
    callable_emission();
}
