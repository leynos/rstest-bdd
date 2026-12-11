"""Tests for the Windows process-liveness probe.

`os.kill(pid, 0)` is not a liveness probe on Windows; the watcher opens the
process with `SYNCHRONIZE` and checks its wait state. A fake kernel32 exercises
each outcome on every platform, so the Windows branch is not skipped on the
Linux lane.
"""

import types
from unittest import mock

import receipt_cleanup
from receipt_cleanup import _windows_process_alive, process_alive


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
