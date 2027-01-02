//! Compile-fail macro diagnostics whose output needs normalization.
//!
//! A Gherkin parse error renders its expected tokens in hash order, which
//! varies between calls, so the comparison sorts them first. Trybuild
//! normalizes the feature path in the message itself, and the `-->` location
//! lines go through the shared fixture-path normalizer. Loader diagnostics
//! that underline a whole macro invocation also go through
//! `normalize_caret_underline`, because platforms render the underlined width
//! differently. Source-size diagnostics pass through
//! `normalize_source_size_limits`, which redacts the current byte limits.

use std::{ffi::OsString, io};

use super::{
    MacroFixtureCase,
    compile_fail_with_normalized_output,
    fixture_path_normalizer,
    function_normalizer,
    macros_fixture,
    target_path_normalizer,
    wrappers::{
        normalize_caret_underline,
        normalize_gherkin_expected_tokens,
        normalize_source_size_limits,
    },
};

/// Fixtures whose diagnostics need only target-path normalization.
const PATH_ONLY_FIXTURES: &[&str] = &[
    "scenario_missing_file.rs",
    "scenarios_autodiscovery_invalid_path.rs",
    "scenarios_missing_dir.rs",
];

/// Run path-only feature-loader diagnostics.
///
/// Every comparison covers the complete diagnostic against its committed
/// snapshot through the same path-only normalizer composition. The runner
/// resolves the wrapper root and passes it here so the regression and the
/// production test share one composition.
///
/// # Errors
///
/// Returns the I/O error from reading an expectation or a work-in-progress
/// digest, or the mismatch panic propagated by the shared comparison when a
/// diagnostic differs from its committed snapshot.
pub(super) fn run_path_only_diagnostics(
    target_dir: Option<&OsString>,
    effective_root: Option<&str>,
    cases: &[&str],
) -> io::Result<()> {
    let path_only = [target_path_normalizer(target_dir, effective_root)];
    for case in cases {
        compile_fail_with_normalized_output(
            macros_fixture(MacroFixtureCase::from(*case)),
            &path_only,
        )?;
    }
    Ok(())
}

/// Run the feature-loader diagnostics whose output needs normalization.
///
/// `target_dir` is the injected `CARGO_TARGET_DIR` value and `effective_root`
/// is the physical root a Cargo wrapper's target link resolves to, supplied by
/// the runner's composition boundary.
///
/// # Errors
///
/// Returns the I/O error from reading an expectation or a work-in-progress
/// digest, or the mismatch panic propagated by the shared comparison when a
/// diagnostic differs from its committed snapshot.
pub(super) fn run_macro_diagnostics(
    target_dir: Option<&OsString>,
    effective_root: Option<&str>,
) -> io::Result<()> {
    run_path_only_diagnostics(target_dir, effective_root, PATH_ONLY_FIXTURES)?;
    let normalizers = [
        function_normalizer(normalize_gherkin_expected_tokens),
        target_path_normalizer(target_dir, effective_root),
        fixture_path_normalizer(target_dir),
        function_normalizer(normalize_caret_underline),
    ];
    for case in [
        "scenario_parse_error.rs",
        "scenario_invalid_utf8.rs",
        "docstring_invalid_closing_fence.rs",
    ] {
        compile_fail_with_normalized_output(
            macros_fixture(MacroFixtureCase::from(case)),
            &normalizers,
        )?;
    }
    let oversized_normalizers = [
        function_normalizer(normalize_gherkin_expected_tokens),
        target_path_normalizer(target_dir, effective_root),
        fixture_path_normalizer(target_dir),
        function_normalizer(normalize_caret_underline),
        function_normalizer(normalize_source_size_limits),
    ];
    compile_fail_with_normalized_output(
        macros_fixture(MacroFixtureCase::from("scenario_oversized.rs")),
        &oversized_normalizers,
    )?;
    Ok(())
}
