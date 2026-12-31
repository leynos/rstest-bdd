//! Detailed process capture results and their legacy `Output` projections.
//!
//! [`run_bounded_capture`](super::run_bounded_capture) reports an exit status
//! (or timeout or wait failure) and, per stream, the exact retained prefix,
//! whether any excess was discarded, and why collection stopped. The older
//! `run_bounded*` functions project this value into [`std::process::Output`]
//! or a timeout error, so existing callers keep their signatures while parse
//! boundaries can opt into the completeness predicate.
//!
//! The accessor that matters to a parser is
//! [`StreamCapture::complete_bytes`]. It returns `Some` only for a timely EOF
//! with no discarded bytes; every read error, deadline, and truncation yields
//! `None`. Diagnosing a failure reads [`StreamCapture::bytes`] alongside
//! [`StreamCapture::terminal`] and [`StreamCapture::discarded_excess`].

use std::{
    error::Error,
    fmt,
    io,
    process::{ExitStatus, Output},
};

/// How the direct child ended under the bounded supervisor.
#[derive(Debug)]
pub enum ChildOutcome {
    /// The child exited with this status.
    Exited(ExitStatus),
    /// The wall-clock bound elapsed and the child was terminated.
    TimedOut,
    /// Waiting on the child failed with this I/O error.
    WaitFailed(io::Error),
}

impl ChildOutcome {
    /// The exit status when the child exited normally.
    #[must_use]
    pub fn exit_status(&self) -> Option<ExitStatus> {
        match self {
            Self::Exited(status) => Some(*status),
            Self::TimedOut | Self::WaitFailed(_) => None,
        }
    }

    /// Whether the child exited successfully.
    #[must_use]
    pub fn succeeded(&self) -> bool { self.exit_status().is_some_and(|status| status.success()) }
}

/// Why collection of one stream stopped.
#[derive(Debug)]
pub enum CollectionTerminal {
    /// The stream reached end-of-file.
    Eof,
    /// The reader failed with an I/O error other than `Interrupted`.
    ReadError(io::Error),
    /// The collection deadline arrived before end-of-file.
    CollectionDeadline,
}

impl CollectionTerminal {
    /// A short label for diagnostics.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Eof => "reached EOF",
            Self::ReadError(_) => "read error",
            Self::CollectionDeadline => "stopped at collection deadline",
        }
    }
}

/// One stream's exact retained prefix and completeness facts.
#[derive(Debug)]
pub struct StreamCapture {
    /// The retained bytes: always the leading prefix of what was read.
    bytes: Vec<u8>,
    /// Sticky flag set when any byte beyond the per-stream limit was discarded.
    discarded_excess: bool,
    /// Why collection stopped.
    terminal: CollectionTerminal,
}

impl StreamCapture {
    /// Construct a stream capture from its exact retained prefix and facts.
    pub(crate) fn new(
        bytes: Vec<u8>,
        discarded_excess: bool,
        terminal: CollectionTerminal,
    ) -> Self {
        Self {
            bytes,
            discarded_excess,
            terminal,
        }
    }

    /// The retained prefix, even when the stream is incomplete.
    #[must_use]
    pub fn bytes(&self) -> &[u8] { &self.bytes }

    /// Whether any bytes beyond the retention cap were read and discarded.
    #[must_use]
    pub fn discarded_excess(&self) -> bool { self.discarded_excess }

    /// Why collection of this stream stopped.
    #[must_use]
    pub fn terminal(&self) -> &CollectionTerminal { &self.terminal }

