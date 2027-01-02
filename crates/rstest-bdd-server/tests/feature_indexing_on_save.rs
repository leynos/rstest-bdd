//! Behavioural test for `.feature` file indexing on save.

use std::path::Path;

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::{fixture, rstest};
use rstest_bdd_server::{
    config::ServerConfig,
    discovery::WorkspaceInfo,
    handlers::handle_did_save_text_document,
    indexing::{FeatureFileIndex, index_feature_source},
    lsp::{DidSaveTextDocumentParams, Position, Range, TextDocumentIdentifier, Url},
    server::ServerState,
};
use tempfile::TempDir;

#[path = "feature_indexing_on_save/replacement_ranges.rs"]
mod replacement_ranges;

/// Write `content` to `path` through a capability rooted at its parent directory.
fn write_capability_file(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "feature fixture path must have a parent directory",
        )
    })?;
    let root = Utf8Path::from_path(parent).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "feature fixture directory must be UTF-8",
        )
    })?;
    let capability = Dir::open_ambient_dir(root, ambient_authority())?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "feature fixture file name must be UTF-8",
            )
        })?;
    capability.write(name, content)
}

/// Save `path` after optionally writing `disk` bytes and supplying `text`.
fn save_feature(state: &mut ServerState, path: &Path, disk: Option<&[u8]>, text: Option<String>) {
    if let Some(content) = disk
        && let Err(error) = write_capability_file(path, content)
    {
        panic!("write feature file: {error}");
    }
    let Ok(uri) = Url::from_file_path(path) else {
        panic!("file URI");
    };
    handle_did_save_text_document(
        state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text,
        },
    );
}

/// One save whose target lies outside the workspace root.
struct OutsideWorkspaceSave<'a> {
    /// File name within the outside directory.
    name: &'a str,
    /// Optional bytes written to disk before the save notification.
    disk: Option<&'a [u8]>,
    /// Optional text supplied by the editor in the save notification.
    text: Option<String>,
    /// Whether the feature must be indexed after the save.
    expected_indexed: bool,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn workspace_root() -> TempDir {
    let Ok(workspace_root) = TempDir::new() else {
        panic!("create workspace root");
    };
    workspace_root
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn state_for_workspace(#[default(Path::new(""))] root: &Path) -> ServerState {
    let mut state = ServerState::new(ServerConfig::default());
    if let Err(error) = state.set_workspace_info(WorkspaceInfo {
        root: root.to_path_buf(),
        packages: Vec::new(),
    }) {
        panic!("configure workspace root: {error}");
    }
    state
}

#[rstest]
fn did_save_indexes_feature_files_and_caches_result(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("demo.feature");
    save_feature(
        &mut state_for_workspace,
        &path,
        Some(
            concat!(
                "Feature: demo\n",
                "  Scenario: s\n",
                "    Given a message\n",
                "      \"\"\"\n",
                "      hello\n",
                "      \"\"\"\n",
            )
            .as_bytes(),
        ),
        None,
    );

    let index = state_for_workspace
        .feature_index(&path)
        .expect("feature index cached");
    assert_eq!(index.steps.len(), 1);
    let step = index.steps.first().expect("expected indexed step");
    assert!(step.docstring.is_some());
}

#[rstest]
fn did_save_prefers_provided_text_over_filesystem_contents(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("precedence.feature");
    let disk_source = concat!(
        "Feature: disk copy\n",
        "  Scenario: s\n",
        "    Given disk step\n",
    );
    let supplied = concat!(
        "Feature: supplied copy\n",
        "  Scenario: s\n",
        "    Given supplied step\n",
    );
    write_capability_file(&path, disk_source.as_bytes()).expect("write disk feature");
    save_feature(
        &mut state_for_workspace,
        &path,
        None,
        Some(supplied.to_owned()),
    );

    let index = state_for_workspace
        .feature_index(&path)
        .expect("feature index cached");
    assert_eq!(
        index.source(),
        supplied,
        "an inside-workspace save must retain the supplied editor text, not the disk bytes"
    );
}

#[rstest]
fn did_save_normalizes_disk_feature_source(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("missing-newline.feature");
    save_feature(
        &mut state_for_workspace,
        &path,
        Some(b"Feature: demo\n  Scenario: s\n    Given a message"),
        None,
    );

    let index = state_for_workspace
        .feature_index(&path)
        .expect("feature index cached");
    assert!(
        index.source().ends_with('\n'),
        "the saved source must retain its trailing newline"
    );
}

#[rstest]
#[case::disk_backed_outside_workspace(OutsideWorkspaceSave {
    name: "outside.feature",
    disk: Some(concat!(
        "Feature: outside\n",
        "  Scenario: s\n",
        "    Given a message\n",
    )
    .as_bytes()),
    text: None,
    expected_indexed: false,
})]
#[case::supplied_text_outside_workspace(OutsideWorkspaceSave {
    name: "provided.feature",
    disk: None,
    text: Some(
        concat!(
            "Feature: provided\n",
            "  Scenario: s\n",
            "    Given a message\n",
        )
        .to_owned(),
    ),
    expected_indexed: true,
})]
fn did_save_outside_workspace_root_uses_only_supplied_text(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
    #[case] save: OutsideWorkspaceSave<'_>,
) {
    assert!(
        workspace_root.path().is_dir(),
        "workspace root fixture should create a directory"
    );
    let outside_workspace = TempDir::new().expect("outside workspace dir");
    let path = outside_workspace.path().join(save.name);
    save_feature(&mut state_for_workspace, &path, save.disk, save.text);
    let is_indexed = state_for_workspace.feature_index(&path).is_some();

    assert_eq!(
        is_indexed, save.expected_indexed,
        "only supplied editor text may index a feature outside the workspace root"
    );
}

