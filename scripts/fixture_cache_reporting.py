#!/usr/bin/env python3
"""Run and report the fixture-cache validation's effects.

The validation has two kinds of work: deciding what evidence to record and
whether a receipt covers a manifest, which lives in
``fixture_cache_receipt.py`` and ``validate_fixture_cache.py``, and spawning
Cargo and rendering the outcome, which lives here. Keeping the effect boundary
in one module lets the commands stay inside the repository's 400-line budget
and makes the exact argv, report wording, and success/failure streams testable
without a Cargo run.
"""

import collections.abc as cabc
import json
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the failure path reports Cargo's captured result.
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_receipt import RECEIPT_SCHEMA_VERSION, CacheReceipt
from fixture_cache_receipt_io import write_receipt
from fixture_lockfile_cargo import cargo_offline_fetch_command
from fixture_lockfile_reporting import FixtureLockfileError

#: Prefix of the one machine-readable validation record a run emits.
METRICS_PREFIX = "fixture-cache-validation-metrics: "

#: How long the owner waits for the watcher's readiness acknowledgement.
CLEANUP_READY_TIMEOUT_SECONDS = 10.0

#: How often the owner checks for the acknowledgement or a child exit.
CLEANUP_READY_POLL_SECONDS = 0.05

#: One locked, offline validation, returning Cargo's captured result.
type Runner = cabc.Callable[[Path], subprocess.CompletedProcess[str]]

#: The monotonic clock a validation run's duration is measured with.
type Clock = cabc.Callable[[], float]


def display_path(root: Path, manifest: Path) -> str:
    """Return *manifest* relative to *root* when possible, for reports."""
    try:
        return manifest.relative_to(root).as_posix()
    except ValueError:
        return str(manifest)


def report(stream: typ.TextIO, message: str) -> None:
    """Write one progress or failure line to *stream*."""
    print(message, file=stream, flush=True)


def run_validation(runner: Runner, manifest: Path) -> subprocess.CompletedProcess[str]:
    """Run *runner* for *manifest*, turning an unstartable Cargo into failure.

    The validation loop visits every manifest, so one Cargo that cannot start
    is that manifest's failure rather than an aborted run. The synthetic result
    carries no argv, and the report falls back to the command the manifest
    would have run.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The runner's result, or a failed synthetic result.
    """
    try:
        return runner(manifest)
    except FixtureLockfileError as error:
        return _failed_result(error)


def error_result(message: str) -> subprocess.CompletedProcess[str]:
    """Return a failed synthetic invocation carrying *message*.

    Returns
    -------
    subprocess.CompletedProcess[str]
        A failed result with no argv and the message on stderr.
    """
    return subprocess.CompletedProcess(args=[], returncode=1, stdout="", stderr=message)


def _failed_result(error: FixtureLockfileError) -> subprocess.CompletedProcess[str]:
    """Return a failed invocation carrying *error*'s message."""
    return error_result(f"{error}\n")


def _is_string_argv(argv: object) -> bool:
    """Return whether *argv* is a non-empty command whose parts are strings."""
    if not isinstance(argv, list) or not argv:
        return False
    return all(isinstance(item, str) for item in argv)


def failing_command(
    result: subprocess.CompletedProcess[str], manifest: Path
) -> list[str]:
    """Return the argv that produced *result*, or the manifest's fetch argv."""
    argv = result.args
    if _is_string_argv(argv):
        return argv
    return cargo_offline_fetch_command(manifest)


def report_failure(
    stream: typ.TextIO,
    root: Path,
    manifest: Path,
    result: subprocess.CompletedProcess[str],
) -> None:
    """Report one failed manifest with the command and Cargo's output."""
    report(
        stream,
        f"failed to validate fixture package cache: {display_path(root, manifest)}",
    )
    report(stream, f"command: {' '.join(failing_command(result, manifest))}")
    output = (result.stderr or result.stdout).strip()
    report(stream, "cargo output:")
    report(stream, output or "(no output)")


