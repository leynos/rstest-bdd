//! Child-process policy matrix for `scenarios!` row tags.
//!
//! Every filtered and unfiltered shape runs under both fail-on-skipped
//! policies, so the generated `rstest` cases themselves prove the binding.

use crate::row_tag_child_matrix::{ChildCase, run_matrix};

/// The generated-case invocations for every outline shape.
const CASES: &[ChildCase] = &[
    ChildCase {
        label: "check unfiltered, policy disabled",
        filter: "all_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: false,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_check_provider::case_1_optional_providers_preview ... ok",
            "test all_rows::row_tags_scenarios::row_tags_check_provider::case_2_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check unfiltered, policy enabled",
        filter: "all_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: true,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_check_provider::case_1_optional_providers_preview ... ok",
            "test all_rows::row_tags_scenarios::row_tags_check_provider::case_2_required_providers_stable ... FAILED",
        ],
        expected_assertions: &["Check <provider>"],
        should_fail: true,
    },
    ChildCase {
        label: "check filtered optional, policy disabled",
        filter: "optional_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: false,
        expected_results: &[
            "test optional_rows::row_tags_scenarios::row_tags_check_provider::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered optional, policy enabled",
        filter: "optional_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: true,
        expected_results: &[
            "test optional_rows::row_tags_scenarios::row_tags_check_provider::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered required, policy disabled",
        filter: "required_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: false,
        expected_results: &[
            "test required_rows::row_tags_scenarios::row_tags_check_provider::case_1_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "check filtered required, policy enabled",
        filter: "required_rows::row_tags_scenarios::row_tags_check_provider::",
        fail_on_skipped: true,
        expected_results: &[
            "test required_rows::row_tags_scenarios::row_tags_check_provider::case_1_required_providers_stable ... FAILED",
        ],
        expected_assertions: &["Check <provider>"],
        should_fail: true,
    },
    ChildCase {
        label: "placeholder-free unfiltered, policy disabled",
        filter: "all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: false,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_optional_providers_preview ... ok",
            "test all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_2_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free unfiltered, policy enabled",
        filter: "all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: true,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_optional_providers_preview ... ok",
            "test all_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_2_required_providers_stable ... FAILED",
        ],
        expected_assertions: &["Rows without placeholders"],
        should_fail: true,
    },
    ChildCase {
        label: "placeholder-free optional, policy disabled",
        filter: "optional_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: false,
        expected_results: &[
            "test optional_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free optional, policy enabled",
        filter: "optional_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: true,
        expected_results: &[
            "test optional_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_optional_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free required, policy disabled",
        filter: "required_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: false,
        expected_results: &[
            "test required_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_required_providers_stable ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "placeholder-free required, policy enabled",
        filter: "required_rows::row_tags_scenarios::row_tags_rows_without_placeholders::",
        fail_on_skipped: true,
        expected_results: &[
            "test required_rows::row_tags_scenarios::row_tags_rows_without_placeholders::case_1_required_providers_stable ... FAILED",
        ],
        expected_assertions: &["Rows without placeholders"],
        should_fail: true,
    },
    ChildCase {
        label: "passing row, policy disabled",
        filter: "all_rows::row_tags_scenarios::row_tags_pass_provider::",
        fail_on_skipped: false,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_pass_provider::case_1_available_providers_healthy ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "passing row, policy enabled",
        filter: "all_rows::row_tags_scenarios::row_tags_pass_provider::",
        fail_on_skipped: true,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_pass_provider::case_1_available_providers_healthy ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "bypassed trailing step, policy disabled",
        filter: "all_rows::row_tags_scenarios::row_tags_bypass_provider::",
        fail_on_skipped: false,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_bypass_provider::case_1_bypassed_providers_preview ... ok",
        ],
        expected_assertions: &[],
        should_fail: false,
    },
    ChildCase {
        label: "bypassed trailing step, policy enabled",
        filter: "all_rows::row_tags_scenarios::row_tags_bypass_provider::",
        fail_on_skipped: true,
        expected_results: &[
            "test all_rows::row_tags_scenarios::row_tags_bypass_provider::case_1_bypassed_providers_preview ... FAILED",
        ],
        expected_assertions: &["Bypass <provider>"],
        should_fail: true,
    },
];

/// Generated cases bind the matching row to its own skip policy.
#[test]
fn generated_cases_bind_rows_to_their_own_skip_policy() { run_matrix(CASES); }
