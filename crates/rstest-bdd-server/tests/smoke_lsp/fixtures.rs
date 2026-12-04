//! LSP server fixtures and process lifetime management.

use std::{
    io::BufReader,
    path::Path,
    process::{Child, ChildStdin},
    time::Duration,
};

use rstest::fixture;
use serde_json::{Value, json};
use stderr::StderrCapture;
use tempfile::TempDir;
use wire::{MessageReceiver, initialize, spawn_server};

use super::*;

/// Maximum number of JSON-RPC messages to scan through when waiting for an
/// expected response or notification.  Extracted as a constant so CI can tune
/// the value in one place if interleaved traffic grows.
pub(crate) const MAX_RECV_MESSAGES: usize = 20;

/// Maximum time to wait for the server process to exit after the `exit`
/// notification is sent.
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// Fixture providing a temporary directory for each test.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
pub(crate) fn temp_dir() -> TempDir { new_temp_dir() }

/// Fixture providing an initialized LSP server backed by a temporary
/// directory.  The server is spawned, the initialize handshake is
/// performed, and the caller receives handles needed for interaction
/// and teardown.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
pub(crate) fn server(temp_dir: TempDir) -> ServerHandle { init_server_handle(temp_dir) }

/// Create a new temporary directory, panicking with a descriptive
/// message on failure.
#[expect(
    clippy::expect_used,
    reason = "temp dir creation failure is a test-fatal I/O error"
)]
fn new_temp_dir() -> TempDir { TempDir::new().expect("temp dir") }

/// Perform the full server setup: spawn, initialize handshake, and
/// return a [`ServerHandle`].
#[expect(
    clippy::expect_used,
    reason = "server setup failures are test-fatal conditions"
)]
fn init_server_handle(temp_dir: TempDir) -> ServerHandle {
    let root_uri =
        rstest_bdd_server::lsp::Url::from_directory_path(temp_dir.path()).expect("dir URI");

    let mut child = spawn_server(&[]);
    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let stderr = child.stderr.take().expect("stderr");
    let stderr = StderrCapture::spawn(stderr);
    let receiver = MessageReceiver::spawn(BufReader::new(stdout), stderr.diagnostics());

    let init_response = initialize(&mut stdin, &receiver, root_uri.as_str());

    ServerHandle {
        dir: temp_dir,
        child,
        stdin,
        receiver,
        stderr,
        init_response,
    }
}

/// Holds the state of a running LSP server for the duration of a test.
pub(crate) struct ServerHandle {
    /// Temporary directory whose lifetime pins the server's workspace.
    pub(crate) dir: TempDir,
    pub(crate) child: Child,
    pub(crate) stdin: ChildStdin,
    pub(crate) receiver: MessageReceiver,
    stderr: StderrCapture,
    /// The response from the `initialize` request.
    pub(crate) init_response: Value,
}

impl ServerHandle {
    /// Convenience accessor for the workspace root path.
    pub(crate) fn workspace_root(&self) -> &Path { self.dir.path() }

    /// Send the shutdown request and exit notification, then wait for exit.
    #[expect(
        clippy::expect_used,
        clippy::indexing_slicing,
        reason = "shutdown/exit failures are test-fatal protocol errors"
    )]
    pub(crate) fn shutdown_and_exit(&mut self, request_id: u64) {
        let shutdown_request = json!({
            "jsonrpc": "2.0",
            "id": request_id,
            "method": "shutdown",
            "params": null
        });
        wire::send(&mut self.stdin, &shutdown_request);
        let (shutdown_response, _) = self
            .receiver
            .recv_response_for_id(request_id, wire::MAX_HANDSHAKE_MESSAGES);
        assert_eq!(shutdown_response["id"], request_id, "shutdown response id");

        let exit_notification = json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        });
        wire::send(&mut self.stdin, &exit_notification);

        // Wait for exit with a bounded timeout, killing the process if it
        // stalls to prevent CI hangs.
        let deadline = std::time::Instant::now() + EXIT_TIMEOUT;
        loop {
            match self.child.try_wait().expect("check server exit status") {
                Some(status) => {
                    assert!(
                        status.success(),
                        "server should exit cleanly, got: {status}; {}",
                        self.stderr.finish()
                    );
                    return;
                }
                None if std::time::Instant::now() >= deadline => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    panic!(
                        "server did not exit within {} s; killed; {}",
                        EXIT_TIMEOUT.as_secs(),
                        self.stderr.finish()
                    );
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}