#[rstest]
fn did_save_replacement_invalidates_spans_and_utf16_offsets_use_retained_revision(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("revision.feature");
    let original = concat!(
        "Feature: revision\r\n",
        "  Scenario: s\r\n",
        "    Given café \u{1f9ea} step\r\n",
        "      | a |\r\n",
    );
    let first = index_revision(&mut state_for_workspace, &path, original);
    let original_range = first_step_range(&first);
    assert_eq!(
        original_range.start,
        Position::new(2, 4),
        "the step starts after the four-space indent on line 2"
    );
    assert_eq!(
        original_range.end,
        Position::new(2, 22),
        "the emoji contributes two UTF-16 code units to the step range"
    );

    let revised = concat!(
        "Feature: revision\r\n",
        "  Scenario: longer name\r\n",
        "    Given a\r\n",
    );
    let replacement_range = apply_replacement(&mut state_for_workspace, &path, &first, revised);
    assert_eq!(
        replacement_range.start,
        Position::new(2, 4),
        "the replacement step starts at column 4 of its own line index"
    );
    assert_eq!(
        replacement_range.end,
        Position::new(2, 11),
        "the replacement step ends after the seven ASCII characters of `Given a`"
    );
    assert_ne!(
        replacement_range, original_range,
        "the old span must be invalidated by the replacement"
    );
}

/// Write a disk feature, save it, and return the indexed revision.
fn index_revision(state: &mut ServerState, path: &Path, source: &str) -> FeatureFileIndex {
    if let Err(error) = write_capability_file(path, source.as_bytes()) {
        panic!("write feature: {error}");
    }
    save_feature(state, path, None, None);
    let Some(index) = state.feature_index(path).cloned() else {
        panic!("first revision indexed");
    };
    index
}

/// Return the UTF-16 range of the first indexed step.
fn first_step_range(index: &FeatureFileIndex) -> Range {
    let Some(step) = index.steps.first() else {
        panic!("indexed step");
    };
    rstest_bdd_server::handlers::util::span_to_lsp_range(index.line_index(), step.span)
}

/// Replace the cached revision and return the replacement step's range.
fn apply_replacement(
    state: &mut ServerState,
    path: &Path,
    first: &FeatureFileIndex,
    revised: &str,
) -> Range {
    let Ok(revised_index) = index_feature_source(path.to_path_buf(), revised) else {
        panic!("revised feature indexes");
    };
    assert_eq!(
        state.feature_index(path).map(FeatureFileIndex::source),
        Some(first.source()),
        "the cache must retain the first revision until replaced"
    );
    state.upsert_feature_index(revised_index);
    let Some(second) = state.feature_index(path) else {
        panic!("replacement indexed");
    };
    assert_eq!(
        second.source(),
        revised,
        "the cache key must hold the replacement source"
    );
    first_step_range(second)
}

#[rstest]
fn did_save_oversized_owned_text_drops_stale_index(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("stale.feature");
    save_feature(
        &mut state_for_workspace,
        &path,
        None,
        Some("Feature: small\n  Scenario: s\n    Given a message\n".to_owned()),
    );
    assert!(
        state_for_workspace.feature_index(&path).is_some(),
        "the small revision must be cached"
    );
    let oversized = format!("Feature: large\n{}", "x".repeat(1024 * 1024 + 1));
    save_feature(&mut state_for_workspace, &path, None, Some(oversized));
    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "an oversized save must remove the stale feature index"
    );
}

#[rstest]
fn did_save_oversized_disk_feature_drops_stale_index(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("large-disk.feature");
    write_capability_file(
        &path,
        b"Feature: small\n  Scenario: s\n    Given a message\n",
    )
    .expect("write small disk feature");
    save_feature(&mut state_for_workspace, &path, None, None);
    assert!(
        state_for_workspace.feature_index(&path).is_some(),
        "the small disk revision must be cached before the oversized save"
    );

    let oversized = format!("Feature: large\n{}", "x".repeat(1024 * 1024 + 1));
    write_capability_file(&path, oversized.as_bytes()).expect("write oversized disk feature");
    save_feature(&mut state_for_workspace, &path, None, None);

    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "an oversized disk save must remove the stale feature index"
    );
}

#[rstest]
fn did_save_malformed_utf8_disk_feature_is_not_cached(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("malformed.feature");
    write_capability_file(&path, b"Feature: bad\n\xff").expect("write malformed feature");
    save_feature(&mut state_for_workspace, &path, None, None);
    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "malformed UTF-8 must not produce a retained feature index"
    );
}
