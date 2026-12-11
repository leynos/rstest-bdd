#!/usr/bin/env python3
"""Run and report the fixture-cache validation's effects.

This module owns the effect boundary: spawning the locked offline Cargo
command, persisting the receipt, starting and awaiting the cleanup watcher, and
rendering the progress, failure, and metrics records. Deciding what evidence to
record lives in ``fixture_cache_receipt.py``; the owner and setup orchestration
live in ``validate_fixture_cache.py`` and ``fixture_cache_setup.py``.
"""

import collections.abc as cabc
import dataclasses
import json
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the failure path reports Cargo's captured result.
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_ready import CLEANUP_READY_MARKER
from fixture_cache_receipt import RECEIPT_SCHEMA_VERSION, CacheReceipt
from fixture_cache_receipt_io import write_receipt
from fixture_lockfile_cargo import cargo_offline_fetch_command
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    from fixture_cache_context import Clock, Runner

#: Prefix of the one machine-readable validation record a run emits.
METRICS_PREFIX = "fixture-cache-validation-metrics: "

#: How long the owner waits for the watcher's readiness acknowledgement.
CLEANUP_READY_TIMEOUT_SECONDS = 10.0

#: How often the owner checks for the acknowledgement or a child exit.
CLEANUP_READY_POLL_SECONDS = 0.05

#: A process launcher; the production default is :class:`subprocess.Popen`.
type ProcessLauncher = cabc.Callable[..., subprocess.Popen[bytes]]


@dataclasses.dataclass(frozen=True, slots=True)
class CleanupEffects:
    """The process launcher, clock, and sleep the cleanup wait uses."""

    launcher: ProcessLauncher = subprocess.Popen
    clock: cabc.Callable[[], float] = time.monotonic
    sleep: cabc.Callable[[float], None] = time.sleep


#: The production launcher, clock, and sleep.
PRODUCTION_CLEANUP_EFFECTS = CleanupEffects()


def display_path(root: Path, manifest: Path) -> str:
    """Return *manifest* relative to *root* when possible, for reports."""
    try:
        return manifest.relative_to(root).as_posix()
    except ValueError:
        return str(manifest)


def report(stream: typ.TextIO, message: str) -> None:
    """Write one progress or failure line to *stream*."""
    print(message, file=stream, flush=True)


@dataclasses.dataclass(frozen=True, slots=True)
class ValidationFailure:
    """One manifest that could not be validated.

    A failed process carries its captured result; an evidence or launch
    failure carries only a message, so non-process failures never masquerade
    as Cargo invocations.
    """

    manifest: Path
    message: str = ""
    result: subprocess.CompletedProcess[str] | None = None


def run_validation(runner: Runner, manifest: Path) -> ValidationFailure | None:
    """Run *runner* for *manifest*, returning a typed failure or None.

    The validation loop visits every manifest, so one Cargo that cannot start
    is that manifest's failure rather than an aborted run.

    Returns
    -------
    ValidationFailure | None
        The process failure, or None when the fetch succeeded.
    """
    try:
        result = runner(manifest)
    except FixtureLockfileError as error:
        return ValidationFailure(manifest, message=str(error))
    if result.returncode != 0:
        return ValidationFailure(manifest, result=result)
    return None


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


def _failure_banner(root: Path, manifest: Path) -> str:
    """Return the one failure heading for *manifest*."""
    return f"failed to validate fixture package cache: {display_path(root, manifest)}"


def report_failure(
    stream: typ.TextIO,
    root: Path,
    manifest: Path,
    result: subprocess.CompletedProcess[str],
) -> None:
    """Report one failed manifest with the command and Cargo's output."""
    report(stream, _failure_banner(root, manifest))
    report(stream, f"command: {' '.join(failing_command(result, manifest))}")
    output = (result.stderr or result.stdout).strip()
    report(stream, "cargo output:")
    report(stream, output or "(no output)")


