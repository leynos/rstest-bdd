//! Rust save-indexing and diagnostic recovery tests.

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;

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

#[test]
fn did_save_indexes_rust_step_files_and_caches_result() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("steps.rs");
    write_capability_file(
        &dir,
        "steps.rs",
        concat!(
            "use rstest_bdd_macros::{given, when};\n",
            "\n",
            "#[given(\"a message\")]\n",
            "fn a_message() {}\n",
            "\n",
            "#[when]\n",
            "fn I_do_the_thing() {}\n",
        )
        .as_bytes(),
    )
    .expect("write rust source file");

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: None,
    };

    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(&mut state, params);

    let index = state
        .rust_step_index(&path)
        .expect("rust step index cached");
    assert_eq!(index.step_definitions.len(), 2);
    let inferred = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "I_do_the_thing")
        .expect("expected inferred step");
    assert!(inferred.pattern_inferred);
    assert_eq!(inferred.pattern, "I do the thing");
}

#[test]
fn did_save_prefers_provided_text_over_filesystem_contents() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("steps.rs");
    write_capability_file(
        &dir,
        "steps.rs",
        concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"disk pattern\")]\n",
            "fn a_message() {}\n",
        )
        .as_bytes(),
    )
    .expect("write rust source file");

    let provided_text = concat!(
        "use rstest_bdd_macros::{given, when};\n",
        "\n",
        "#[given(\"provided pattern\")]\n",
        "fn a_message() {}\n",
        "\n",
        "#[when]\n",
        "fn I_do_the_thing() {}\n",
    )
    .to_owned();

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: Some(provided_text),
    };

    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(&mut state, params);

    let index = state
        .rust_step_index(&path)
        .expect("rust step index cached");
    assert_eq!(index.step_definitions.len(), 2);
    let a_message = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "a_message")
        .expect("expected a_message step");
    assert_eq!(a_message.pattern, "provided pattern");
}

#[test]
fn did_save_removes_stale_rust_index_after_oversized_source() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("steps.rs");
    let uri = Url::from_file_path(&path).expect("file URI");
    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            text: Some("#[given(\"a message\")]\nfn a_message() {}\n".to_owned()),
        },
    );
    assert!(
        state.rust_step_index(&path).is_some(),
        "the small Rust source must be cached"
    );
    let oversized = format!(
        "#[given(\"a message\")]\nfn a_message() {{}}\n// {}\n",
        "x".repeat(2 * 1024 * 1024)
    );
    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: Some(oversized),
        },
    );
    assert!(
        state.rust_step_index(&path).is_none(),
        "an oversized Rust save must drop the stale step index"
    );
}

#[test]
fn did_save_removes_stale_rust_index_after_invalid_utf8_disk_source() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("steps.rs");
    write_capability_file(
        &dir,
        "steps.rs",
        b"#[given(\"a message\")]\nfn a_message() {}\n",
    )
    .expect("write valid Rust source");
    let uri = Url::from_file_path(&path).expect("file URI");
    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            text: None,
        },
    );
    assert!(
        state.rust_step_index(&path).is_some(),
        "the valid disk source must be cached"
    );
    write_capability_file(&dir, "steps.rs", b"\xff\xfe").expect("write malformed Rust source");
    handle_did_save_text_document(
        &mut state,
        DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: None,
        },
    );
    assert!(
        state.rust_step_index(&path).is_none(),
        "malformed UTF-8 must invalidate the stale Rust index"
    );
}

#[test]
fn did_save_retains_valid_steps_after_recoverable_attribute_diagnostic() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("steps.rs");
    let source = concat!(
        "use rstest_bdd_macros::{given, when};\n",
        "\n",
        "#[given(\"first\")]\n",
        "#[when(\"second\")]\n",
        "fn conflicting_step() {}\n",
        "\n",
        "#[given(\"valid\")]\n",
        "fn valid_step() {}\n",
    );

    let uri = Url::from_file_path(&path).expect("file URI");
    let params = DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: Some(source.to_owned()),
    };

    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(&mut state, params);

    let index = state
        .rust_step_index(&path)
        .expect("valid definitions should remain cached");
    assert_eq!(index.step_definitions.len(), 1);
    let step = index
        .step_definitions
        .first()
        .expect("one valid definition");
    assert_eq!(step.function.name, "valid_step");
}

#[tokio::test]
async fn did_save_clears_recoverable_index_diagnostics_after_success_and_parse_failure() {
    use async_lsp::{MainLoop, router::Router};
    use tokio::io::AsyncReadExt;
    use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

    let dir = TempDir::new().expect("temp dir");
    let feature_path = dir.path().join("scenario.feature");
    let rust_path = dir.path().join("steps.rs");
    let feature_uri = Url::from_file_path(&feature_path).expect("feature URI");
    let rust_uri = Url::from_file_path(&rust_path).expect("Rust URI");
    let rust_save_target = RustSaveTarget {
        path: &rust_path,
        uri: &rust_uri,
    };

    let (mainloop, client) = MainLoop::new_server(|_client| Router::new(()));
    let mut state = ServerState::new(ServerConfig::default());
    handle_did_save_text_document(
        &mut state,
        did_save_params(feature_uri, Some(FEATURE_SOURCE)),
    );
    state.set_client(client);

    save_rust_source(
        &mut state,
        rust_save_target,
        MALFORMED_SOURCE,
        "write recoverable diagnostic source",
    );
    save_rust_source(
        &mut state,
        rust_save_target,
        CORRECTED_SOURCE,
        "write corrected source",
    );
    save_rust_source(
        &mut state,
        rust_save_target,
        MALFORMED_SOURCE,
        "rewrite recoverable diagnostic source",
    );
    save_rust_source(
        &mut state,
        rust_save_target,
        PARSE_FAILURE_SOURCE,
        "write parse failure source",
    );

    let (writer, mut reader) = tokio::io::duplex(64 * 1024);
    let _ = mainloop
        .run_buffered(tokio::io::empty().compat(), writer.compat_write())
        .await;

    let mut captured = Vec::new();
    assert!(
        reader.read_to_end(&mut captured).await.is_ok(),
        "read captured LSP notifications"
    );
    assert_recoverable_diagnostics_are_cleared(&rust_diagnostics_for_uri(&captured, &rust_uri));
}
