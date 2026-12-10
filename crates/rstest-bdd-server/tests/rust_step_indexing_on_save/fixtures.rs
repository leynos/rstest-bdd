//! Rust source fixtures and save helpers.

use super::*;

/// Feature source exercised by the recoverable-diagnostic scenario.
pub(crate) const FEATURE_SOURCE: &str = concat!(
    "Feature: demo\n",
    "  Scenario: example\n",
    "    Given a valid step\n",
);

/// Rust source with duplicate step attributes on one function.
pub(crate) const MALFORMED_SOURCE: &str = concat!(
    "use rstest_bdd_macros::{given, when};\n",
    "\n",
    "#[given(\"duplicate\")]\n",
    "#[when(\"conflict\")]\n",
    "fn conflicting_step() {}\n",
    "\n",
    "#[given(\"a valid step\")]\n",
    "fn valid_step() {}\n",
);

/// Rust source with a single valid step definition.
pub(crate) const CORRECTED_SOURCE: &str = concat!(
    "use rstest_bdd_macros::given;\n",
    "\n",
    "#[given(\"a valid step\")]\n",
    "fn valid_step() {}\n",
);

/// Rust source that fails to parse as a syntax tree.
pub(crate) const PARSE_FAILURE_SOURCE: &str = "fn incomplete(";

/// Identifies the Rust document written and saved by a test.
#[derive(Clone, Copy)]
pub(crate) struct RustSaveTarget<'a> {
    pub(crate) path: &'a Path,
    pub(crate) uri: &'a Url,
}

/// Write a Rust source file to disk and notify the server of the save.
pub(crate) fn save_rust_source(
    state: &mut ServerState,
    target: RustSaveTarget<'_>,
    source: &str,
    failure_context: &'static str,
) {
    if let Err(error) = std::fs::write(target.path, source) {
        panic!("{failure_context}: {error}");
    }
    handle_did_save_text_document(state, did_save_params(target.uri.clone(), None));
}
