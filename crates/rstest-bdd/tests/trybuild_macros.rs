//! Compile-time tests for rstest-bdd procedural macros using trybuild.
//! These tests verify that the `#[step]` and `#[scenario]` macros register
//! step definitions, surface compile-time validation errors, and emit clear
//! diagnostics. Trybuild executes the fixture crates and compares stderr
//! against checked-in snapshots.
//!
//! Normalizers rewrite fixture paths and strip nightly-only hints so the
//! assertions remain stable across platforms.
use std::{
    borrow::Cow,
    env,
    io,
    panic::{self, AssertUnwindSafe},
    path::Path as StdPath,
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs::Dir};
use wrappers::{
    MacroFixtureCase,
    NormalizerInput,
    UiFixtureCase,
    normalize_conditional_trait_help,
    normalize_fixture_paths,
    strip_nightly_macro_backtrace_hint,
};

#[path = "trybuild_macros/staging.rs"]
mod staging;

// Preparation of the two nested build trees, in its own file so the timed
// assertions and their setup stay separately readable.
#[path = "trybuild_macros/preparation.rs"]
mod preparation;

#[path = "trybuild_macros/runner.rs"]
mod runner;

// Feature-loader diagnostics whose output needs normalization keep their own
// registration, so the main fixture list stays within the file-size budget.
#[path = "trybuild_macros/normalized.rs"]
mod normalized;

#[path = "trybuild_macros/lint.rs"]
mod lint;

#[path = "trybuild_macros/ui_cases.rs"]
mod ui_cases;

#[path = "trybuild_macros/scoped_child.rs"]
mod scoped_child;

#[path = "trybuild_macros/tracking.rs"]
mod tracking;

#[path = "trybuild_macros/wip.rs"]
mod wip;

#[path = "trybuild_macros/wrappers.rs"]
mod wrappers;

use wip::{read_wip_stderr, remove_stale_wip_stderr, wip_stderr_path, wip_stderr_path_from_output};

fn macros_fixture(case: impl Into<MacroFixtureCase>) -> Utf8PathBuf {
    let case = case.into();
    let case_str: &str = case.as_ref();
    staging::macros_fixture(case_str)
}

fn ui_fixture(case: impl Into<UiFixtureCase>) -> Utf8PathBuf {
    let case = case.into();
    let case_str: &str = case.as_ref();
    staging::ui_fixture(case_str)
}

