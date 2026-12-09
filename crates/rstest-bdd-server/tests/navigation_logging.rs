//! Trace-capture tests for navigation handler logging.
//!
//! Moving the navigation guards into `handlers::navigation` must not change the
//! `tracing` targets that target-specific subscribers filter on. An unindexed
//! feature file must also keep reporting only its missing index rather than an
//! additional cursor miss.

use std::{
    io,
    sync::{Arc, Mutex},
};

use rstest_bdd_server::{
    handlers::{handle_definition, handle_implementation},
    lsp::{
        GotoDefinitionParams,
        PartialResultParams,
        Position,
        TextDocumentIdentifier,
        TextDocumentPositionParams,
        Url,
        WorkDoneProgressParams,
    },
    server::ServerState,
    test_support::{ScenarioBuilder, TestScenario, write_workspace_file},
};
use tracing_subscriber::fmt::writer::MakeWriter;

/// Tracing target the definition handler's guard and miss events must carry.
const DEFINITION_TARGET: &str = "rstest_bdd_server::handlers::definition:";

/// Tracing target the implementation handler's guard and miss events must
/// carry.
const IMPLEMENTATION_TARGET: &str = "rstest_bdd_server::handlers::implementation:";

/// Tracing target the shared template must not impose on caller events.
const NAVIGATION_TARGET: &str = "rstest_bdd_server::handlers::navigation:";