def print_metrics(stream: typ.TextIO, total: int, failed: int, elapsed_ms: int) -> None:
    """Print the one machine-readable record for one validation run."""
    record = {
        "schema_version": RECEIPT_SCHEMA_VERSION,
        "total": total,
        "failed": failed,
        "elapsed_ms": elapsed_ms,
        "outcome": "failure" if failed else "success",
    }
    report(stream, METRICS_PREFIX + json.dumps(record, separators=(",", ":")))


def report_failed_validation(
    root: Path,
    failures: cabc.Sequence[tuple[Path, subprocess.CompletedProcess[str]]],
    evidence: CacheReceipt,
    elapsed_ms: int,
) -> int:
    """Report every failed manifest and return the failure exit code.

    Returns
    -------
    int
        One.
    """
    for manifest, result in failures:
        report_failure(sys.stderr, root, manifest, result)
    total = len(evidence.manifests)
    report(
        sys.stderr,
        f"{len(failures)} of {total} fixture cache validation(s) failed",
    )
    print_metrics(sys.stderr, total, len(failures), elapsed_ms)
    return 1


def write_validated_receipt(
    evidence: CacheReceipt,
    receipt_path: Path,
    elapsed_ms: int,
    invocation_pid: int | None,
) -> int:
    """Write the receipt and report success, or report the write failure.

    A supplied *invocation_pid* starts a detached watcher that removes the
    receipt when the owning `make` process exits, so a failed or interrupted
    run does not leave reusable evidence behind.

    Returns
    -------
    int
        Zero on success, one when the write failed.
    """
    try:
        write_receipt(evidence, receipt_path)
    except OSError as error:
        report(sys.stderr, f"fixture cache receipt could not be written: {error}")
        return 1
    if invocation_pid is not None and not _start_cleanup(receipt_path, invocation_pid):
        receipt_path.unlink(missing_ok=True)
        report(
            sys.stderr,
            "fixture cache receipt removed because its cleanup watcher could not start",
        )
        return 1
    total = len(evidence.manifests)
    report(sys.stdout, f"validated fixture package cache for {total} manifest(s)")
    print_metrics(sys.stdout, total, 0, elapsed_ms)
    return 0


def _start_cleanup(receipt_path: Path, invocation_pid: int) -> bool:
    """Start a detached watcher and wait for it to acknowledge readiness.

    A successful ``Popen`` only proves an interpreter started. The watcher
    writes *ready_path* after detaching and before its wait loop, so the owner
    waits for that acknowledgement or for the child to exit first.

    Returns
    -------
    bool
        True when the watcher acknowledged readiness, False otherwise.
    """
    script = Path(__file__).with_name("receipt_cleanup.py")
    ready_path = receipt_path.with_name(f"{receipt_path.name}.ready")
    ready_path.unlink(missing_ok=True)
    try:
        # The watcher must outlive this process; a context manager would wait
        # for it, so its ownership is deliberately detached.
        # pylint: disable-next=consider-using-with
        watcher = subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv from the repository.
            [
                sys.executable,
                str(script),
                "--parent-pid",
                str(invocation_pid),
                "--receipt",
                str(receipt_path),
                "--ready-path",
                str(ready_path),
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
    except OSError as error:
        report(
            sys.stderr,
            f"fixture cache cleanup watcher could not start: {error}",
        )
        return False
    return _await_ready(watcher, ready_path)


def _await_ready(watcher: subprocess.Popen[bytes], ready_path: Path) -> bool:
    """Return whether *watcher* acknowledged readiness before exiting.

    A watcher that never acknowledged is killed and reaped, so a failed launch
    leaves neither a usable receipt nor an unowned process.

    Returns
    -------
    bool
        True when the acknowledgement arrived while the child still ran.
    """
    deadline = time.monotonic() + CLEANUP_READY_TIMEOUT_SECONDS
    acknowledged = False
    while time.monotonic() < deadline:
        if ready_path.exists():
            acknowledged = watcher.poll() is None
            break
        if watcher.poll() is not None:
            break
        time.sleep(CLEANUP_READY_POLL_SECONDS)
    if not acknowledged and watcher.poll() is None:
        watcher.kill()
        watcher.wait()
    ready_path.unlink(missing_ok=True)
    return acknowledged
