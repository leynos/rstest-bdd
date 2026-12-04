//! LSP smoke tests.

use super::*;

#[rstest]
#[expect(
    clippy::indexing_slicing,
    reason = "test assertions use JSON indexing for clear failure messages"
)]
fn smoke_initialize_and_shutdown(mut server: ServerHandle) {
    // Verify server capabilities
    let caps = &server.init_response["result"]["capabilities"];
    assert!(
        caps["definitionProvider"].as_bool().unwrap_or(false)
            || caps["definitionProvider"].is_object(),
        "expected definitionProvider capability"
    );
    assert!(
        caps["implementationProvider"].as_bool().unwrap_or(false)
            || caps["implementationProvider"].is_object(),
        "expected implementationProvider capability"
    );

    // Verify server info
    let info = &server.init_response["result"]["serverInfo"];
    assert_eq!(info["name"], "rstest-bdd-lsp");

    server.shutdown_and_exit(99);
}

#[rstest]
#[expect(
    clippy::indexing_slicing,
    reason = "test assertions use JSON indexing for clear failure messages"
)]
fn smoke_definition_request_returns_locations(mut server: ServerHandle) {
    let files = create_test_files(server.workspace_root());
    index_and_wait(&mut server.stdin, &server.receiver, &files);

    // Send definition request for the Rust step function
    // (line 3, 0-indexed).
    let def_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "textDocument/definition",
        "params": {
            "textDocument": { "uri": files.rust_uri.as_str() },
            "position": { "line": 3, "character": 0 }
        }
    });
    wire::send(&mut server.stdin, &def_request);

    let (def_response, _) = server.receiver.recv_response_for_id(2, MAX_RECV_MESSAGES);
    assert_eq!(def_response["id"], 2, "definition response id");
    validate_definition_locations(&def_response);

    server.shutdown_and_exit(99);
}

#[rstest]
#[expect(
    clippy::indexing_slicing,
    reason = "test assertions use .expect() and indexing for clear failure messages"
)]
fn smoke_diagnostics_published_for_unimplemented_step(mut server: ServerHandle) {
    // Write a feature file with a step that has no Rust implementation.
    let feature_path = server.workspace_root().join("unimpl.feature");
    std::fs::write(
        &feature_path,
        concat!(
            "Feature: unimplemented\n",
            "  Scenario: missing step\n",
            "    Given a step with no implementation\n",
        ),
    )
    .expect("write feature");

    // Index the feature file — this should trigger diagnostics.
    did_save(&mut server.stdin, &feature_path);

    // Read messages until we find a publishDiagnostics notification with
    // non-empty diagnostics.
    let diag_msg = server
        .receiver
        .recv_notification_matching(is_non_empty_diagnostics, MAX_RECV_MESSAGES)
        .expect("expected a publishDiagnostics notification for the unimplemented step");

    let diags = diag_msg["params"]["diagnostics"]
        .as_array()
        .expect("diagnostics array");
    assert!(
        !diags.is_empty(),
        "expected at least one diagnostic for unimplemented step"
    );

    // Check that the diagnostic message mentions the unimplemented step.
    let first_msg = diags[0]["message"].as_str().unwrap_or("");
    assert!(
        first_msg.contains("a step with no implementation")
            || first_msg.contains("No Rust implementation"),
        "diagnostic message should mention the unimplemented step, got: {first_msg}"
    );

    server.shutdown_and_exit(99);
}
