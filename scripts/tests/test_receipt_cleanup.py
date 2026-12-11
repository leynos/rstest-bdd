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
import types
from pathlib import Path
from unittest import mock

import pytest
import receipt_cleanup
from receipt_cleanup import (
    DEFAULT_LIFETIME_SECONDS,
    POLL_SECONDS,
    Watcher,
    _detach,
    _windows_process_alive,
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


class FakeKernel32:
    """A stand-in for the Win32 functions the Windows probe calls."""

    def __init__(self, handle: int, wait_result: int) -> None:
        """Answer OpenProcess with *handle* and the wait call with *wait_result*."""
        self.wait_result = wait_result
        self.opened: list[int] = []
        self.closed: list[int] = []

        def open_process(_access: object, _inherit: object, pid: int) -> int:
            """Record the probed PID and answer the configured handle."""
            self.opened.append(pid)
            return handle

        def wait_for_single_object(_handle: object, _milliseconds: object) -> int:
            """Answer the configured wait state."""
            return wait_result

        def close_handle(handle_value: int) -> None:
            """Record the closed handle."""
            self.closed.append(handle_value)

        # Instance-assigned functions keep the argtypes attributes the probe
        # sets on them; a bound method would reject those assignments.
        self.OpenProcess = open_process
        self.WaitForSingleObject = wait_for_single_object
        self.CloseHandle = close_handle


def fake_ctypes(kernel32: FakeKernel32) -> types.SimpleNamespace:
    """Return a ctypes stand-in whose WinDLL answers *kernel32*."""
    return types.SimpleNamespace(
        c_uint32=object,
        c_int=object,
        c_void_p=object,
        WinDLL=lambda *_args, **_kwargs: kernel32,
    )


def test_the_windows_probe_reports_an_unopenable_process() -> None:
    """A null process handle means the process is gone."""
    kernel32 = FakeKernel32(handle=0, wait_result=0)

    with mock.patch.object(receipt_cleanup, "ctypes", fake_ctypes(kernel32)):
        alive = _windows_process_alive(4242)

    assert not alive, "an unopenable process must be reported as gone"
    assert kernel32.opened == [4242], "the probe must open the requested PID"
    assert not kernel32.closed, "a null handle must not be closed"


def test_the_windows_probe_reports_a_live_process() -> None:
    """A wait timeout means the process still runs, and the handle is closed."""
    kernel32 = FakeKernel32(handle=7, wait_result=0x00000102)

    with mock.patch.object(receipt_cleanup, "ctypes", fake_ctypes(kernel32)):
        alive = _windows_process_alive(4242)

    assert alive, "a wait timeout must report a live process"
    assert kernel32.closed == [7], "the probe must close the process handle"


def test_the_windows_probe_reports_an_exited_process() -> None:
    """A signalled wait means the process has exited."""
    kernel32 = FakeKernel32(handle=7, wait_result=0)

    with mock.patch.object(receipt_cleanup, "ctypes", fake_ctypes(kernel32)):
        alive = _windows_process_alive(4242)

    assert not alive, "a signalled wait must report an exit"
    assert kernel32.closed == [7], "the probe must close the process handle"


def test_process_alive_uses_the_windows_probe_on_windows() -> None:
    """Windows liveness goes through the Win32 probe, not ``os.kill``."""
    seen: list[int] = []

    def windows_probe(pid: int) -> bool:
        """Record the probe and answer for PID 7."""
        seen.append(pid)
        return pid == 7

    with (
        mock.patch.object(receipt_cleanup.os, "name", "nt"),
        mock.patch.object(receipt_cleanup, "_windows_process_alive", windows_probe),
    ):
        assert process_alive(7), "the Windows probe must decide liveness"
        assert not process_alive(8), "the Windows probe's answer must be returned"

    assert seen == [7, 8], "every probe must reach the Windows implementation"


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
