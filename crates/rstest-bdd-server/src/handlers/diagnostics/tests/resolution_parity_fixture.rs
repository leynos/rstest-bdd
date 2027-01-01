//! Shared workspace fixture for the resolution parity tests.
//!
//! The fixture writes and indexes one temporary workspace with overlapping
//! literal, typed, table and docstring definitions in two libraries plus the
//! global library, and exposes the paths and phrase constants the tests drive.

use rstest::fixture;

use super::*;
use crate::{
    indexing::CompiledStepDefinition,
    test_support::{index_file, write_workspace_file},
};

/// Error type returned by the shared parity fixture.
pub(super) type FixtureResult<T> = Result<T, Box<dyn std::error::Error>>;

/// Shared literal defined in both fixture libraries.
pub(super) const TIE_STEP: &str = "shared resolution literal";
/// Step uniquely owned by the global literal definition.
pub(super) const EXACT_STEP: &str = "resolution exact";
/// Step uniquely owned by the typed definition.
pub(super) const TYPED_STEP: &str = "resolution 1 value";
/// Step with no matching definition.
pub(super) const MISSING_STEP: &str = "nothing resolves here";
/// Step whose more specific typed definition expects a table.
pub(super) const TABLE_STEP: &str = "resolution table payload";
/// Step whose more specific typed definition expects a docstring.
pub(super) const DOCSTRING_STEP: &str = "resolution attachment payload";
/// Step whose winning typed definition expects no docstring.
pub(super) const MISMATCH_STEP: &str = "resolution mismatch payload";

/// Second feature in the same workspace whose binding selects only the
/// filesystem library.
pub(super) const FILESYSTEM_FEATURE: &str = concat!(
    "Feature: filesystem-only fixture\n",
    "  Scenario: exact wins\n",
    "    Given resolution exact\n",
    "  Scenario: shared literal resolves\n",
    "    Given shared resolution literal\n",
);

/// Rust source for the filesystem-only binding.
const FILESYSTEM_BINDING: &str = concat!(
    "#[scenario(\n",
    "    path = \"filesystem_only.feature\",\n",
    "    libraries = [resolution_filesystem]\n",
    ")]\n",
    "fn bind_filesystem() {}\n",
);

/// Feature text exercised by the diagnostics fixture.
const FEATURE: &str = concat!(
    "Feature: resolution fixture\n",
    "  Scenario: exact wins\n",
    "    Given resolution exact\n",
    "  Scenario: typed wins\n",
    "    Given resolution 1 value\n",
    "  Scenario: cross library tie\n",
    "    Given shared resolution literal\n",
    "  Scenario: attachment winner table\n",
    "    Given resolution table payload\n",
    "      | col |\n",
    "      | val |\n",
    "  Scenario: attachment winner docstring\n",
    "    Given resolution attachment payload\n",
    "      \"\"\"\n",
    "      payload\n",
    "      \"\"\"\n",
    "  Scenario: attachment mismatch\n",
    "    Given resolution mismatch payload\n",
    "      \"\"\"\n",
    "      should not be accepted\n",
    "      \"\"\"\n",
    "  Scenario: miss\n",
    "    Given nothing resolves here\n",
);

/// Rust source indexed by the language-server half.
///
/// Definitions are written in the reverse registration order of the runtime
/// half, and the scenario scope lists the filesystem library first. Both
/// generic definitions declare a docstring parameter so the attachment
/// diagnostic distinguishes a generic pattern winning from the exact literal
/// or typed pattern that must outrank it.
const RUST_SOURCE: &str = concat!(
    "#[given(\"resolution {item}\")]\n",
    "fn global_generic(_item: String, docstring: String) {}\n",
    "#[given(\"shared resolution literal\")]\n",
    "fn global_literal() {}\n",
    "#[step_library]\n",
    "mod resolution_filesystem {\n",
    "    #[given(\"resolution {n:u32} value\")]\n",
    "    fn filesystem_typed(_n: u32) {}\n",
    "    #[given(\"resolution {item}\")]\n",
    "    fn filesystem_generic(_item: String, docstring: String) {}\n",
    "    #[given(\"shared resolution literal\")]\n",
    "    fn filesystem_literal() {}\n",
    "    #[given(\"resolution exact\")]\n",
    "    fn filesystem_exact() {}\n",
    "    #[given(\"resolution table {value}\")]\n",
    "    fn filesystem_table_generic(_value: String) {}\n",
    "    #[given(\"resolution table {value:special}\")]\n",
    "    fn filesystem_table_typed(_value: String, datatable: DataTable) {}\n",
    "    #[given(\"resolution attachment {value}\")]\n",
    "    fn filesystem_attachment_generic(_value: String) {}\n",
    "    #[given(\"resolution attachment {value:special}\")]\n",
    "    fn filesystem_attachment_typed(_value: String, docstring: String) {}\n",
    "    #[given(\"resolution mismatch {value}\")]\n",
    "    fn filesystem_mismatch_generic(_value: String, docstring: String) {}\n",
    "    #[given(\"resolution mismatch {value:special}\")]\n",
    "    fn filesystem_mismatch_typed(_value: String) {}\n",
    "}\n",
    "#[step_library]\n",
    "mod resolution_accounts {\n",
    "    #[given(\"shared resolution literal\")]\n",
    "    fn account_literal() {}\n",
    "}\n",
    "#[scenario(\n",
    "    path = \"resolution.feature\",\n",
    "    libraries = [resolution_filesystem, resolution_accounts]\n",
    ")]\n",
    "fn bind() {}\n",
);

