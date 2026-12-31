//! Compile-fail macro diagnostics whose output needs normalization.
//!
//! A Gherkin parse error renders its expected tokens in hash order, which
//! varies between calls, so the comparison sorts them first. Trybuild
//! normalizes the feature path in the message itself, and the `-->` location
//! lines go through the shared fixture-path normalizer.

use std::{ffi::OsString, io};

use super::{
    MacroFixtureCase,
    compile_fail_with_normalized_output,
    fixture_path_normalizer,
    function_normalizer,
    macros_fixture,
    wrappers::{normalize_caret_underline, normalize_gherkin_expected_tokens},
};

/// Run the feature-loader diagnostics whose output needs normalization.
///
/// `target_dir` is the injected `CARGO_TARGET_DIR` value.
///
/// # Errors
///
/// Returns the I/O error from reading an expectation or a work-in-progress
/// digest, or the mismatch panic propagated by the shared comparison when a
/// diagnostic differs from its committed snapshot.
pub(super) fn run_macro_diagnostics(target_dir: Option<&OsString>) -> io::Result<()> {
    for case in ["scenario_parse_error.rs", "scenario_invalid_utf8.rs"] {
        let normalizers = [
            function_normalizer(normalize_gherkin_expected_tokens),
            fixture_path_normalizer(target_dir),
            function_normalizer(normalize_caret_underline),
        ];
        compile_fail_with_normalized_output(
            macros_fixture(MacroFixtureCase::from(case)),
            &normalizers,
        )?;
    }
    Ok(())
}
