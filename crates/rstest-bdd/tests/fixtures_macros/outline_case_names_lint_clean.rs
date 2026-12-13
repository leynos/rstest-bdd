//! Compile-pass fixture proving Scenario Outline case names stay lint-clean.
//!
//! The generated case identifiers cover digit-led values, keywords (`type` and
//! edition 2024's `gen`), a punctuation-only value, a collapsed separator, and
//! a duplicate. `#![deny(warnings)]` turns any `non_snake_case` finding into a
//! compile failure.

#![deny(warnings)]

use rstest_bdd_macros::{given, scenario};

/// Accept any substituted label so the outline executes without assertions.
#[given("the label {label:string} is accepted")]
fn accept_label(label: String) { let _ = label; }

/// Bind the outline whose case labels exercise every sanitization rule.
#[scenario(path = "outline_case_names.feature")]
fn outline_case_names_are_lint_clean(label: String) { let _ = label; }

fn main() {}