/// Rust source for the global-only tie: two same-spelling global definitions
/// are an initialization error at runtime but still navigable in the editor.
const GLOBAL_TIE_SOURCE: &str = concat!(
    "#[given(\"global tie phrase\")]\n",
    "fn global_first() {}\n",
    "#[given(\"global tie phrase\")]\n",
    "fn global_second() {}\n",
);

/// Feature exercising the global-only tie.
const GLOBAL_TIE_FEATURE: &str = concat!(
    "Feature: global tie fixture\n",
    "  Scenario: tied global definitions\n",
    "    Given global tie phrase\n",
);

/// Shared outcome vocabulary for both layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Unique winner identified by `library:pattern`.
    Unique(String),
    /// Every tied candidate identity in the order the layer reports them.
    Tied(Vec<String>),
    /// No candidate matched.
    Missing,
}

/// Indexed workspace shared by the resolution parity tests.
pub(super) struct IndexedFixture {
    /// Temporary workspace retained for the fixture lifetime.
    #[expect(dead_code, reason = "the directory is dropped when the fixture is")]
    pub(super) dir: tempfile::TempDir,
    /// Server state with every fixture file indexed.
    pub(super) state: ServerState,
    /// Feature exercised by the diagnostics fixture.
    pub(super) feature_path: std::path::PathBuf,
    /// Feature exercised by the filesystem-only binding.
    pub(super) filesystem_feature: std::path::PathBuf,
    /// Rust source indexed for the diagnostics fixture.
    pub(super) rust_path: std::path::PathBuf,
    /// Feature exercising the global-only tie.
    pub(super) global_tie_feature: std::path::PathBuf,
    /// Rust source for the global-only tie.
    pub(super) global_tie_rust: std::path::PathBuf,
}

/// Index the fixture workspace and return its state.
#[fixture]
pub(super) fn indexed_fixture() -> FixtureResult<IndexedFixture> {
    let dir = tempfile::TempDir::new()?;
    let feature_path = write_workspace_file(&dir, "resolution.feature", FEATURE);
    let filesystem_feature =
        write_workspace_file(&dir, "filesystem_only.feature", FILESYSTEM_FEATURE);
    let rust_path = write_workspace_file(&dir, "resolution.rs", RUST_SOURCE);
    let binding_path = write_workspace_file(&dir, "filesystem_binding.rs", FILESYSTEM_BINDING);
    let global_tie_feature = write_workspace_file(&dir, "global_tie.feature", GLOBAL_TIE_FEATURE);
    let global_tie_rust = write_workspace_file(&dir, "global_tie.rs", GLOBAL_TIE_SOURCE);
    let mut state = ServerState::new(crate::config::ServerConfig::default());
    state.set_workspace_info(crate::discovery::WorkspaceInfo {
        root: dir.path().to_path_buf(),
        packages: Vec::new(),
    })?;
    index_file(&mut state, &feature_path);
    index_file(&mut state, &filesystem_feature);
    index_file(&mut state, &rust_path);
    index_file(&mut state, &binding_path);
    index_file(&mut state, &global_tie_feature);
    index_file(&mut state, &global_tie_rust);
    Ok(IndexedFixture {
        dir,
        state,
        feature_path,
        filesystem_feature,
        rust_path,
        global_tie_feature,
        global_tie_rust,
    })
}

/// Identify a server candidate by library and pattern text.
pub(super) fn server_identity(candidate: &CompiledStepDefinition) -> String {
    format!("{}:{}", candidate.library, candidate.pattern)
}

/// Parse the comma-separated definitions of an ambiguous-step diagnostic.
pub(super) fn tied_definitions_from_message(message: &str) -> Vec<String> {
    message
        .split(", ")
        .map(|entry| {
            let Some((_, rest)) = entry.split_once('`') else {
                panic!("ambiguous diagnostic entry must quote a pattern: {entry:?}");
            };
            let Some((pattern, _)) = rest.split_once('`') else {
                panic!("ambiguous diagnostic entry must close its pattern quote: {entry:?}");
            };
            let library = if entry.contains("resolution_filesystem") {
                "resolution_filesystem"
            } else if entry.contains("resolution_accounts") {
                "resolution_accounts"
            } else {
                "rstest_bdd::global"
            };
            format!("{library}:{pattern}")
        })
        .collect()
}
