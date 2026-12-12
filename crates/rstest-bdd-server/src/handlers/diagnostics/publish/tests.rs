//! Snapshot and property tests for diagnostic publication payloads.

use proptest::prelude::*;
use rstest::{fixture, rstest};

use super::*;
use crate::{
    config::ServerConfig,
    handlers::{
        diagnostics::FeatureDiagnosticPublication,
        text_document::apply_feature_index_result,
    },
    indexing::FeatureIndexError,
    lsp::{DiagnosticSeverity, Position, Range},
    test_support::{ScenarioBuilder, SingleFilePairScenario},
};

const FEATURE_SOURCE: &str = concat!(
    "Feature: demo\n",
    "  Scenario: example\n",
    "    Given an implemented step\n",
    "    When an unimplemented step\n",
);

const RUST_SOURCE: &str = concat!(
    "use rstest_bdd_macros::{given, when};\n\n",
    "#[given(\"an implemented step\")]\n",
    "fn implemented(count: u32) {}\n\n",
    "#[when(\"an unused step\")]\n",
    "fn unused() {}\n",
);

/// Snapshot settings that normalize the temp-dir portion of file URIs.
///
/// The filter matches the URL-rendered form of the directory (for
/// example `/C:/Users/...` on Windows rather than `C:\Users\...`), as
/// that is what the `PublishDiagnosticsParams` debug output contains.
fn snapshot_settings(dir: &Path) -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    let Ok(dir_url) = Url::from_file_path(dir) else {
        panic!("temp dir should convert to a URL: {}", dir.display());
    };
    settings.add_filter(&regex::escape(dir_url.path()), "[TMP]");
    settings
}

/// A staged feature/Rust file pair whose indices are already populated.
///
/// Both payload snapshots publish from the same workspace; only the file
/// they target and the diagnostics they compute differ.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn publish_scenario() -> SingleFilePairScenario {
    ScenarioBuilder::new().with_single_file_pair(FEATURE_SOURCE, RUST_SOURCE)
}

/// Selects which staged file a payload case publishes.
type SelectPath = fn(&SingleFilePairScenario) -> &Path;
/// Diagnostic computation under test, in `prepare_publish`'s shape.
type ComputeDiagnostics = fn(&ServerState, &Path) -> Option<Vec<Diagnostic>>;

fn feature_file(scenario: &SingleFilePairScenario) -> &Path { &scenario.feature_path }

fn rust_file(scenario: &SingleFilePairScenario) -> &Path { &scenario.rust_path }

/// Pin the published payload for each file kind.
///
/// The cases share the staged workspace and the snapshot plumbing; they
/// differ only in the file they target and the diagnostics they compute.
#[rstest]
#[case::feature(
    feature_file as SelectPath,
    compute_feature_file_diagnostics as ComputeDiagnostics,
    "feature_publish_params"
)]
#[case::rust(
    rust_file as SelectPath,
    compute_rust_file_diagnostics_without_indexing_errors as ComputeDiagnostics,
    "rust_publish_params"
)]
fn publish_payload_is_pinned(
    publish_scenario: SingleFilePairScenario,
    #[case] select_path: SelectPath,
    #[case] compute: ComputeDiagnostics,
    #[case] snapshot: &str,
) {
    let params = prepare_publish(
        &publish_scenario.state,
        select_path(&publish_scenario),
        compute,
    );
    let params = params.expect("staged file publishes diagnostics");
    snapshot_settings(publish_scenario.dir.path()).bind(|| {
        insta::assert_debug_snapshot!(snapshot, params);
    });
}

#[test]
fn missing_feature_index_skips_publishing() {
    let state = crate::server::ServerState::new(ServerConfig::default());
    let params = prepare_publish(
        &state,
        Path::new("/no/such/file.feature"),
        compute_feature_file_diagnostics,
    );
    assert!(
        params.is_none(),
        "missing feature index must skip publishing"
    );
}

/// Capture the notifications a client-backed action emits.
///
/// A real `async_lsp` main loop supplies the `ClientSocket`; its outgoing
/// traffic is captured off an in-memory transport. A `window/logMessage`
/// sentinel proves the transport records real notifications and bounds the
/// receive window: any notification queued by `act` precedes the sentinel in
/// the capture.
async fn capture_client_notifications(
    state: &mut crate::server::ServerState,
    act: impl FnOnce(&mut crate::server::ServerState),
) -> String {
    use async_lsp::{MainLoop, router::Router};
    use tokio::io::AsyncReadExt;
    use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

    use crate::lsp::{LogMessageParams, MessageType, notification::LogMessage};

    let (mainloop, client) = MainLoop::new_server(|_client| Router::new(()));
    state.set_client(client.clone());
    act(state);

    if let Err(err) = client.notify::<LogMessage>(LogMessageParams {
        typ: MessageType::LOG,
        message: "sentinel".to_owned(),
    }) {
        panic!("sentinel notify failed: {err}");
    }

    // Drive the loop with EOF input and capture serialized output. The loop
    // terminates with an error on input EOF; that is the expected exit, and
    // it flushes any queued outgoing message first. `state`/`client` stay
    // alive across the await so the loop's outgoing channel stays open.
    let (writer, mut reader) = tokio::io::duplex(64 * 1024);
    let input = tokio::io::empty().compat();
    let _ = mainloop.run_buffered(input, writer.compat_write()).await;

    let mut captured = Vec::new();
    assert!(
        reader.read_to_end(&mut captured).await.is_ok(),
        "failed to read captured transport output"
    );
    String::from_utf8(captured).unwrap_or_else(|_| String::from("<invalid utf-8>"))
}

