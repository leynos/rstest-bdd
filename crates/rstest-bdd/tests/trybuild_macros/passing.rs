//! Compile-pass fixture registration for the trybuild macro suite.
//!
//! The list lives here rather than in the parent so the parent stays within
//! the workspace's per-file line budget after a target-branch merge added its
//! own passing fixtures to the same list.

use super::{MacroFixtureCase, macros_fixture};

pub(super) fn run_passing_macro_tests(t: &trybuild::TestCases) {
    for case in [
        MacroFixtureCase::from("step_macros.rs"),
        MacroFixtureCase::from("step_macros_unicode.rs"),
        MacroFixtureCase::from("docstring_media_type.rs"),
        MacroFixtureCase::from("step_named_arguments.rs"),
        MacroFixtureCase::from("scenario_single_match.rs"),
        MacroFixtureCase::from("scenario_punctuated_tags.rs"),
        MacroFixtureCase::from("scenario_outline_datatable.rs"),
        MacroFixtureCase::from("outline_placeholder_value_verbatim.rs"),
        MacroFixtureCase::from("outline_undefined_placeholder.rs"),
        MacroFixtureCase::from("scenario_state_default.rs"),
        MacroFixtureCase::from("scenarios_fixtures.rs"),
        MacroFixtureCase::from("scenarios_autodiscovery.rs"),
        MacroFixtureCase::from("scenario_harness_params.rs"),
        MacroFixtureCase::from("scenario_third_party_harness_cookbook.rs"),
        MacroFixtureCase::from("scenario_bulk_migration_cookbook.rs"),
        MacroFixtureCase::from("scenario_harness_failing.rs"),
        MacroFixtureCase::from("scenario_async_step_tokio_bridge.rs"),
        MacroFixtureCase::from("scenario_step_libraries.rs"),
        MacroFixtureCase::from("scenario_outline_row_tags.rs"),
        MacroFixtureCase::from("scenario_outline_empty_examples.rs"),
        MacroFixtureCase::from("scenario_local_and_cross_crate_libraries.rs"),
        MacroFixtureCase::from("scenarios_step_libraries.rs"),
        MacroFixtureCase::from("step_args_named_fields.rs"),
        MacroFixtureCase::from("execution_policy_reexports.rs"),
        MacroFixtureCase::from("scenarios_harness_params.rs"),
        MacroFixtureCase::from("harness_context_coexist.rs"),
        MacroFixtureCase::from("harness_extractors_pass.rs"),
        MacroFixtureCase::from("step_fixture_requirements/all_immutable_fixtures.rs"),
        MacroFixtureCase::from("step_fixture_requirements/fixture_requirements_emitted.rs"),
        MacroFixtureCase::from("step_fixture_requirements/single_mutable_fixture.rs"),
        MacroFixtureCase::from("step_fixture_requirements/mixed_mutability_fixtures.rs"),
        MacroFixtureCase::from("step_fixture_requirements/two_mutable_fixtures.rs"),
        MacroFixtureCase::from("step_return_dispatch_lint_clean.rs"),
        MacroFixtureCase::from("scenario_skip_unless_pass.rs"),
        MacroFixtureCase::from("scenario_callable_emission.rs"),
        MacroFixtureCase::from("outline_case_names_lint_clean.rs"),
        MacroFixtureCase::from("failure_context_regular.rs"),
        MacroFixtureCase::from("failure_context_rule_outline.rs"),
        MacroFixtureCase::from("failure_context_outline_without_case_index.rs"),
        MacroFixtureCase::from("statement_fixture_prelude.rs"),
    ] {
        t.pass(macros_fixture(case).as_std_path());
    }
}
