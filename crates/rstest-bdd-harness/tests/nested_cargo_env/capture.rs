//! Complete-capture semantics exercised through real child processes.

use std::{process::Command, time::Duration};

use rstest_bdd_harness::nested_cargo::{
    CollectionTerminal,
    run_bounded_capture,
    run_bounded_with_timeout,
    run_bounded_with_timeout_and_output_limit,
};

/// A deadline that is long enough for a warm child and short enough to keep
/// the overflow witness below the test's own hang detector.
const OVERFLOW_BOUND: Duration = Duration::from_secs(5);

#[test]
fn complete_child_streams_are_reported_complete() {
    let mut command = Command::new("sh");
    command.args(["-c", "printf out; printf err >&2; exit 0"]);
    let capture = run_bounded_capture(&mut command, Duration::from_secs(10), 1024).expect("run");
    assert!(capture.child().succeeded(), "child should exit zero");
    assert_eq!(
        capture.stdout().complete_bytes(),
        Some(&b"out"[..]),
        "a normal stdout EOF is complete"
    );
    assert_eq!(
        capture.stderr().complete_bytes(),
        Some(&b"err"[..]),
        "a normal stderr EOF is complete"
    );
}

#[test]
fn exact_cap_is_complete_and_over_cap_is_not() {
    let mut exact = Command::new("sh");
    exact.args(["-c", "printf abcd"]);
    let capture = run_bounded_capture(&mut exact, Duration::from_secs(10), 4).expect("run exact");
    assert_eq!(
        capture.stdout().complete_bytes(),
        Some(&b"abcd"[..]),
        "an exact-cap stdout is complete"
    );
    assert!(
        !capture.stdout().discarded_excess(),
        "an exact-cap stdout discards nothing"
    );

    let mut over = Command::new("sh");
    over.args(["-c", "printf abcde"]);
    let capture = run_bounded_capture(&mut over, Duration::from_secs(10), 4).expect("run over");
    assert_eq!(
        capture.stdout().bytes(),
        b"abcd",
        "the over-cap prefix is retained"
    );
    assert!(
        capture.stdout().discarded_excess(),
        "the over-cap stream flags discarded excess"
    );
    assert_eq!(
        capture.stdout().complete_bytes(),
        None,
        "the over-cap stream is incomplete"
    );
}

#[test]
fn an_open_inherited_pipe_is_incomplete_at_the_deadline() {
    let mut command = Command::new("sh");
    command.args(["-c", "printf started; sleep 30 &"]);
    let started = std::time::Instant::now();
    let capture =
        run_bounded_capture(&mut command, Duration::from_secs(10), 1024).expect("capture");
    assert!(capture.child().succeeded(), "leader exited successfully");
    assert!(
        capture.stdout().complete_bytes().is_none(),
        "an inherited pipe open past the deadline is incomplete"
    );
    assert!(
        matches!(
            capture.stdout().terminal(),
            CollectionTerminal::CollectionDeadline
        ),
        "the open inherited pipe ends at the collection deadline"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "collection must return at the shared grace deadline"
    );
}

#[test]
fn legacy_projection_preserves_prefixes_and_timeout_kind() {
    let mut exact = Command::new("sh");
    exact.args(["-c", "printf hello"]);
    let output =
        run_bounded_with_timeout(&mut exact, Duration::from_secs(10)).expect("legacy output");
    assert_eq!(output.stdout, b"hello", "the full stdout is projected");

    let mut capped = Command::new("sh");
    capped.args(["-c", "printf hello"]);
    let output = run_bounded_with_timeout_and_output_limit(&mut capped, Duration::from_secs(10), 2)
        .expect("capped output");
    assert_eq!(output.stdout, b"he", "the capped output keeps the prefix");

    let mut slow = Command::new("sh");
    slow.args(["-c", "printf partial; sleep 30"]);
    let error = run_bounded_with_timeout(&mut slow, Duration::from_millis(100))
        .expect_err("slow child times out");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::TimedOut,
        "the legacy timeout keeps its kind"
    );
    assert!(error.to_string().contains("partial"), "{error}");
}

#[test]
fn excess_does_not_kill_or_fail_the_leader() {
    let directory = tempfile::tempdir().expect("tempdir");
    let marker = directory.path().join("finished");
    let marker_text = marker.to_string_lossy().into_owned();
    // Both streams overflow a typical pipe buffer, so a collector that stopped
    // reading at the cap would block the child or let it be killed. The marker
    // is written only after both streams have been fully written, so its
    // presence proves the leader ran to completion despite the discarded
    // excess.
    let script = concat!(
        "dd if=/dev/zero bs=1024 count=256 2>/dev/null; ",
        "dd if=/dev/zero bs=1024 count=256 2>/dev/null | cat >&2; ",
        "printf done > \"$1\""
    );
    let mut command = Command::new("sh");
    command.args(["-c", script, "sh", &marker_text]);
    let capture = run_bounded_capture(&mut command, OVERFLOW_BOUND, 64).expect("overflow capture");

    assert!(
        capture.child().succeeded(),
        "discarding excess must not kill or fail the leader: {}",
        capture.child()
    );
    let dir = cap_std::fs::Dir::open_ambient_dir(directory.path(), cap_std::ambient_authority())
        .expect("open tempdir capability");
    let marker_contents = dir
        .read_to_string("finished")
        .expect("marker written after both streams");
    assert_eq!(
        marker_contents, "done",
        "the leader must run to completion after overflowing both streams"
    );
    for (name, stream) in [("stdout", capture.stdout()), ("stderr", capture.stderr())] {
        assert_eq!(stream.bytes(), [0_u8; 64], "{name} retained prefix");
        assert!(stream.discarded_excess(), "{name} excess must be flagged");
        assert_eq!(stream.complete_bytes(), None, "{name} is incomplete");
    }
}