fn run_passing_macro_tests(t: &trybuild::TestCases) {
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

/// Queue the tracking fixture last so its dep-info remains available for the
/// post-trybuild assertion.
fn run_feature_tracking_test(t: &trybuild::TestCases) {
    t.pass(macros_fixture(MacroFixtureCase::from("scenario_feature_tracking.rs")).as_std_path());
}

fn run_failing_macro_tests(t: &trybuild::TestCases) {
    for case in [
        MacroFixtureCase::from("scenario_missing_file.rs"),
        MacroFixtureCase::from("scenario_malformed_examples_docstring.rs"),
        MacroFixtureCase::from("scenario_missing_name.rs"),
        MacroFixtureCase::from("scenario_missing_name_empty.rs"),
        MacroFixtureCase::from("scenario_missing_path.rs"),
        MacroFixtureCase::from("scenario_result_requires_unit.rs"),
        MacroFixtureCase::from("scenario_step_result_requires_unit.rs"),
        MacroFixtureCase::from("scenario_name_and_index.rs"),
        MacroFixtureCase::from("scenario_index_and_name.rs"),
        MacroFixtureCase::from("scenario_index_out_of_range.rs"),
        MacroFixtureCase::from("scenario_duplicate_name.rs"),
        MacroFixtureCase::from("scenario_duplicate_name_rule.rs"),
        MacroFixtureCase::from("scenario_tags_no_match.rs"),
        MacroFixtureCase::from("scenario_direct_rule_tag_mismatch.rs"),
        MacroFixtureCase::from("scenario_rule_tag_set.rs"),
        MacroFixtureCase::from("step_macros_invalid_identifier.rs"),
        MacroFixtureCase::from("step_tuple_pattern.rs"),
        MacroFixtureCase::from("step_struct_pattern.rs"),
        MacroFixtureCase::from("step_nested_pattern.rs"),
        MacroFixtureCase::from("scenarios_fixtures_duplicate.rs"),
        MacroFixtureCase::from("scenarios_fixtures_malformed.rs"),
        MacroFixtureCase::from("scenarios_autodiscovery_invalid_path.rs"),
        MacroFixtureCase::from("scenario_harness_invalid.rs"),
        MacroFixtureCase::from("scenario_attributes_invalid.rs"),
        MacroFixtureCase::from("scenario_callable_outline.rs"),
        MacroFixtureCase::from("scenario_callable_nonempty_attributes.rs"),
        MacroFixtureCase::from("scenario_callable_duplicate_attributes.rs"),
        MacroFixtureCase::from("scenario_callable_async.rs"),
        MacroFixtureCase::from("scenario_callable_parameter.rs"),
        MacroFixtureCase::from("scenario_callable_fixture_parameter.rs"),
        MacroFixtureCase::from("scenario_callable_test_attribute.rs"),
        MacroFixtureCase::from("scenarios_harness_invalid.rs"),
        MacroFixtureCase::from("scenarios_attributes_invalid.rs"),
        MacroFixtureCase::from("scenarios_attributes_empty_list.rs"),
        MacroFixtureCase::from("scenario_harness_not_default.rs"),
        MacroFixtureCase::from("scenario_harness_async_rejected.rs"),
        MacroFixtureCase::from("scenario_outline_harness_async_rejected.rs"),
        MacroFixtureCase::from("scenario_malformed_step_libraries.rs"),
        MacroFixtureCase::from("scenarios_malformed_step_libraries.rs"),
        MacroFixtureCase::from("scenarios_duplicate_step_libraries.rs"),
        MacroFixtureCase::from("result_fixture_requires_result_scenario.rs"),
        MacroFixtureCase::from("scenario_skip_unless_duplicate.rs"),
        MacroFixtureCase::from("scenario_skip_unless_not_path.rs"),
        MacroFixtureCase::from("scenario_unknown_argument.rs"),
        MacroFixtureCase::from("scenario_skip_unless_wrong_signature.rs"),
    ] {
        t.compile_fail(macros_fixture(case).as_std_path());
    }
}

/// Run the UI fixtures that must compile.
///
/// The runtime-error shape fixture is the downstream twin of the crate's
/// `shape_tests` tripwire: it destructures each released shape field by field,
/// so a field or variant that stops being nameable fails here as well as in
/// the crate's own test build.
fn run_passing_ui_tests(t: &trybuild::TestCases) {
    t.pass(ui_fixture("runtime_error_shapes_compile.rs").as_std_path());
}

fn run_failing_ui_tests(t: &trybuild::TestCases) -> io::Result<()> {
    ui_cases::run_failing_ui_tests(t)?;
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
    ] {
        t.compile_fail(ui_fixture(case).as_std_path());
    }
    for fixture in [
        "step_return_alias_error_not_display.rs",
        "step_return_direct_error_not_display.rs",
    ] {
        compile_fail_with_normalized_output(
            ui_fixture(UiFixtureCase::from(fixture)),
            &[normalize_conditional_trait_help],
        )?;
    }
    Ok(())
}

#[expect(
    unexpected_cfgs,
    reason = "integration test inspects dependency feature flags"
)]
fn run_conditional_ordering_tests(t: &trybuild::TestCases) -> io::Result<()> {
    let ordering_cases = [
        MacroFixtureCase::from("scenario_missing_step.rs"),
        MacroFixtureCase::from("scenario_out_of_order.rs"),
    ];

    if cfg!(feature = "strict-compile-time-validation") {
        for case in ordering_cases.iter().cloned() {
            t.compile_fail(macros_fixture(case).as_std_path());
        }
    } else {
        for case in ordering_cases.iter().cloned() {
            t.pass(macros_fixture(case).as_std_path());
        }
        compile_fail_missing_step_warning(t)?;
    }

    Ok(())
}

#[expect(
    unexpected_cfgs,
    reason = "integration test inspects dependency feature flags"
)]
fn run_conditional_ambiguous_step_test(t: &trybuild::TestCases) {
    if cfg!(feature = "compile-time-validation") {
        t.compile_fail(
            macros_fixture(MacroFixtureCase::from("scenario_ambiguous_step.rs")).as_std_path(),
        );
    }
}

type Normalizer = for<'a> fn(NormalizerInput<'a>) -> String;

#[rustversion::not(nightly)]
fn compile_fail_missing_step_warning(_t: &trybuild::TestCases) -> io::Result<()> {
    compile_fail_with_normalized_output(
        macros_fixture(MacroFixtureCase::from("scenario_missing_step_warning.rs")),
        &[strip_nightly_macro_backtrace_hint, normalize_fixture_paths],
    )
}

#[rustversion::nightly]
fn compile_fail_missing_step_warning(_t: &trybuild::TestCases) -> io::Result<()> {
    compile_fail_with_normalized_output(
        macros_fixture(MacroFixtureCase::from("nightly_registry_warning.rs")),
        &[strip_nightly_macro_backtrace_hint, normalize_fixture_paths],
    )
}