    /// Whether this stream reached EOF with no discarded excess.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        let terminal = match self.terminal {
            CollectionTerminal::Eof => super::pipe_capture::Terminal::Eof,
            CollectionTerminal::ReadError(_) => super::pipe_capture::Terminal::ReadError,
            CollectionTerminal::CollectionDeadline => super::pipe_capture::Terminal::Deadline,
        };
        super::pipe_capture::is_complete(Some(terminal), self.discarded_excess)
    }

    /// The complete stream bytes, or `None` whenever completeness is unproven.
    ///
    /// A parser must use this accessor rather than [`Self::bytes`]: a stream
    /// that ended on a read error, at the deadline, or with discarded excess
    /// cannot be parsed as if its prefix were the whole protocol.
    #[must_use]
    pub fn complete_bytes(&self) -> Option<&[u8]> {
        self.is_complete().then_some(self.bytes.as_slice())
    }

    /// Consume the capture and return its retained bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> { self.bytes }

    /// Consume the capture and return its complete bytes when complete.
    #[must_use]
    pub fn into_complete_bytes(self) -> Option<Vec<u8>> { self.is_complete().then_some(self.bytes) }

    /// A short terminal description that includes any I/O error text.
    #[must_use]
    pub fn terminal_description(&self) -> String {
        match &self.terminal {
            CollectionTerminal::ReadError(error) => {
                format!("{}: {error}", self.terminal.label())
            }
            other => other.label().to_owned(),
        }
    }

    /// A labelled diagnostic header for this stream.
    fn diagnostic_label(&self) -> String {
        if self.is_complete() {
            String::from("complete")
        } else if self.discarded_excess {
            format!(
                "incomplete; {} bytes retained and excess discarded; {}",
                self.bytes.len(),
                self.terminal_description(),
            )
        } else {
            format!(
                "incomplete; {} bytes retained; {}",
                self.bytes.len(),
                self.terminal_description(),
            )
        }
    }

    /// Project into the legacy [`Output`] field, discarding completeness facts.
    fn into_legacy_bytes(self) -> Vec<u8> { self.bytes }
}

/// A detailed result of running a child under the bounded supervisor.
#[derive(Debug)]
pub struct ProcessCapture {
    /// How the direct child ended.
    child: ChildOutcome,
    /// The captured standard output.
    stdout: StreamCapture,
    /// The captured standard error.
    stderr: StreamCapture,
}

impl ProcessCapture {
    /// Construct a detailed capture from the child outcome and both streams.
    pub(super) fn new(child: ChildOutcome, stdout: StreamCapture, stderr: StreamCapture) -> Self {
        Self {
            child,
            stdout,
            stderr,
        }
    }

    /// How the direct child ended.
    #[must_use]
    pub fn child(&self) -> &ChildOutcome { &self.child }

    /// The captured standard output.
    #[must_use]
    pub fn stdout(&self) -> &StreamCapture { &self.stdout }

    /// The captured standard error.
    #[must_use]
    pub fn stderr(&self) -> &StreamCapture { &self.stderr }

    /// Whether the child exited successfully, independent of stream completeness.
    #[must_use]
    pub fn status_success(&self) -> bool { self.child.succeeded() }

    /// Project into a legacy [`Output`], keeping only the retained prefixes.
    ///
    /// Returns `None` when the child did not exit normally; those cases are
    /// represented by a timeout or wait error in the legacy helpers.
    #[must_use]
    pub fn into_legacy_output(self) -> Option<Output> {
        let status = self.child.exit_status()?;
        Some(Output {
            status,
            stdout: self.stdout.into_legacy_bytes(),
            stderr: self.stderr.into_legacy_bytes(),
        })
    }

    /// Build the legacy timeout error, labelling which streams are incomplete.
    #[must_use]
    pub fn timeout_error(&self, timeout: std::time::Duration) -> io::Error {
        io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                concat!(
                    "nested cargo exceeded its {} s wall-clock bound; the child was killed;\n",
                    "stdout ({}):\n{}\nstderr ({}):\n{}"
                ),
                timeout.as_secs(),
                self.stdout.diagnostic_label(),
                String::from_utf8_lossy(self.stdout.bytes()),
                self.stderr.diagnostic_label(),
                String::from_utf8_lossy(self.stderr.bytes()),
            ),
        )
    }

    /// Build a timeout error from already-collected stream captures.
    pub(super) fn timeout_error_from(
        timeout: std::time::Duration,
        stdout: StreamCapture,
        stderr: StreamCapture,
    ) -> io::Error {
        Self::new(ChildOutcome::TimedOut, stdout, stderr).timeout_error(timeout)
    }

    /// Build a wait error from the already-collected prefixes and error.
    pub(super) fn wait_error_from(
        error: &io::Error,
        stdout: &StreamCapture,
        stderr: &StreamCapture,
    ) -> io::Error {
        let message = format!(
            concat!(
                "waiting for the nested cargo child failed: {};\n",
                "stdout ({}):\n{}\nstderr ({}):\n{}"
            ),
            error,
            stdout.diagnostic_label(),
            String::from_utf8_lossy(stdout.bytes()),
            stderr.diagnostic_label(),
            String::from_utf8_lossy(stderr.bytes()),
        );
        io::Error::new(error.kind(), message)
    }
}

