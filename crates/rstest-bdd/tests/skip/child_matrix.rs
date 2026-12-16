//! Child-process policy matrix for `#[scenario]` row tags.
//!
//! The collector in `scenarios/collector.rs` calls the generated functions
//! directly with supplied indices. This matrix runs the same generated tests
//! as real libtest cases under both fail-on-skipped policies, so their Rust
//! outcomes are observed rather than only their reports.

use crate::row_tag_child_matrix::{ChildCase, run_matrix};

/// The generated-case invocations for every outline shape.
const CASES: &[ChildCase] = &[
    ChildCase {
        label: "check unfiltered, policy disabled",
        filter: "scenarios::row_tags_all::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_all::case_1_optional_providers_preview ... ok",
            "test scenarios::row_tags_all::case_2_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check unfiltered, policy enabled",
        filter: "scenarios::row_tags_all::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_all::case_1_optional_providers_preview ... ok",
            "test scenarios::row_tags_all::case_2_required_providers_stable ... FAILED",
        ],
        expected_assertions: &[],
        should_fail: true,
    },
    ChildCase {
        label: "check filtered optional, policy disabled",
        filter: "scenarios::row_tags_optional::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_optional::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered optional, policy enabled",
        filter: "scenarios::row_tags_optional::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_optional::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered required, policy disabled",
        filter: "scenarios::row_tags_required::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_required::case_1_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered required, policy enabled",
        filter: "scenarios::row_tags_required::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_required::case_1_required_providers_stable ... FAILED",
        ],
        expected_assertions: &[],
        should_fail: true,
    },
    ChildCase {
        label: "placeholder-free unfiltered, policy disabled",
        filter: "scenarios::row_tags_no_placeholders::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders::case_1_optional_providers_preview ... ok",
            "test scenarios::row_tags_no_placeholders::case_2_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free unfiltered, policy enabled",
        filter: "scenarios::row_tags_no_placeholders::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders::case_1_optional_providers_preview ... ok",
            "test scenarios::row_tags_no_placeholders::case_2_required_providers_stable ... FAILED",
        ],
        expected_assertions: &[],
        should_fail: true,
    },
    ChildCase {
        label: "placeholder-free optional, policy disabled",
        filter: "scenarios::row_tags_no_placeholders_optional::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders_optional::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free optional, policy enabled",
        filter: "scenarios::row_tags_no_placeholders_optional::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders_optional::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free required, policy disabled",
        filter: "scenarios::row_tags_no_placeholders_required::",
        fail_on_skipped: false,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders_required::case_1_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free required, policy enabled",
        filter: "scenarios::row_tags_no_placeholders_required::",
        fail_on_skipped: true,
        expected_results: &[
            "test scenarios::row_tags_no_placeholders_required::case_1_required_providers_stable ... FAILED",
        ],
        expected_assertions: &[],
        should_fail: true,
    },
];

/// Generated `#[scenario]` cases bind the matching row to its own policy.
#[test]
fn generated_scenario_cases_bind_rows_to_their_own_skip_policy() { run_matrix(CASES); }
