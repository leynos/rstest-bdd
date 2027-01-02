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

/// Build the unix exit status of a process that exited with `code`.
#[cfg(unix)]
fn exit_status(code: u32) -> std::process::ExitStatus {
    use std::os::unix::process::ExitStatusExt as _;

    let Ok(code) = i32::try_from(code) else {
        panic!("a test exit code must fit in an i32");
    };
    // A normal exit stores its code in the high byte of the wait status.
    std::process::ExitStatus::from_raw(code << 8)
}

/// Build the windows exit status of a process that exited with `code`.
#[cfg(windows)]
fn exit_status(code: u32) -> std::process::ExitStatus {
    use std::os::windows::process::ExitStatusExt as _;

    std::process::ExitStatus::from_raw(code)
}

/// Whether `status` reports success, without a process having produced it.
#[cfg(any(unix, windows))]
fn status_succeeded(status: std::process::ExitStatus) -> bool { status.code() == Some(0) }

#[test]
fn child_outcome_status_and_display_follow_the_exit() {
    let timed_out = ChildOutcome::TimedOut;
    assert!(
        timed_out.exit_status().is_none(),
        "a timed-out child has no exit status"
    );
    assert!(!timed_out.succeeded(), "a timed-out child did not succeed");
    let wait_failed = ChildOutcome::WaitFailed(io::Error::other("wait failed"));
    assert!(
        wait_failed.exit_status().is_none(),
        "a wait failure has no exit status"
    );
    assert!(!wait_failed.succeeded(), "a wait failure did not succeed");
    assert!(
        timed_out.to_string().contains("timed out"),
        "a timed-out outcome must say so: {timed_out}"
    );
    assert!(
        wait_failed.to_string().contains("wait failed: wait failed"),
        "a wait failure must carry its error: {wait_failed}"
    );
    assert!(
        !timed_out.to_string().contains("exited"),
        "a timed-out outcome must not claim an exit: {timed_out}"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn exited_child_outcome_reports_its_status_and_success() {
    let ok = ChildOutcome::Exited(exit_status(0));
    assert_eq!(
        ok.exit_status().map(|status| status.code()),
        Some(Some(0)),
        "an exit with code 0 must return the status it holds"
    );
    assert!(ok.succeeded(), "exit code 0 is a successful exit");
    let failed = ChildOutcome::Exited(exit_status(3));
    assert_eq!(
        failed.exit_status().map(|status| status.code()),
        Some(Some(3)),
        "a non-zero exit must return the status it holds"
    );
    assert!(!failed.succeeded(), "exit code 3 is not a success");
    assert!(
        ok.to_string().contains("exited"),
        "an exited outcome must say that it exited: {ok}"
    );
    assert!(
        ok.to_string().contains('0'),
        "an exited outcome must include its status: {ok}"
    );
}

/// Build a normal capture for a child that exited with `code`.
#[cfg(any(unix, windows))]
fn exited_capture(code: u32, stdout: &[u8], stderr: &[u8]) -> ProcessCapture {
    ProcessCapture::new(
        ChildOutcome::Exited(exit_status(code)),
        StreamCapture::new(stdout.to_vec(), false, CollectionTerminal::Eof),
        StreamCapture::new(stderr.to_vec(), false, CollectionTerminal::Eof),
    )
}

/// Assert that a capture's legacy projection carries `stdout` and `stderr`.
#[cfg(any(unix, windows))]
fn assert_projected_prefixes(capture: ProcessCapture, stdout: &[u8], stderr: &[u8]) {
    let output = capture
        .into_legacy_output()
        .expect("an exited capture projects into legacy output");
    assert_eq!(
        output.stdout, stdout,
        "the legacy projection keeps the retained stdout prefix"
    );
    assert_eq!(
        output.stderr, stderr,
        "the legacy projection keeps the retained stderr prefix"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn process_capture_projects_legacy_output_with_success() {
    let capture = exited_capture(0, b"out", b"err");
    assert!(capture.status_success(), "a zero exit reports success");
    let output = capture
        .into_legacy_output()
        .expect("a normal exit projects into legacy output");
    assert!(
        status_succeeded(output.status),
        "the legacy status keeps the child's success: {:?}",
        output.status
    );
    assert_projected_prefixes(exited_capture(0, b"out", b"err"), b"out", b"err");
}

#[test]
fn process_capture_without_a_normal_exit_has_no_legacy_output() {
    let timed_out = ProcessCapture::new(
        ChildOutcome::TimedOut,
        StreamCapture::new(Vec::new(), false, CollectionTerminal::CollectionDeadline),
        StreamCapture::new(Vec::new(), false, CollectionTerminal::CollectionDeadline),
    );
    assert!(
        !timed_out.status_success(),
        "a timed-out child does not report success"
    );
    assert!(
        timed_out.into_legacy_output().is_none(),
        "a timed-out capture has no legacy output"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn legacy_projection_keeps_prefixes_of_incomplete_streams() {
    let capture = ProcessCapture::new(
        ChildOutcome::Exited(exit_status(1)),
        StreamCapture::new(b"out".to_vec(), true, CollectionTerminal::Eof),
        StreamCapture::new(
            b"err".to_vec(),
            false,
            CollectionTerminal::CollectionDeadline,
        ),
    );
    assert!(
        !capture.status_success(),
        "a non-zero exit does not report success"
    );
    assert_projected_prefixes(capture, b"out", b"err");
}

#[test]
fn into_bytes_returns_the_retained_prefix_even_when_incomplete() {
    let complete = StreamCapture::new(b"whole".to_vec(), false, CollectionTerminal::Eof);
    assert_eq!(
        complete.into_bytes(),
        b"whole",
        "a complete capture yields its retained bytes"
    );
    let truncated = StreamCapture::new(b"pre".to_vec(), true, CollectionTerminal::Eof);
    assert_eq!(
        truncated.into_bytes(),
        b"pre",
        "an incomplete capture still yields its retained prefix"
    );
}
