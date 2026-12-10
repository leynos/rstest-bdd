//! Shared LSP smoke-test setup and assertions.

use super::*;

/// A feature file and its matching Rust step file, created inside a
/// temporary workspace directory.
pub(crate) struct TestFiles {
    pub(crate) feature_path: PathBuf,
    pub(crate) rust_path: PathBuf,
    pub(crate) feature_uri: rstest_bdd_server::lsp::Url,
    pub(crate) rust_uri: rstest_bdd_server::lsp::Url,
}

/// Create a minimal feature file and a matching Rust step file inside `dir`.
#[expect(
    clippy::expect_used,
    reason = "file-write failures are test-fatal I/O errors"
)]
pub(crate) fn create_test_files(dir: &Path) -> TestFiles {
    let feature_path = dir.join("test.feature");
    std::fs::write(
        &feature_path,
        concat!(
            "Feature: smoke\n",
            "  Scenario: basic\n",
            "    Given a user exists\n",
        ),
    )
    .expect("write feature");

    let rust_path = dir.join("steps.rs");
    std::fs::write(
        &rust_path,
        concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"a user exists\")]\n",
            "fn a_user_exists() {}\n",
        ),
    )
    .expect("write rust steps");

    let feature_uri =
        rstest_bdd_server::lsp::Url::from_file_path(&feature_path).expect("feature URI");
    let rust_uri = rstest_bdd_server::lsp::Url::from_file_path(&rust_path).expect("rust URI");

    TestFiles {
        feature_path,
        rust_path,
        feature_uri,
        rust_uri,
    }
}

/// Wait until indexing has published diagnostics for one saved document.
#[expect(
    clippy::expect_used,
    reason = "missing diagnostics notification is a test-fatal condition"
)]
fn wait_for_indexed_document(receiver: &MessageReceiver, expected_uri: &str) {
    receiver
        .recv_notification_matching(
            |msg| {
                msg.get("method").and_then(|m| m.as_str())
                    == Some("textDocument/publishDiagnostics")
                    && msg
                        .get("params")
                        .and_then(|p| p.get("uri"))
                        .and_then(|u| u.as_str())
                        == Some(expected_uri)
            },
            MAX_RECV_MESSAGES,
        )
        .expect("expected a publishDiagnostics notification after indexing");
}

/// Index the feature and Rust files in dependency order before navigation.
///
/// The feature diagnostic confirms that its step locations are available before
/// the Rust save builds the matching step registry entry. Each wait matches the
/// saved document URI, so unrelated diagnostics cannot satisfy the boundary.
pub(crate) fn index_and_wait(
    stdin: &mut ChildStdin,
    receiver: &MessageReceiver,
    files: &TestFiles,
) {
    did_save(stdin, &files.feature_path);
    wait_for_indexed_document(receiver, files.feature_uri.as_str());

    did_save(stdin, &files.rust_path);
    wait_for_indexed_document(receiver, files.rust_uri.as_str());
}

/// Assert that `def_response` contains a non-empty array of locations
/// whose first entry points to a feature file.
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "response validation uses .expect() and indexing for clarity"
)]
pub(crate) fn validate_definition_locations(def_response: &Value) {
    let result = &def_response["result"];
    assert!(
        result.is_array(),
        "expected array of locations, got: {result}"
    );

    let locations = result.as_array().expect("locations array");
    assert!(
        !locations.is_empty(),
        "expected at least one definition location"
    );

    let loc_uri = locations[0]["uri"].as_str().expect("location uri");
    assert!(
        loc_uri.ends_with("test.feature"),
        "location should point to feature file, got: {loc_uri}"
    );
}