fn compile_fail_with_normalized_output(
    test_path: impl AsRef<Utf8Path>,
    normalizers: &[Normalizer],
) -> io::Result<()> {
    let test_path = test_path.as_ref();
    let crate_dir = Dir::open_ambient_dir(
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).as_std_path(),
        ambient_authority(),
    )?;
    let expected_path = expected_stderr_path(test_path.as_std_path());
    let expected = crate_dir.read_to_string(expected_path.as_std_path())?;

    remove_stale_wip_stderr(test_path)?;
    crate_dir.remove_file(expected_path.as_std_path())?;

    run_compile_fail_with_normalized_output(
        || {
            let t = trybuild::TestCases::new();
            t.compile_fail(test_path.as_std_path());
        },
        || crate_dir.write(expected_path.as_std_path(), expected.as_bytes()),
        test_path,
        normalizers,
    )
}

fn run_compile_fail_with_normalized_output<F, R>(
    compile_fail: F,
    restore_expected: R,
    test_path: &Utf8Path,
    normalizers: &[Normalizer],
) -> io::Result<()>
where
    F: FnOnce(),
    R: FnOnce() -> io::Result<()>,
{
    let compilation = panic::catch_unwind(AssertUnwindSafe(compile_fail));
    restore_expected()?;

    match compilation {
        Ok(()) => Ok(()),
        Err(panic) => {
            if normalized_outputs_match(test_path, normalizers, panic_message(&panic).as_deref())? {
                return Ok(());
            }

            panic::resume_unwind(panic);
        }
    }
}

/// The panic payload's message, when it is a string.
fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> Option<String> {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
}

fn normalized_outputs_match(
    test_path: &Utf8Path,
    normalizers: &[Normalizer],
    panic_message: Option<&str>,
) -> io::Result<bool> {
    let crate_dir = Dir::open_ambient_dir(
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).as_std_path(),
        ambient_authority(),
    )?;
    let expected_path = expected_stderr_path(test_path.as_std_path());
    let current_dir = Dir::open_ambient_dir(".", ambient_authority())?;
    let default_path = wip_stderr_path(test_path.as_std_path());
    let Some((actual, is_in_current_dir, actual_path)) =
        locate_wip_output(&current_dir, &crate_dir, &default_path, panic_message)?
    else {
        return Ok(false);
    };
    let expected = crate_dir.read_to_string(expected_path.as_std_path())?;

    if apply_normalizers(NormalizerInput::from(actual.as_str()), normalizers)
        == apply_normalizers(NormalizerInput::from(expected.as_str()), normalizers)
    {
        let wip_dir = if is_in_current_dir {
            &current_dir
        } else {
            &crate_dir
        };
        wip_dir.remove_file(actual_path.as_std_path())?;
        return Ok(true);
    }

    Ok(false)
}

fn expected_stderr_path(test_path: &StdPath) -> Utf8PathBuf {
    let Ok(mut path) = Utf8PathBuf::from_path_buf(test_path.to_path_buf()) else {
        panic!("test_path must be valid UTF-8");
    };
    path.set_extension("stderr");
    path
}

fn apply_normalizers<'a>(input: NormalizerInput<'a>, normalizers: &[Normalizer]) -> Cow<'a, str> {
    let mut value = Cow::Borrowed(input.0);
    for normalize in normalizers {
        value = Cow::Owned(normalize(NormalizerInput::from(value.as_ref())));
    }
    value
}

#[cfg(test)]
#[path = "trybuild_macros/helper_tests.rs"]
mod helper_tests;

/// Find trybuild's work-in-progress output, reading it when present.
///
/// The constructed `wip` path is tried first. A diagnostic rendered on
/// another host names the file with that host's separator, so when the
/// constructed path is absent the name is recovered from the diagnostic.
fn locate_wip_output(
    current_dir: &Dir,
    crate_dir: &Dir,
    default_path: &Utf8Path,
    panic_message: Option<&str>,
) -> io::Result<Option<(String, bool, Utf8PathBuf)>> {
    match read_wip_stderr(current_dir, crate_dir, default_path.as_std_path()) {
        Ok((actual, in_current)) => return Ok(Some((actual, in_current, default_path.to_owned()))),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Err(_) => {}
    }
    let Some(named) = panic_message.and_then(wip_stderr_path_from_output) else {
        return Ok(None);
    };
    if named.file_name() != default_path.file_name() {
        return Ok(None);
    }
    let (actual, in_current) = read_wip_stderr(current_dir, crate_dir, named.as_std_path())?;
    Ok(Some((actual, in_current, named)))
}