/// Collects everything a `tracing` subscriber writes for one request.
#[derive(Clone, Default)]
struct LogSink {
    /// Bytes written by every writer handed out for this sink.
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl LogSink {
    /// Return everything captured so far as lossy UTF-8.
    fn captured(&self) -> String {
        let bytes = self
            .buffer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// One write handle onto a [`LogSink`].
struct SinkWriter {
    /// Shared buffer the enclosing sink reads.
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl io::Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buffer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

impl<'a> MakeWriter<'a> for LogSink {
    type Writer = SinkWriter;

    fn make_writer(&'a self) -> Self::Writer {
        SinkWriter {
            buffer: Arc::clone(&self.buffer),
        }
    }
}

/// Run `body` with every debug event captured into `sink`.
fn with_captured_debug<T>(sink: &LogSink, body: impl FnOnce() -> T) -> T {
    // The target is explicit so the assertions can compare the exact module
    // path a target-specific subscriber filters on.
    let subscriber = tracing_subscriber::fmt()
        .with_writer(sink.clone())
        .with_ansi(false)
        .without_time()
        .with_target(true)
        .with_max_level(tracing::Level::DEBUG)
        .finish();
    tracing::subscriber::with_default(subscriber, body)
}

/// Build the LSP parameters shared by definition and implementation requests.
///
/// The two parameter types are aliases of one `lsp-types` struct in the
/// version `async-lsp` resolves, so one constructor serves both handlers.
fn goto_params(uri: Url, position: Position) -> GotoDefinitionParams {
    GotoDefinitionParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri },
            position,
        },
        work_done_progress_params: WorkDoneProgressParams::default(),
        partial_result_params: PartialResultParams::default(),
    }
}

/// Convert a path into the file URI the handlers accept.
fn file_uri(path: &std::path::Path) -> Url {
    let Ok(uri) = Url::from_file_path(path) else {
        panic!("test path is not a file URI: {}", path.display());
    };
    uri
}

/// Assert a captured log carries `expected`, with the capture on failure.
fn assert_logged(captured: &str, expected: &str) {
    assert!(
        captured.contains(expected),
        "captured log must contain {expected:?}, captured: {captured}"
    );
}

/// Assert a captured log does not carry `unexpected`, with the capture shown.
fn assert_not_logged(captured: &str, unexpected: &str) {
    assert!(
        !captured.contains(unexpected),
        "captured log must not contain {unexpected:?}, captured: {captured}"
    );
}

/// Build a scenario whose feature and Rust files are both indexed.
fn indexed_pair() -> rstest_bdd_server::test_support::SingleFilePairScenario {
    ScenarioBuilder::new().with_single_file_pair(
        "Feature: demo\n  Scenario: s\n    Given a step\n",
        concat!("#[given(\"a step\")]\n", "fn a_step() {}\n"),
    )
}

/// Parse a URI the guard tests can pass to a handler.
fn parsed_uri(text: &str) -> Url {
    let Ok(uri) = Url::parse(text) else {
        panic!("test URI must parse: {text}");
    };
    uri
}

/// Invoke the definition handler and return its debug capture.
fn definition_log(state: &ServerState, uri: Url, position: Position) -> String {
    let sink = LogSink::default();
    with_captured_debug(&sink, || {
        let response = match handle_definition(state, &goto_params(uri, position)) {
            Ok(response) => response,
            Err(error) => panic!("definition query failed: {error:?}"),
        };
        assert!(
            response.is_none(),
            "the definition handler must not navigate: {response:?}"
        );
    });
    sink.captured()
}

/// Invoke the implementation handler and return its debug capture.
fn implementation_log(state: &ServerState, uri: Url, position: Position) -> String {
    let sink = LogSink::default();
    with_captured_debug(&sink, || {
        let response = match handle_implementation(state, &goto_params(uri, position)) {
            Ok(response) => response,
            Err(error) => panic!("implementation query failed: {error:?}"),
        };
        assert!(
            response.is_none(),
            "the implementation handler must not navigate: {response:?}"
        );
    });
    sink.captured()
}

/// Assert the implementation log carries `expected` and not `unexpected`.
fn assert_implementation_log(captured: &str, expected: &str, unexpected: &str) {
    assert_logged(captured, IMPLEMENTATION_TARGET);
    assert_logged(captured, expected);
    assert_not_logged(captured, unexpected);
    assert_not_logged(captured, NAVIGATION_TARGET);
}

#[test]
fn definition_guard_and_cursor_miss_keep_the_definition_target() {
    let scenario = indexed_pair();
    // Line 2 is past the only step, so the lookup misses.
    let miss = definition_log(
        &scenario.state,
        file_uri(&scenario.rust_path),
        Position::new(2, 0),
    );
    assert_logged(&miss, DEFINITION_TARGET);
    assert_logged(&miss, "no step definition at cursor position");
    assert_not_logged(&miss, NAVIGATION_TARGET);

    // A feature file is not a Rust source, so the extension guard fires.
    let guard = definition_log(
        &scenario.state,
        file_uri(&scenario.feature_path),
        Position::new(0, 0),
    );
    assert_logged(&guard, DEFINITION_TARGET);
    assert_logged(&guard, "ignoring definition request for non-Rust file");
    assert_not_logged(&guard, NAVIGATION_TARGET);
}

#[test]
fn non_file_uris_use_each_handler_target() {
    let scenario = ScenarioBuilder::new().build();
    let uri = parsed_uri("untitled:probe");

    let definition = definition_log(&scenario.state, uri.clone(), Position::new(0, 0));
    assert_logged(&definition, DEFINITION_TARGET);
    assert_logged(&definition, "ignoring definition request for non-file URI");
    assert_not_logged(&definition, NAVIGATION_TARGET);

    let implementation = implementation_log(&scenario.state, uri, Position::new(0, 0));
    assert_logged(&implementation, IMPLEMENTATION_TARGET);
    assert_logged(
        &implementation,
        "ignoring implementation request for non-file URI",
    );
    assert_not_logged(&implementation, NAVIGATION_TARGET);
}

#[test]
fn implementation_wrong_kind_guard_uses_the_implementation_target() {
    let scenario = indexed_pair();
    let captured = implementation_log(
        &scenario.state,
        file_uri(&scenario.rust_path),
        Position::new(0, 0),
    );
    assert_logged(&captured, IMPLEMENTATION_TARGET);
    assert_logged(
        &captured,
        "ignoring implementation request for non-feature file",
    );
    assert_not_logged(&captured, "no feature index found for file");
    assert_not_logged(&captured, NAVIGATION_TARGET);
}

#[test]
fn unindexed_feature_reports_only_the_missing_index() {
    let scenario = ScenarioBuilder::new().build();
    let feature_path = write_workspace_file(&scenario.dir, "unindexed.feature", "Feature: demo\n");
    let captured = implementation_log(
        &scenario.state,
        file_uri(&feature_path),
        Position::new(0, 0),
    );
    assert_implementation_log(
        &captured,
        "no feature index found for file",
        "no step at cursor position",
    );
}

#[test]
fn indexed_feature_reports_the_cursor_miss_with_the_implementation_target() {
    let scenario = index_feature_only();
    let feature_path = scenario.dir.path().join("indexed.feature");
    let captured = implementation_log(
        &scenario.state,
        file_uri(&feature_path),
        Position::new(0, 0),
    );
    assert_implementation_log(
        &captured,
        "no step at cursor position",
        "no feature index found for file",
    );
}

/// Build a scenario with one indexed feature file and no Rust sources.
fn index_feature_only() -> TestScenario {
    ScenarioBuilder::new()
        .with_feature(
            "indexed.feature",
            "Feature: demo\n  Scenario: s\n    Given a step\n",
        )
        .build()
}
