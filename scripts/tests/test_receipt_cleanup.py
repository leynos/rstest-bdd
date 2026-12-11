"""Unit and process-boundary tests for the receipt cleanup watcher.

`make` removes the fixture-cache receipt after a successful suite, but a failed
or interrupted recipe skips that line. The validation owner starts a detached
watcher that removes the receipt when the owning make process disappears. The
in-process tests drive the wait loop with fake effects; the process test proves
that a real watcher survives the parent's termination and unlinks the file.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the process test runs this repository's own scripts.
import sys
import time
from pathlib import Path

import pytest
from fixture_cache_ready import CLEANUP_READY_MARKER
from receipt_cleanup import (
    DEFAULT_LIFETIME_SECONDS,
    POLL_SECONDS,
    Watcher,
    _detach,
    main,
    parse_args,
    process_alive,
    unlink_receipt,
    watch,
)

SYSTEM_CLEANUP = Path(__file__).resolve().parents[1] / "receipt_cleanup.py"


class FakeEffects:
    """The clock, sleep, liveness, and unlink effects of one watch."""

    def __init__(self, alive_calls: list[bool]) -> None:
        """Start at a fixed time with a scripted liveness sequence."""
        self.now = 100.0
        self.alive_calls = alive_calls
        self.alive_index = 0
        self.removed: list[Path] = []
        self.sleeps = 0

    def sleep(self, seconds: float) -> None:
        """Advance the fake clock."""
        self.sleeps += 1
        self.now += seconds

    def is_alive(self, _pid: int) -> bool:
        """Return the next scripted liveness answer."""
        index = min(self.alive_index, len(self.alive_calls) - 1)
        self.alive_index += 1
        return self.alive_calls[index]


def watcher_for(effects: FakeEffects, lifetime: float = 10.0) -> Watcher:
    """Return a watcher wired to *effects*."""
    return Watcher(
        parent_pid=4242,
        receipt_path=Path("receipt.json"),
        is_alive=effects.is_alive,
        clock=lambda: effects.now,
        sleep=effects.sleep,
        unlink=effects.removed.append,
        lifetime_seconds=lifetime,
    )


def test_a_dead_parent_removes_the_receipt_after_one_poll() -> None:
    """The watcher stops as soon as the parent is gone."""
    effects = FakeEffects([True, False])

    watch(watcher_for(effects))

    assert effects.removed == [Path("receipt.json")], (
        "a dead parent must remove the receipt"
    )
    assert effects.sleeps == 1, "the watcher polls once between clock checks"


def test_an_endless_parent_removes_the_receipt_at_the_lifetime_bound() -> None:
    """A lost parent cannot leave the watcher running forever."""
    effects = FakeEffects([True])

    watch(watcher_for(effects, lifetime=2 * POLL_SECONDS))

    assert effects.removed == [Path("receipt.json")], (
        "the lifetime bound must still remove the receipt"
    )
    assert effects.sleeps == 2, "the watcher polls until its deadline"


def test_the_default_lifetime_is_a_day() -> None:
    """The production default is bounded and documented."""
    assert DEFAULT_LIFETIME_SECONDS == 24 * 60 * 60, (
        "the watcher must not run without a bound"
    )


def test_unlinking_an_absent_receipt_is_a_no_op(tmp_path: Path) -> None:
    """A successful make's own cleanup must not race the watcher."""
    receipt = tmp_path / "receipt.json"

    unlink_receipt(receipt)

    assert not receipt.exists(), "unlinking an absent receipt must not raise"


def terminate_and_wait(process: subprocess.Popen[bytes]) -> None:
    """Terminate *process* if it still runs, then reap it."""
    if process.poll() is None:
        process.kill()
    process.wait()


@pytest.mark.skipif(os.name == "nt", reason="POSIX process semantics")
def test_a_real_watcher_removes_the_receipt_when_its_parent_exits(
    tmp_path: Path,
) -> None:
    """The process boundary: a terminated parent's receipt disappears."""
    receipt = tmp_path / "receipt.json"
    receipt.write_text("{}\n", encoding="utf-8")
    with contextlib.ExitStack() as stack:
        parent = stack.enter_context(
            subprocess.Popen([
                sys.executable,
                "-c",
                "import time; time.sleep(60)",
            ])
        )
        # Register teardown before the watcher launch can fail; otherwise the
        # parent's context manager would wait out its 60-second sleep.
        stack.callback(terminate_and_wait, parent)
        watcher = stack.enter_context(
            subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed interpreter argv.
                [
                    sys.executable,
                    str(SYSTEM_CLEANUP),
                    "--parent-pid",
                    str(parent.pid),
                    "--receipt",
                    str(receipt),
                    "--lifetime-seconds",
                    "60",
                ],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        )
        stack.callback(terminate_and_wait, watcher)

        parent.terminate()
        parent.wait(timeout=10)
        deadline = time.monotonic() + 10
        while receipt.exists() and time.monotonic() < deadline:
            time.sleep(0.1)
        assert not receipt.exists(), (
            "the watcher must remove the receipt after its parent exits"
        )