def report_validation_failure(
    stream: typ.TextIO, root: Path, failure: ValidationFailure
) -> None:
    """Report one typed validation failure without inventing a process result."""
    if failure.result is not None:
        report_failure(stream, root, failure.manifest, failure.result)
        return
    report(stream, _failure_banner(root, failure.manifest))
    report(stream, failure.message or "(no failure detail)")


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
    failures: cabc.Sequence[ValidationFailure],
    evidence: CacheReceipt,
    elapsed_ms: int,
) -> int:
    """Report every failed manifest and return the failure exit code.

    Returns
    -------
    int
        One.
    """
    for failure in failures:
        report_validation_failure(sys.stderr, root, failure)
    total = len(evidence.manifests)
    report(
        sys.stderr,
        f"{len(failures)} of {total} fixture cache validation(s) failed",
    )
    print_metrics(sys.stderr, total, len(failures), elapsed_ms)
    return 1


def persist_receipt(evidence: CacheReceipt, receipt_path: Path) -> OSError | None:
    """Write the receipt atomically, returning the write error if any."""
    try:
        write_receipt(evidence, receipt_path)
    except OSError as error:
        return error
    return None


def unlink_receipt(receipt_path: Path) -> None:
    """Remove the receipt if it exists."""
    receipt_path.unlink(missing_ok=True)


def launch_cleanup(
    receipt_path: Path,
    invocation_pid: int,
    effects: CleanupEffects = PRODUCTION_CLEANUP_EFFECTS,
) -> bool:
    """Start a detached watcher and await its readiness acknowledgement.

    A successful launch only proves an interpreter started. The watcher writes
    *ready_path* after detaching and before its wait loop, so the owner waits
    for the complete marker or for the child to exit first. The launcher and
    the clock and sleep effects are injected so tests need no real child or
    wall-clock delay.

    Returns
    -------
    bool
        True when the watcher acknowledged readiness, False otherwise.
    """
    script = Path(__file__).with_name("receipt_cleanup.py")
    ready_path = receipt_path.with_name(f"{receipt_path.name}.ready")
    try:
        ready_path.unlink(missing_ok=True)
    except OSError:
        return False
    try:
        # The watcher must outlive this process; a context manager would wait
        # for it, so its ownership is deliberately detached.
        # pylint: disable-next=consider-using-with
        watcher = effects.launcher(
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
    except OSError:
        return False
    return _await_ready(watcher, ready_path, effects.clock, effects.sleep)


def _await_ready(
    watcher: subprocess.Popen[bytes],
    ready_path: Path,
    clock: Clock,
    sleep: cabc.Callable[[float], None],
) -> bool:
    """Return whether *watcher* acknowledged readiness before exiting.

    An incomplete or empty readiness file stays pending until the deadline. A
    watcher that never acknowledged is killed and reaped, so a failed launch
    leaves neither a usable receipt nor an unowned process.

    Returns
    -------
    bool
        True when the complete marker arrived while the child still ran.
    """
    deadline = clock() + CLEANUP_READY_TIMEOUT_SECONDS
    acknowledged = False
    while clock() < deadline:
        if _ready_marker_present(ready_path):
            acknowledged = watcher.poll() is None
            break
        if watcher.poll() is not None:
            break
        sleep(CLEANUP_READY_POLL_SECONDS)
    if not acknowledged and watcher.poll() is None:
        watcher.kill()
        watcher.wait()
    ready_path.unlink(missing_ok=True)
    return acknowledged


def _ready_marker_present(ready_path: Path) -> bool:
    """Return whether *ready_path* holds the complete readiness marker."""
    try:
        return ready_path.read_text(encoding="utf-8") == CLEANUP_READY_MARKER
    except OSError, UnicodeDecodeError:
        return False


def report_receipt_write_failure(error: OSError) -> None:
    """Report that the receipt could not be written."""
    report(sys.stderr, f"fixture cache receipt could not be written: {error}")


def report_cleanup_failure() -> None:
    """Report that the receipt was removed because cleanup could not start."""
    report(
        sys.stderr,
        "fixture cache receipt removed because its cleanup watcher could not start",
    )


def report_validation_success(evidence: CacheReceipt, elapsed_ms: int) -> None:
    """Report the validated manifest count and the one metrics record."""
    total = len(evidence.manifests)
    report(sys.stdout, f"validated fixture package cache for {total} manifest(s)")
    print_metrics(sys.stdout, total, 0, elapsed_ms)
