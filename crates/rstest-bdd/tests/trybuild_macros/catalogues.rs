//! Fixture catalogue registration for the trybuild macro suite.
//!
//! Compile-pass and compile-fail fixture lists live here rather than in the
//! parent so it stays within the workspace's per-file line budget. Both lists
//! use the parent's fixture staging and normalizer helpers.

use std::io;

use super::{
    MacroFixtureCase,
    UiFixtureCase,
    compile_fail_with_normalized_output,
    function_normalizer,
    macros_fixture,
    normalize_conditional_trait_help,
    ui_fixture,
};

/// Run the compile-pass macro fixtures.
pub(super) fn run_passing_macro_tests(t: &trybuild::TestCases) {
    for case in [
        MacroFixtureCase::from("step_macros.rs"),
        MacroFixtureCase::from("step_macros_unicode.rs"),
        MacroFixtureCase::from("docstring_media_type.rs"),
        MacroFixtureCase::from("docstring_attributed_bindings.rs"),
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

/// Run the compile-fail UI fixtures.
pub(super) fn run_failing_ui_tests(t: &trybuild::TestCases) -> io::Result<()> {
    for case in [
        UiFixtureCase::from("runtime_error_shape_missing_field.rs"),
        UiFixtureCase::from("datatable_wrong_type.rs"),
        UiFixtureCase::from("datatable_duplicate.rs"),
        UiFixtureCase::from("datatable_duplicate_attr.rs"),
        UiFixtureCase::from("datatable_conflicting_map.rs"),
        UiFixtureCase::from("datatable_optional_requires_option.rs"),
        UiFixtureCase::from("datatable_optional_with_default.rs"),
        UiFixtureCase::from("datatable_truthy_with_parse_with.rs"),
        UiFixtureCase::from("datatable_after_docstring.rs"),
        UiFixtureCase::from("docstring_with_datatable.rs"),
        UiFixtureCase::from("docstring_extractor_conflicts.rs"),
        UiFixtureCase::from("docstring_duplicate.rs"),
        UiFixtureCase::from("docstring_unknown_key.rs"),
        UiFixtureCase::from("docstring_on_placeholder.rs"),
        UiFixtureCase::from("docstring_decoder_not_callable.rs"),
        UiFixtureCase::from("from_duplicate.rs"),
        UiFixtureCase::from("harness_context_with_from.rs"),
        UiFixtureCase::from("harness_context_with_datatable.rs"),
        UiFixtureCase::from("harness_context_with_step_args.rs"),
        UiFixtureCase::from("harness_context_takes_no_arguments.rs"),
        UiFixtureCase::from("harness_context_duplicate.rs"),
        UiFixtureCase::from("harness_context_on_placeholder.rs"),
        UiFixtureCase::from("harness_context_without_step.rs"),
        UiFixtureCase::from("placeholder_missing_param.rs"),
        UiFixtureCase::from("implicit_fixture_missing.rs"),
        UiFixtureCase::from("placeholder_missing_params.rs"),
        UiFixtureCase::from("return_override_result_requires_result.rs"),
        UiFixtureCase::from("step_return_nested_result.rs"),
        UiFixtureCase::from("step_return_impl_trait.rs"),
        UiFixtureCase::from("insert_value_must_use.rs"),
        UiFixtureCase::from("step_args_duplicate_field_attributes.rs"),
        UiFixtureCase::from("harness_extractor_misuse.rs"),
        UiFixtureCase::from("harness_extractor_lifetimes.rs"),
        UiFixtureCase::from("harness_borrow_conflicts.rs"),
        UiFixtureCase::from("harness_extractor_sealed.rs"),
    ] {
        t.compile_fail(ui_fixture(case).as_std_path());
    }
    for fixture in [
        "step_return_alias_error_not_display.rs",
        "step_return_direct_error_not_display.rs",
    ] {
        let normalizers = [function_normalizer(normalize_conditional_trait_help)];
        compile_fail_with_normalized_output(
            ui_fixture(UiFixtureCase::from(fixture)),
            &normalizers,
        )?;
    }
    let normalizers = [function_normalizer(normalize_conditional_trait_help)];
    compile_fail_with_normalized_output(
        ui_fixture(UiFixtureCase::from("harness_extractor_foreign_type.rs")),
        &normalizers,
    )
}