def marker_written(ready: Path) -> bool:
    """Return whether *ready* holds the complete shared marker."""
    try:
        return ready.read_text(encoding="utf-8") == CLEANUP_READY_MARKER
    except OSError, UnicodeDecodeError:
        return False


def test_the_real_watcher_writes_the_shared_marker(tmp_path: Path) -> None:
    """The readiness file carries exactly the marker the owner accepts."""
    receipt = tmp_path / "receipt.json"
    receipt.write_text("{}\n", encoding="utf-8")
    ready = tmp_path / "receipt.json.ready"
    with subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed interpreter argv.
        [
            sys.executable,
            str(SYSTEM_CLEANUP),
            "--parent-pid",
            str(os.getpid()),
            "--receipt",
            str(receipt),
            "--ready-path",
            str(ready),
            "--lifetime-seconds",
            "60",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ) as watcher:
        try:
            deadline = time.monotonic() + 10
            while not marker_written(ready) and time.monotonic() < deadline:
                time.sleep(0.1)
            assert marker_written(ready), "the watcher must write its readiness marker"
            assert ready.read_text(encoding="utf-8") == CLEANUP_READY_MARKER, (
                "the owner must accept exactly the shared marker"
            )
        finally:
            terminate_and_wait(watcher)


def test_process_alive_reports_the_current_process() -> None:
    """The liveness probe accepts a process this user owns."""
    assert process_alive(os.getpid()), "the current process must be alive"


@pytest.mark.skipif(os.name == "nt", reason="POSIX process semantics")
def test_process_alive_reports_a_terminated_child() -> None:
    """A process that has exited is reported as gone."""
    with subprocess.Popen([
        sys.executable,
        "-c",
        "import time; time.sleep(60)",
    ]) as child:
        try:
            child.terminate()
            child.wait(timeout=10)
            assert not process_alive(child.pid), "a reaped child must be dead"
        finally:
            if child.poll() is None:
                child.kill()


@pytest.mark.skipif(os.name == "nt", reason="POSIX signal semantics")
def test_process_alive_treats_permission_denied_as_alive(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A process this user cannot signal still exists."""

    def denied(_pid: int, _signal: int) -> None:
        """Raise as a process this user cannot signal."""
        raise PermissionError

    monkeypatch.setattr("receipt_cleanup.os.kill", denied)

    assert process_alive(1), "a permission-denied probe must count as alive"


def test_parse_args_defaults_the_lifetime(tmp_path: Path) -> None:
    """The CLI accepts the required inputs and defaults the lifetime."""
    args = parse_args([
        "--parent-pid",
        "1",
        "--receipt",
        str(tmp_path / "receipt.json"),
    ])

    assert args.parent_pid == 1, "the parent PID must be parsed"
    assert args.lifetime_seconds == DEFAULT_LIFETIME_SECONDS, (
        "the lifetime must default to the bounded value"
    )
    assert args.ready_path is None, "readiness is optional outside the owner"


def test_parse_args_requires_its_inputs() -> None:
    """The watcher cannot run without a parent and a receipt."""
    with pytest.raises(SystemExit):
        parse_args([])


def test_main_runs_a_production_watcher(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """The CLI detaches, acknowledges readiness, and runs the watch loop."""
    seen: list[Watcher] = []
    monkeypatch.setattr("receipt_cleanup._detach", lambda: None)
    monkeypatch.setattr("receipt_cleanup.watch", seen.append)
    receipt = tmp_path / "receipt.json"
    ready = tmp_path / "receipt.json.ready"

    status = main([
        "--parent-pid",
        "1",
        "--receipt",
        str(receipt),
        "--lifetime-seconds",
        "5",
        "--ready-path",
        str(ready),
    ])

    assert status == 0, "a normal run must exit zero"
    assert ready.exists(), "the watcher must acknowledge readiness before polling"
    assert len(seen) == 1, "main must build exactly one watcher"
    assert seen[0].parent_pid == 1, "the watcher must monitor the given PID"
    assert seen[0].receipt_path == receipt, "the watcher must target the receipt"
    assert seen[0].lifetime_seconds == 5, "the lifetime must reach the watcher"


@pytest.mark.skipif(os.name == "nt", reason="os.setsid is POSIX-only")
def test_detach_ignores_signals_and_tolerates_a_failed_setsid(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A detached watcher survives the terminal and a repeated setsid."""
    handled: list[int] = []
    setsid_calls: list[None] = []
    monkeypatch.setattr(
        signal, "signal", lambda signum, _handler: handled.append(signum)
    )

    def fail_setsid() -> None:
        """Record the attempt and raise as an existing session leader."""
        setsid_calls.append(None)
        raise OSError

    monkeypatch.setattr(os, "setsid", fail_setsid)

    _detach()

    assert len(handled) == 3, "the watcher must ignore interrupt, term, and hup"
    assert setsid_calls, "detaching must attempt to start a new session"
