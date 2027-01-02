//! Regression coverage for did-save work deferred during workspace preparation.

use rstest_bdd_server::lsp::{DidSaveTextDocumentParams, TextDocumentIdentifier, Url};

use super::{
    super::{WorkspaceReadyEvent, handle_workspace_ready, prepare_workspace},
    cargo_workspace,
};
use crate::{
    config::ServerConfig,
    handlers::handle_did_save_text_document,
    server::ServerState,
    test_support::write_workspace_file,
};

#[test]
fn workspace_ready_replays_a_deferred_disk_backed_feature_save() {
    let workspace = cargo_workspace().expect("create Cargo workspace");
    let feature_path = workspace.path().join("deferred.feature");
    std::fs::write(&feature_path, "Feature: deferred save\n").expect("write feature file");
    let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
    let mut state = ServerState::new(ServerConfig::default());
    let workspace_initialization_id = state.begin_workspace_initialization(Vec::new(), true);

    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: feature_uri },
            text: None,
        },
    );

    assert_eq!(
        state.workspace_lifecycle().deferred_count(),
        1,
        "initialization must queue the supplied save while the workspace prepares"
    );
    assert!(
        state.feature_index(&feature_path).is_none(),
        "no feature index may be installed before the deferred save is replayed"
    );

    handle_workspace_ready(
        &mut state,
        WorkspaceReadyEvent {
            preparation: prepare_workspace(workspace.path()),
            initialization_id: workspace_initialization_id,
        },
    );

    assert_eq!(
        state.workspace_lifecycle().deferred_count(),
        0,
        "replaying the deferred save must retire the queued notification"
    );
    assert!(
        state.feature_index(&feature_path).is_some(),
        "the deferred disk-backed save must install a feature index"
    );
}

#[test]
fn workspace_ready_replays_deferred_supplied_feature_text_without_disk_read() {
    let workspace = cargo_workspace().expect("create Cargo workspace");
    // The supplied text names a path that was never written, so a replay that
    // reread the file would fail instead of indexing the editor text.
    let feature_path = workspace.path().join("unsaved.feature");
    let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
    let supplied = concat!(
        "Feature: supplied\n",
        "  Scenario: s\n",
        "    Given editor text\n",
    )
    .to_owned();
    let mut state = ServerState::new(ServerConfig::default());
    let workspace_initialization_id = state.begin_workspace_initialization(Vec::new(), true);

    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: feature_uri },
            text: Some(supplied.clone()),
        },
    );

    assert_eq!(
        state.workspace_lifecycle().deferred_count(),
        1,
        "initialization must queue the supplied save while the workspace prepares"
    );
    assert!(
        state.feature_index(&feature_path).is_none(),
        "no feature index may be installed before the deferred save is replayed"
    );

    handle_workspace_ready(
        &mut state,
        WorkspaceReadyEvent {
            preparation: prepare_workspace(workspace.path()),
            initialization_id: workspace_initialization_id,
        },
    );

    assert_eq!(
        state.workspace_lifecycle().deferred_count(),
        0,
        "replaying the deferred save must retire the queued notification"
    );
    let index = state
        .feature_index(&feature_path)
        .expect("the supplied editor text must be indexed without a disk read");
    assert_eq!(
        index.source(),
        supplied,
        "the retained revision must be the supplied editor text, normalized"
    );
    assert_eq!(index.steps.len(), 1, "the supplied step must be indexed");
}

#[test]
fn workspace_ready_replays_deferred_supplied_text_over_disk_contents() {
    let workspace = cargo_workspace().expect("create Cargo workspace");
    let disk_source = concat!(
        "Feature: disk\n",
        "  Scenario: s\n",
        "    Given disk step\n",
    );
    let feature_path = write_workspace_file(&workspace, "precedence.feature", disk_source);
    let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
    let supplied = concat!(
        "Feature: supplied\n",
        "  Scenario: s\n",
        "    Given editor step\n",
    )
    .to_owned();
    let mut state = ServerState::new(ServerConfig::default());
    let workspace_initialization_id = state.begin_workspace_initialization(Vec::new(), true);

    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: feature_uri },
            text: Some(supplied.clone()),
        },
    );

    assert_eq!(
        state.workspace_lifecycle().deferred_count(),
        1,
        "initialization must queue the supplied save while the workspace prepares"
    );
    assert!(
        state.feature_index(&feature_path).is_none(),
        "no feature index may be installed before the deferred save is replayed"
    );

    handle_workspace_ready(
        &mut state,
        WorkspaceReadyEvent {
            preparation: prepare_workspace(workspace.path()),
            initialization_id: workspace_initialization_id,
        },
    );

    let index = state
        .feature_index(&feature_path)
        .expect("the deferred save must index the supplied editor text");
    assert_eq!(
        index.source(),
        supplied,
        "the retained revision must be the supplied text, not the differing disk bytes"
    );
}