impl fmt::Display for ChildOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited(status) => write!(f, "exited with {status}"),
            Self::TimedOut => f.write_str("timed out"),
            Self::WaitFailed(error) => write!(f, "wait failed: {error}"),
        }
    }
}

impl Error for ChildOutcome {}

#[cfg(test)]
mod tests {
    //! Capture completeness and legacy-projection tests.

    use std::io;

    use super::{ChildOutcome, CollectionTerminal, ProcessCapture, StreamCapture};

    #[test]
    fn complete_bytes_rejects_incomplete_terminals_and_discard() {
        let stream = StreamCapture::new(b"complete".to_vec(), false, CollectionTerminal::Eof);
        assert_eq!(
            stream.complete_bytes(),
            Some(&b"complete"[..]),
            "a timely EOF with no discarded excess is complete"
        );
        let truncated = StreamCapture::new(b"short".to_vec(), true, CollectionTerminal::Eof);
        assert!(
            truncated.complete_bytes().is_none(),
            "discarded excess makes a stream incomplete"
        );
        let errored = StreamCapture::new(
            b"part".to_vec(),
            false,
            CollectionTerminal::ReadError(io::Error::other("boom")),
        );
        assert!(
            errored.complete_bytes().is_none(),
            "a read error makes a stream incomplete"
        );
        let timed = StreamCapture::new(
            b"part".to_vec(),
            false,
            CollectionTerminal::CollectionDeadline,
        );
        assert!(
            timed.complete_bytes().is_none(),
            "a collection deadline makes a stream incomplete"
        );
    }

    #[test]
    fn a_deadline_capture_still_exposes_its_prefix() {
        let stream = StreamCapture::new(
            b"partial".to_vec(),
            false,
            CollectionTerminal::CollectionDeadline,
        );
        assert_eq!(
            stream.bytes(),
            b"partial",
            "the deadline prefix is preserved"
        );
        assert!(
            matches!(stream.terminal(), CollectionTerminal::CollectionDeadline),
            "the terminal reason is the collection deadline"
        );
        assert!(!stream.is_complete(), "a deadline capture is incomplete");
    }

    #[test]
    fn into_complete_bytes_and_terminal_description_follow_completeness() {
        let complete = StreamCapture::new(b"all".to_vec(), false, CollectionTerminal::Eof);
        assert_eq!(
            complete.terminal_description(),
            "reached EOF",
            "a complete stream names its terminal"
        );
        assert_eq!(
            complete.into_complete_bytes(),
            Some(b"all".to_vec()),
            "consuming a complete capture yields its bytes"
        );

        let errored = StreamCapture::new(
            b"part".to_vec(),
            false,
            CollectionTerminal::ReadError(io::Error::other("boom")),
        );
        assert!(
            errored.terminal_description().contains("boom"),
            "the terminal description keeps the read error text"
        );
        assert_eq!(
            errored.into_complete_bytes(),
            None,
            "an errored capture yields no complete bytes"
        );
    }

    #[test]
    fn timeout_error_labels_incomplete_prefixes() {
        let capture = ProcessCapture::new(
            ChildOutcome::TimedOut,
            StreamCapture::new(b"out".to_vec(), true, CollectionTerminal::Eof),
            StreamCapture::new(
                b"err".to_vec(),
                false,
                CollectionTerminal::CollectionDeadline,
            ),
        );
        let message = capture.timeout_error(std::time::Duration::from_secs(3));
        assert_eq!(
            message.kind(),
            io::ErrorKind::TimedOut,
            "the legacy timeout error keeps its kind"
        );
        let text = message.to_string();
        assert!(
            text.contains("incomplete; 3 bytes retained and excess discarded"),
            "{text}"
        );
        assert!(text.contains("stopped at collection deadline"), "{text}");
    }
}
