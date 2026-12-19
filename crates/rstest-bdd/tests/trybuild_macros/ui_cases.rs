//! Compile-fail fixture registration for the trybuild UI suite.
//!
//! The list lives here rather than in the parent so the parent stays within
//! the workspace's per-file line budget.

use std::io;

use super::{
    UiFixtureCase,
    compile_fail_with_normalized_output,
    function_normalizer,
    normalize_conditional_trait_help,
    ui_fixture,
};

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
