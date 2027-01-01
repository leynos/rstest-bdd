//! Behavioural test for `.feature` file indexing on save.

use std::path::Path;

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::{fixture, rstest};
use rstest_bdd_server::{
    config::ServerConfig,
    discovery::WorkspaceInfo,
    handlers::handle_did_save_text_document,
    lsp::{DidSaveTextDocumentParams, Position, TextDocumentIdentifier, Url},
    server::ServerState,
};
use tempfile::TempDir;

/// Write `content` into `dir` through a capability rooted at the temp directory.
fn write_capability_file(dir: &TempDir, name: &str, content: &[u8]) -> std::io::Result<()> {
    let root = Utf8Path::from_path(dir.path()).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "temporary directory path must be UTF-8",
        )
    })?;
    let capability = Dir::open_ambient_dir(root, ambient_authority())?;
    capability.write(name, content)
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
    std::fs::write(
        &path,
        concat!(
            "Feature: demo\n",
            "  Scenario: s\n",
            "    Given a message\n",
            "      \"\"\"\n",
            "      hello\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature file");

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: None,
    };

    handle_did_save_text_document(&mut state_for_workspace, params);

    let index = state_for_workspace
        .feature_index(&path)
        .expect("feature index cached");
    assert_eq!(index.steps.len(), 1);
    let step = index.steps.first().expect("expected indexed step");
    assert!(step.docstring.is_some());
}

#[rstest]
fn did_save_normalizes_disk_feature_source(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("missing-newline.feature");
    std::fs::write(&path, "Feature: demo\n  Scenario: s\n    Given a message")
        .expect("write feature file");
    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: None,
    };

    handle_did_save_text_document(&mut state_for_workspace, params);

    let index = state_for_workspace
        .feature_index(&path)
        .expect("feature index cached");
    assert!(
        index.source().ends_with('\n'),
        "the saved source must retain its trailing newline"
    );
}

#[rstest]
fn did_save_rejects_feature_files_outside_workspace_root(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    assert!(
        workspace_root.path().is_dir(),
        "workspace root fixture should create a directory"
    );
    let outside_workspace = TempDir::new().expect("outside workspace dir");
    let path = outside_workspace.path().join("outside.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: outside\n",
            "  Scenario: s\n",
            "    Given a message\n",
        ),
    )
    .expect("write feature file");

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: None,
    };

    handle_did_save_text_document(&mut state_for_workspace, params);

    assert!(state_for_workspace.feature_index(&path).is_none());
}

#[rstest]
fn did_save_with_text_indexes_paths_outside_workspace_root(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    assert!(
        workspace_root.path().is_dir(),
        "workspace root fixture should create a directory"
    );
    let outside_workspace = TempDir::new().expect("outside workspace dir");
    let path = outside_workspace.path().join("provided.feature");
    let source = concat!(
        "Feature: provided\n",
        "  Scenario: s\n",
        "    Given a message\n",
    )
    .to_owned();

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: Some(source),
    };

    handle_did_save_text_document(&mut state_for_workspace, params);

    assert!(state_for_workspace.feature_index(&path).is_some());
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
    write_capability_file(&workspace_root, "revision.feature", original.as_bytes())
        .expect("write initial feature");
    let uri = Url::from_file_path(&path).expect("file URI");
    handle_did_save_text_document(
        &mut state_for_workspace,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            text: None,
        },
    );
    let first = state_for_workspace
        .feature_index(&path)
        .expect("first revision indexed");
    let first_step = first.steps.first().expect("first revision step");
    let original_range =
        rstest_bdd_server::handlers::util::span_to_lsp_range(first.line_index(), first_step.span);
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
    let revised_index = rstest_bdd_server::indexing::index_feature_source(path.clone(), revised)
        .expect("revised feature indexes");
    assert_eq!(
        state_for_workspace
            .feature_index(&path)
            .map(rstest_bdd_server::indexing::FeatureFileIndex::source),
        Some(first.source()),
        "the cache must retain the first revision until replaced"
    );
    state_for_workspace.upsert_feature_index(revised_index);
    let second = state_for_workspace
        .feature_index(&path)
        .expect("replacement indexed");
    assert_eq!(
        second.source(),
        revised,
        "the cache key must hold the replacement source"
    );
    let second_step = second.steps.first().expect("replacement step");
    let replacement_range =
        rstest_bdd_server::handlers::util::span_to_lsp_range(second.line_index(), second_step.span);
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

#[rstest]
fn did_save_oversized_owned_text_drops_stale_index(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("stale.feature");
    let uri = Url::from_file_path(&path).expect("file URI");
    let small = "Feature: small\n  Scenario: s\n    Given a message\n".to_owned();
    handle_did_save_text_document(
        &mut state_for_workspace,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            text: Some(small),
        },
    );
    assert!(
        state_for_workspace.feature_index(&path).is_some(),
        "the small revision must be cached"
    );
    let oversized = format!("Feature: large\n{}", "x".repeat(1024 * 1024 + 1));
    handle_did_save_text_document(
        &mut state_for_workspace,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: Some(oversized),
        },
    );
    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "an oversized save must remove the stale feature index"
    );
}

#[rstest]
fn did_save_malformed_utf8_disk_feature_is_not_cached(
    workspace_root: TempDir,
    #[with(workspace_root.path())] mut state_for_workspace: ServerState,
) {
    let path = workspace_root.path().join("malformed.feature");
    write_capability_file(&workspace_root, "malformed.feature", b"Feature: bad\n\xff")
        .expect("write malformed feature");
    let uri = Url::from_file_path(&path).expect("file URI");
    handle_did_save_text_document(
        &mut state_for_workspace,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: None,
        },
    );
    assert!(
        state_for_workspace.feature_index(&path).is_none(),
        "malformed UTF-8 must not produce a retained feature index"
    );
}
