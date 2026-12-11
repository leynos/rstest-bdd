#!/usr/bin/env python3
"""Persist the fixture-cache receipt and run its cleanup watcher.

This module owns the effects the owner composes after validation: the atomic
receipt write, the receipt removal after a failed cleanup launch, and the
detached watcher that removes the receipt with the owning make process. The
launcher and the clock and sleep functions are injected so tests need no real
child or wall-clock delay; rendering the outcome stays in
``fixture_cache_reporting.py``.
"""

import collections.abc as cabc
import dataclasses
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the launcher runs the repository's own watcher.
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_ready import CLEANUP_READY_MARKER
from fixture_cache_receipt_io import write_receipt
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    from fixture_cache_context import Clock, Runner
    from fixture_cache_receipt import CacheReceipt

#: How long the owner waits for the watcher's readiness acknowledgement.
CLEANUP_READY_TIMEOUT_SECONDS = 10.0

#: How often the owner checks for the acknowledgement or a child exit.
CLEANUP_READY_POLL_SECONDS = 0.05

#: A process launcher; the production default is :class:`subprocess.Popen`.
type ProcessLauncher = cabc.Callable[..., subprocess.Popen[bytes]]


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


@dataclasses.dataclass(frozen=True, slots=True)
class CleanupEffects:
    """The process launcher, clock, and sleep the cleanup wait uses."""

    launcher: ProcessLauncher = subprocess.Popen
    clock: cabc.Callable[[], float] = time.monotonic
    sleep: cabc.Callable[[float], None] = time.sleep


#: The production launcher, clock, and sleep.
PRODUCTION_CLEANUP_EFFECTS = CleanupEffects()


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
