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
    ffi::OsString,
    io,
    panic::{self, AssertUnwindSafe, UnwindSafe},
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
    normalize_target_paths,
    strip_nightly_macro_backtrace_hint,
};

#[path = "trybuild_macros/staging.rs"]
mod staging;

#[path = "trybuild_macros/text_io.rs"]
mod text_io;

// Preparation of the two nested build trees, in its own file so the timed
// assertions and their setup stay separately readable.
#[path = "trybuild_macros/preparation.rs"]
mod preparation;

#[path = "trybuild_macros/runner.rs"]
mod runner;

// Fixture catalogue registration lives in its own module so the main fixture
// helpers stay within the file-size budget.
#[path = "trybuild_macros/catalogues.rs"]
mod catalogues;

#[path = "trybuild_macros/normalized.rs"]
mod normalized;

#[path = "trybuild_macros/lint.rs"]
mod lint;

#[path = "trybuild_macros/scoped_child.rs"]
mod scoped_child;

#[path = "trybuild_macros/tracking.rs"]
mod tracking;

#[path = "trybuild_macros/wip.rs"]
mod wip;

#[path = "trybuild_macros/wrappers.rs"]
mod wrappers;

pub(crate) use catalogues::run_passing_macro_tests;
use wip::*;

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

/// Queue the tracking fixture last so its dep-info remains available for the
/// post-trybuild assertion.
fn run_feature_tracking_test(t: &trybuild::TestCases) {
    t.pass(macros_fixture(MacroFixtureCase::from("scenario_feature_tracking.rs")).as_std_path());
}

fn run_failing_macro_tests(t: &trybuild::TestCases) {
    for case in [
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
        MacroFixtureCase::from("cancel_after_first_poll_requires_async.rs"),
        MacroFixtureCase::from("cancel_after_first_poll_requires_unit.rs"),
    ] {
        t.compile_fail(macros_fixture(case).as_std_path());
    }
}

/// Run the UI fixtures that must compile.
///
/// The runtime-error shape fixture is the downstream twin of the crate's
/// `shape_tests` tripwire: it destructures each released shape field by field,
/// so a field or variant that stops being nameable fails here as well as in
/// the crate's own test build. The reporting-status fixture is its counterpart
/// for the conversion's status shapes: it matches `ScenarioStatus` with the
/// wildcard a downstream crate must write, reads each state through its
/// accessors, and binds `ScenarioRecord::line()` as the `Option<u32>` it now
/// returns.
fn run_passing_ui_tests(t: &trybuild::TestCases) {
    for case in [
        UiFixtureCase::from("runtime_error_shapes_compile.rs"),
        UiFixtureCase::from("reporting_status_compile.rs"),
    ] {
        t.pass(ui_fixture(case).as_std_path());
    }
}

fn run_failing_ui_tests(t: &trybuild::TestCases) -> io::Result<()> {
    catalogues::run_failing_ui_tests(t)
}

#[expect(
    unexpected_cfgs,
    reason = "integration test inspects dependency feature flags"
)]
fn run_conditional_ordering_tests(
    t: &trybuild::TestCases,
    target_dir: Option<&OsString>,
) -> io::Result<()> {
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
        compile_fail_missing_step_warning(t, target_dir)?;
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

type Normalizer = Box<dyn for<'a> Fn(NormalizerInput<'a>) -> String + UnwindSafe>;

fn function_normalizer(function: for<'a> fn(NormalizerInput<'a>) -> String) -> Normalizer {
    Box::new(function)
}

fn fixture_path_normalizer(target_dir: Option<&OsString>) -> Normalizer {
    let target_dir = target_dir.cloned();
    Box::new(move |input| normalize_fixture_paths(input, target_dir.clone()))
}

fn target_path_normalizer(
    target_dir: Option<&OsString>,
    effective_root: Option<&str>,
) -> Normalizer {
    let target_dir = target_dir.cloned();
    let effective_root = effective_root.map(str::to_owned);
    Box::new(move |input| {
        normalize_target_paths(input, target_dir.clone(), effective_root.as_deref())
    })
}

#[rustversion::not(nightly)]
const MISSING_STEP_WARNING_FIXTURE: &str = "scenario_missing_step_warning.rs";

#[rustversion::nightly]
const MISSING_STEP_WARNING_FIXTURE: &str = "nightly_registry_warning.rs";

fn compile_fail_missing_step_warning(
    _t: &trybuild::TestCases,
    target_dir: Option<&OsString>,
) -> io::Result<()> {
    let normalizers = [
        function_normalizer(strip_nightly_macro_backtrace_hint),
        fixture_path_normalizer(target_dir),
    ];
    compile_fail_with_normalized_output(
        macros_fixture(MacroFixtureCase::from(MISSING_STEP_WARNING_FIXTURE)),
        &normalizers,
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