/// Client-backed proof that `publish_feature_diagnostics` skips the whole
/// boundary — reaching `ClientSocket::notify` for nothing — when the
/// feature has no index, without a mock that bypasses `notify`.
#[tokio::test]
async fn missing_feature_index_emits_no_notification_through_client() {
    let mut state = crate::server::ServerState::new(ServerConfig::default());
    let text = capture_client_notifications(&mut state, |state| {
        // No feature index for this path, so `publish_with` must return
        // before ever calling `client.notify`.
        publish_feature_diagnostics(state, Path::new("/no/such/absolute/file.feature"));
    })
    .await;

    assert!(
        text.contains("window/logMessage"),
        "the transport must capture the sentinel notification: {text}"
    );
    assert!(
        !text.contains("textDocument/publishDiagnostics"),
        "no publishDiagnostics may be emitted for an absent feature index: {text}"
    );
}

/// Assert that the staged feature fixture produces at least one diagnostic.
fn assert_staged_feature_yields_diagnostics(scenario: &SingleFilePairScenario) {
    let diagnostics = compute_feature_file_diagnostics(&scenario.state, &scenario.feature_path);
    assert!(
        diagnostics.is_some_and(|diagnostics| !diagnostics.is_empty()),
        "the staged feature must yield diagnostics before clearing"
    );
}

/// Clearing must publish an empty vector for the retained index's URI.
///
/// The retained index still produces diagnostics, so this fails if
/// `clear_feature_index_diagnostics` derives its payload from the index
/// instead of publishing an empty vector.
#[tokio::test]
async fn clear_feature_index_diagnostics_publishes_empty_for_retained_index() {
    let mut scenario = publish_scenario();
    assert_staged_feature_yields_diagnostics(&scenario);
    let path = scenario.feature_path.clone();

    let text = capture_client_notifications(&mut scenario.state, |state| {
        clear_feature_index_diagnostics(state, &path);
    })
    .await;

    assert!(
        text.contains("textDocument/publishDiagnostics"),
        "clearing must publish a diagnostics notification: {text}"
    );
    assert!(
        text.contains("test.feature"),
        "the notification must target the feature URI: {text}"
    );
    assert!(
        text.contains("\"diagnostics\":[]"),
        "clearing must publish an empty diagnostics vector: {text}"
    );
    assert!(
        scenario.state.feature_index(&path).is_some(),
        "clearing diagnostics must not remove the retained index"
    );
}

/// An oversized save must publish empty diagnostics and drop the stale index.
///
/// The cached index would yield diagnostics, so this fails when the
/// `SourceTooLarge` branch omits `clear_feature_index_diagnostics` or
/// `remove_feature_index`.
#[tokio::test]
async fn oversized_save_publishes_empty_diagnostics_and_drops_the_index() {
    let mut scenario = publish_scenario();
    assert_staged_feature_yields_diagnostics(&scenario);
    let path = scenario.feature_path.clone();

    let text = capture_client_notifications(&mut scenario.state, |state| {
        apply_feature_index_result(
            state,
            &path,
            Err(FeatureIndexError::SourceTooLarge {
                len: usize::MAX,
                max: usize::MAX - 1,
            }),
            FeatureDiagnosticPublication::Immediate,
        );
    })
    .await;

    assert!(
        text.contains("textDocument/publishDiagnostics"),
        "an oversized save must publish a diagnostics notification: {text}"
    );
    assert!(
        text.contains("test.feature"),
        "the notification must target the feature URI: {text}"
    );
    assert!(
        text.contains("\"diagnostics\":[]"),
        "an oversized save must publish an empty diagnostics vector: {text}"
    );
    assert!(
        scenario.state.feature_index(&path).is_none(),
        "an oversized save must drop the stale feature index"
    );
}

/// Strategy producing an arbitrary diagnostic vector (including empty).
fn diagnostics_strategy() -> impl Strategy<Value = Vec<Diagnostic>> {
    proptest::collection::vec(
        ("[a-zA-Z ]{1,30}", 0u32..500, 0u32..120).prop_map(|(message, line, col)| Diagnostic {
            range: Range::new(Position::new(line, col), Position::new(line, col + 1)),
            severity: Some(DiagnosticSeverity::WARNING),
            message,
            ..Diagnostic::default()
        }),
        0..8,
    )
}

proptest! {
    /// Publishing invariants: any computed vector (including empty) is
    /// published verbatim — same count, same order, same URI target.
    #[test]
    fn publish_params_preserve_computed_diagnostics(
        diagnostics in diagnostics_strategy(),
    ) {
        let state = crate::server::ServerState::new(ServerConfig::default());
        // `Url::from_file_path` requires a platform-absolute path, so a
        // hard-coded `/tmp/...` literal would fail on Windows.
        let path = std::env::temp_dir().join("publish-invariants.rs");
        let expected = diagnostics.clone();
        let params = prepare_publish(&state, &path, move |_, _| Some(diagnostics));
        let params = params.ok_or_else(|| {
            TestCaseError::fail("valid path must produce publish params")
        })?;
        prop_assert_eq!(&params.diagnostics, &expected);
        let expected_uri = Url::from_file_path(&path).expect("uri");
        prop_assert_eq!(params.uri, expected_uri);
    }
}
