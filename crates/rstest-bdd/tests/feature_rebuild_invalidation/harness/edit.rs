//! Scratch feature-file edits for the 10.3.3 rebuild experiments.
//!
//! The rebuild experiment edits the scratch copy of the fixture's feature file
//! twice, each time changing exactly one value so the recompiled binary can be
//! tied to that edit:
//!
//! 1. The `Then` step's numeric argument changes from `100` to `101`, and the recompiled step must
//!    fail against the new expectation.
//! 2. The `When` step's `DocString` opening annotation changes from `application/json` to
//!    `application/yaml`, and the recompiled step must fail naming the new annotation.
//!
//! Between the two edits the experiment restores the pristine feature content
//! and rebuilds it, so the annotation-only run starts from a passing baseline
//! and differs from the last compiled input only in the annotation.
//!
//! Two CI legs compile the fixture under `strict-compile-time-validation`, so
//! neither edit may touch a step keyword or pattern. Each helper asserts the
//! original text is present before replacing it: a silent no-op replacement
//! would make the follow-up run pass for a reason unrelated to rebuild
//! tracking.
//!
//! Every write pushes the mtime two seconds past the later of the wall clock
//! and the file's existing mtime, so a change is never masked by filesystem
//! timestamp granularity and each later write lands strictly after the one
//! before it.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::fixtures;

/// The `Then` step's captured value before the experiment edits it.
const ORIGINAL_EXPECTATION: u32 = 100;

/// The value the expectation edit switches the `Then` step to.
const EDITED_EXPECTATION: u32 = 101;

/// The `Then` step line prefix the rebuild test rewrites (value only — never
/// the step keyword or pattern text).
const THEN_STEP_PREFIX: &str = "Then the bound expectation is ";

/// The `DocString` opening fence and annotation before the annotation-only edit.
const DOCSTRING_OPENING_ORIGINAL: &str = "\"\"\"application/json";

/// The `DocString` opening fence and annotation the annotation-only edit writes.
const DOCSTRING_OPENING_EDITED: &str = "\"\"\"application/yaml";

/// The new annotation the annotation-only run's failure must name.
pub(crate) const EDITED_ANNOTATION: &str = "application/yaml";

/// Rewrite ONLY the captured value on the `Then` step of the scratch feature.
pub(crate) fn edit_captured_expectation() {
    let feature_path = fixtures::scratch_feature_file();
    let original = read_feature_file(&feature_path);
    let then_line_original = format!("{THEN_STEP_PREFIX}{ORIGINAL_EXPECTATION}");
    let then_line_edited = format!("{THEN_STEP_PREFIX}{EDITED_EXPECTATION}");
    let replaced = original.replace(&then_line_original, &then_line_edited);
    assert_ne!(
        replaced, original,
        "expected to find the `Then` step line `{then_line_original}` in the fixture's feature file; the file has drifted from the contract the experiment relies on"
    );
    write_with_future_mtime(&feature_path, &replaced);
}

/// Restore the pristine checked-in feature content into the scratch copy.
///
/// The write pushes the mtime forward like an edit, so the restored baseline
/// is a genuine rebuild input: a restore whose timestamp stayed at or below
/// the previous edit's future mtime would look unchanged to Cargo and leave
/// the edited binary in place.
pub(crate) fn restore_pristine_feature() {
    let feature_path = fixtures::scratch_feature_file();
    let source_path = fixtures::source_fixture_dir().join("tests/features/invalidation.feature");
    let pristine = read_feature_file(&source_path);
    write_with_future_mtime(&feature_path, &pristine);
}

/// Rewrite ONLY the `DocString` opening annotation of the scratch feature.
///
/// The numeric expectation is checked to still hold the original value, so the
/// annotation-only run differs from the restored baseline only by the
/// annotation text.
pub(crate) fn edit_annotation_only() {
    let feature_path = fixtures::scratch_feature_file();
    let original = read_feature_file(&feature_path);
    let then_line_original = format!("{THEN_STEP_PREFIX}{ORIGINAL_EXPECTATION}");
    assert!(
        original.contains(&then_line_original),
        "the restored fixture must still carry `{then_line_original}` before the annotation-only edit"
    );
    let replaced = original.replace(DOCSTRING_OPENING_ORIGINAL, DOCSTRING_OPENING_EDITED);
    assert_ne!(
        replaced, original,
        "expected to find the DocString opening `{DOCSTRING_OPENING_ORIGINAL}` in the fixture's feature file; the file has drifted from the contract the experiment relies on"
    );
    write_with_future_mtime(&feature_path, &replaced);
}

/// Read a feature file, panicking with its path on failure.
fn read_feature_file(feature_path: &Path) -> String {
    match std::fs::read_to_string(feature_path) {
        Ok(text) => text,
        Err(err) => panic!("cannot read feature file {}: {err}", feature_path.display()),
    }
}

/// Write `contents` to `feature_path` and push its mtime two seconds forward.
///
/// The new time is measured from the later of the wall clock and the file's
/// previous mtime, so a second edit in the same experiment always lands strictly
/// after the first edit's future timestamp.
fn write_with_future_mtime(feature_path: &Path, contents: &str) {
    let previous = std::fs::metadata(feature_path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(UNIX_EPOCH);
    if let Err(err) = std::fs::write(feature_path, contents) {
        panic!(
            "cannot rewrite scratch feature file {}: {err}",
            feature_path.display()
        );
    }
    // On Windows, drop the write handle before reopening to set the time.
    let file = match std::fs::OpenOptions::new().write(true).open(feature_path) {
        Ok(file) => file,
        Err(err) => panic!(
            "cannot reopen scratch feature file {}: {err}",
            feature_path.display()
        ),
    };
    let base = SystemTime::now().max(previous);
    let future = base + Duration::from_secs(2);
    if let Err(err) = file.set_modified(future) {
        panic!("cannot set the scratch feature mtime into the future: {err}");
    }
    drop(file);
}
