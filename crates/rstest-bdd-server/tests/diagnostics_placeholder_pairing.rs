//! Differential pairing between the macro's argument classifier and the
//! server's signature diagnostic.
//!
//! The fixture in `fixtures/step_pattern_pairing.rs` expands through the real
//! `rstest-bdd` step macros inside `crates/rstest-bdd/tests/step_pattern_pairing.rs`
//! and its scenarios execute there. The same source is indexed here: every
//! step function with complete parameter evidence must satisfy the shared
//! binding derivation, so the server publishes no `placeholder-count-mismatch`
//! for a signature the macro accepted.

mod support;

use rstest_bdd_server::{
    handlers::compute_signature_mismatch_diagnostics,
    indexing::index_rust_source,
};
use support::{ScenarioBuilder, TestScenario};

const FIXTURE_SOURCE: &str = include_str!("fixtures/step_pattern_pairing.rs");

const FEATURE_SOURCE: &str = concat!(
    "Feature: pairing\n",
    "  Scenario: s\n",
    "    Given user logs in\n",
    "    Given explicit 5 binding\n",
    "    Given the apple item\n",
    "    Given the pear item\n",
    "    When with 2 and red\n",
    "    Then the count is 7 and 7\n",
);

#[test]
fn accepted_macro_signatures_have_no_server_mismatch() {
    let TestScenario { dir, state } = ScenarioBuilder::new()
        .with_feature("pairing.feature", FEATURE_SOURCE)
        .with_rust_steps("pairing.rs", FIXTURE_SOURCE)
        .build();
    let diagnostics =
        compute_signature_mismatch_diagnostics(&state, &dir.path().join("pairing.rs"));
    assert!(
        diagnostics.is_empty(),
        "macro-accepted fixture signatures must not warn: {diagnostics:?}"
    );
}

#[test]
fn fixture_indexes_every_expected_step() {
    let index = index_rust_source(std::path::PathBuf::from("pairing.rs"), FIXTURE_SOURCE)
        .expect("fixture source should index");
    assert_eq!(
        index.step_definitions.len(),
        15,
        "fixture should index every step definition"
    );
}
