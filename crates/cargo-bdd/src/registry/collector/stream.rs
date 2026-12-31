//! Shared supervised-process helpers used by the collector's child phases.
//!
//! Every child is started through
//! [`nested_cargo::run_bounded_capture`]; this module turns its detailed
//! capture into the small decisions the phases share: whether the direct child
//! exited normally, whether a stream may be parsed as a complete protocol, and
//! how to describe an outcome in a diagnostic.

use std::{
    io::{self, Write},
    process::{Command, ExitStatus},
    time::Duration,
};

use eyre::{Result, bail, eyre};
use rstest_bdd_harness::nested_cargo::{self, ChildOutcome, ProcessCapture, StreamCapture};

use super::super::decode::require_complete;
use super::super::limits::RegistryLimits;

/// Run one command under the supervised bounded capture.
pub(super) fn run_supervised(
    cmd: &mut Command,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<ProcessCapture> {
    nested_cargo::run_bounded_capture(cmd, timeout, limits.stream_bytes)
        .map_err(|error| eyre!("{error}"))
}

/// Return a stream's complete bytes through the shared decode gate, or an
/// incomplete-stream error naming the child outcome and the stream's terminal
/// reason (including the stream limit when the cap was exceeded).
pub(super) fn complete_or_incomplete<'a>(
    capture: &ProcessCapture,
    stream: &'a StreamCapture,
    subject: &str,
    limit: usize,
) -> Result<&'a [u8]> {
    match require_complete(stream, limit) {
        Ok(bytes) => Ok(bytes),
        Err(reason) => Err(eyre!(
            "{subject} {}; stream was incomplete: {} ({reason})",
            describe_child(capture.child()),
            stream.terminal_description(),
        )),
    }
}

/// Describe the child outcome for diagnostics.
pub(super) fn describe_child(outcome: &ChildOutcome) -> String {
    match outcome {
        ChildOutcome::Exited(status) => format!("exited with {status}"),
        ChildOutcome::TimedOut => "timed out".to_owned(),
        ChildOutcome::WaitFailed(error) => format!("wait failed: {error}"),
    }
}

/// Return the child's exit status, or fail on a timeout or wait error.
pub(super) fn exited<'a>(outcome: &'a ChildOutcome, subject: &str) -> Result<&'a ExitStatus> {
    match outcome {
        ChildOutcome::Exited(status) => Ok(status),
        ChildOutcome::TimedOut => bail!("{subject} timed out before finishing"),
        ChildOutcome::WaitFailed(error) => bail!("waiting for {subject} failed: {error}"),
    }
}

/// Forward the bounded stderr of a build so failures reach the operator.
pub(super) fn forward_diagnostics(capture: &ProcessCapture) {
    let stderr = capture.stderr().bytes();
    if stderr.is_empty() {
        return;
    }
    let mut out = io::stderr();
    let _ = writeln!(out, "{}", String::from_utf8_lossy(stderr));
}
