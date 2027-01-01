//! Compile-pass fixture: colliding generated names compile through both macro
//! paths.
//!
//! The reused `outline_case_names` features cover a cross-file Feature/Rule
//! collision (`billing.feature` versus `billing_late.feature`), an occupied
//! literal scenario suffix (`occupied_scenario.feature`), and an occupied
//! literal outline row suffix (`occupied.feature`). `scenarios!` expands the
//! whole directory so the expansion-wide feature reservation runs before
//! rule-owned names, while `#[scenario]` binds the occupied-suffix outline
//! directly.
//!
//! Exhaustion is not reachable from a fixture: production adapters bound the
//! suffix range at `usize::MAX`, and the smaller `with_max_suffix` bounds are
//! test-only seams. Unit tests cover the `NameAllocationError::Exhausted`
//! diagnostic tokens and the allocator state that produces them.

use rstest_bdd_macros::{given, scenario, scenarios};

/// Step shared by the placeholder-free outline.
#[given("a precondition")]
fn precondition() {}

/// Step shared by the label outlines.
#[given("the label {label} is recorded")]
fn record_label(label: String) { let _ = label; }

/// Step shared by the colliding feature scenarios; the tag names the case.
#[given("the scenario tag {tag} runs")]
fn scenario_tag(tag: String) { let _ = tag; }

/// Bind the outline whose row labels include an occupied literal suffix.
#[scenario(path = "../features/outline_case_names/occupied.feature")]
fn occupied_rows(label: String) { let _ = label; }

mod discovered {
    //! `scenarios!` over the shared collision fixtures.

    use super::*;

    scenarios!("../features/outline_case_names");
}

/// Binary entry point required by the trybuild compile-pass fixture.
fn main() {}
