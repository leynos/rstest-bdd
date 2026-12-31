//! Failure capture for `cargo build --bin` diagnostics.

use std::{fmt, process::ExitStatus};

use crate::nested_cargo::{ProcessCapture, StreamCapture};

/// Captured output from `cargo build --bin` when it exits unsuccessfully.
#[derive(Debug)]
pub struct BuildFailureCapture {
    /// Exit status reported by `cargo build --bin`.
    pub status: ExitStatus,
    /// Bytes captured from the command's standard output.
    pub stdout: Vec<u8>,
    /// Bytes captured from the command's standard error.
    pub stderr: Vec<u8>,
    /// Completeness metadata for standard output.
    pub stdout_terminal: String,
    /// Completeness metadata for standard error.
    pub stderr_terminal: String,
}

impl fmt::Display for BuildFailureCapture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stdout = String::from_utf8_lossy(&self.stdout);
        let stderr = String::from_utf8_lossy(&self.stderr);
        let outcome = if self.status.success() {
            "exited successfully but its streams were incomplete"
        } else {
            "failed"
        };
        write!(
            f,
            "`cargo build --bin` {outcome} with status {}; stdout ({}):\n{}\nstderr ({}):\n{}",
            self.status, self.stdout_terminal, stdout, self.stderr_terminal, stderr,
        )
    }
}

impl BuildFailureCapture {
    /// Build a failure capture from a bounded build result.
    ///
    /// Used both for a non-zero exit status and for a success status whose
    /// streams were incomplete, so the report always carries each stream's
    /// completeness label.
    pub(super) fn from_capture(status: ExitStatus, capture: &ProcessCapture) -> Self {
        Self {
            status,
            stdout: capture.stdout().bytes().to_vec(),
            stderr: capture.stderr().bytes().to_vec(),
            stdout_terminal: stream_label(capture.stdout()),
            stderr_terminal: stream_label(capture.stderr()),
        }
    }
}

/// Describe one stream's completeness for a build failure report.
fn stream_label(stream: &StreamCapture) -> String {
    if stream.is_complete() {
        format!("complete; {} bytes", stream.bytes().len())
    } else if stream.discarded_excess() {
        format!(
            "incomplete; {} bytes retained and excess discarded; {}",
            stream.bytes().len(),
            stream.terminal_description(),
        )
    } else {
        format!(
            "incomplete; {} bytes retained; {}",
            stream.bytes().len(),
            stream.terminal_description(),
        )
    }
}

impl std::error::Error for BuildFailureCapture {}

#[cfg(test)]
mod tests {
    //! Builder failure-capture label tests.

    use std::io;

    use super::stream_label;
    use crate::nested_cargo::{CollectionTerminal, StreamCapture};

    #[test]
    fn stream_labels_distinguish_complete_and_truncated_diagnostics() {
        let complete = StreamCapture::new(b"abc".to_vec(), false, CollectionTerminal::Eof);
        assert_eq!(
            stream_label(&complete),
            "complete; 3 bytes",
            "a clean EOF stream should be labelled complete"
        );

        let truncated = StreamCapture::new(b"ab".to_vec(), true, CollectionTerminal::Eof);
        assert_eq!(
            stream_label(&truncated),
            "incomplete; 2 bytes retained and excess discarded; reached EOF",
            "a stream that discarded excess should report both retained bytes and truncation"
        );

        let errored = StreamCapture::new(
            b"x".to_vec(),
            false,
            CollectionTerminal::ReadError(io::Error::other("boom")),
        );
        assert_eq!(
            stream_label(&errored),
            "incomplete; 1 bytes retained; read error: boom",
            "a read error should be surfaced as an incomplete stream"
        );

        let timed = StreamCapture::new(
            b"xy".to_vec(),
            false,
            CollectionTerminal::CollectionDeadline,
        );
        assert_eq!(
            stream_label(&timed),
            "incomplete; 2 bytes retained; stopped at collection deadline",
            "a deadline should be surfaced as an incomplete stream"
        );
    }
}
