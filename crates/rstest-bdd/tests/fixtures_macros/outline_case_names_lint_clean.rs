//! Compile-pass fixture for a Scenario Outline whose rows exercise every
//! sanitization rule.
//!
//! The rows cover digit-led values, keywords (`type` and edition 2024's
//! `gen`), a punctuation-only value, a collapsed separator, and a duplicate.
//!
//! `#![deny(warnings)]` here guards only the code this `--bin` target compiles:
//! the step function, the `#[scenario]` binding, and the non-test scaffolding
//! the macros expand outside them. It cannot see the `#[case::<label>]`
//! identifiers, because rstest wraps each generated case in `#[cfg(test)]` and
//! a bin target builds without `--test`. The real lint oracle for those
//! identifiers is `tests/outline_case_names.rs`, an integration-test target
//! that also denies warnings and does compile the case modules.

#![deny(warnings)]

use rstest_bdd_macros::{given, scenario};

/// Accept any substituted label so the outline executes without assertions.
#[given("the label {label} is accepted")]
fn accept_label(label: String) { let _ = label; }

/// Bind the outline whose case labels exercise every sanitization rule.
#[scenario(path = "outline_case_names.feature")]
fn outline_case_names_are_lint_clean(label: String) { let _ = label; }

fn main() {}