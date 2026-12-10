//! Compile-pass fixture: tagged Examples rows reach both macro entry points.
//!
//! The feature pairs two Examples blocks with disjoint tags, one of them
//! carrying `@allow_skipped`, and adds a placeholder-free outline. Compiling
//! both the attribute and the autodiscovery form pins the per-row case-policy
//! expansion for tagged rows, which the runtime matrices exercise separately.

use rstest_bdd_macros::{given, scenario, scenarios};

#[given("the {provider} integration is unavailable")]
fn unavailable_integration(provider: String) {
    let _ = provider;
}

#[given("a scenario completes successfully")]
fn completes_successfully() {}

#[scenario(
    path = "../features/macro_row_tags/outline_row_tags.feature",
    name = "Check <provider>"
)]
fn check(provider: String) {
    let _ = provider;
}

mod autodiscovered {
    //! `scenarios!` over the same tagged outlines.
    //!
    //! Trybuild stages the workspace's `tests/features` tree beside the
    //! fixture crate, so the sibling `features` directory is the reachable
    //! path from this crate's root. Only the dedicated `auto` directory is
    //! staged inside the crate itself.

    use super::*;

    scenarios!("../features/macro_row_tags");
}

/// Binary entry point required by the trybuild compile-pass fixture.
fn main() {}
