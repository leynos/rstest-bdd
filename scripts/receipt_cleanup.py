#!/usr/bin/env python3
"""Remove a fixture-cache receipt when its owning make invocation exits.

The receipt is scoped to one ``make test`` invocation. ``make`` removes it after
a successful recipe, but a failed or interrupted recipe skips that line. The
validation owner starts this watcher after writing the receipt; it polls the
owning make process and unlinks the receipt when that process disappears. The
receipt's invocation token already makes a leftover file unusable by a later
run, so this is defence in depth and keeps the target directory clean.

The watcher is started in its own session and ignores interactive signals, so a
Ctrl-C that ends ``make`` does not end the cleanup with it. A lifetime bound
stops it from outliving a lost parent indefinitely.

When the owner supplies ``--ready-path``, the watcher writes that file after
detaching and before the wait loop. The owner treats the acknowledgement, not a
successful interpreter launch, as proof that cleanup is running.

Usage::

    scripts/receipt_cleanup.py --parent-pid PID --receipt PATH [--ready-path PATH]

Exit codes: 0 when the receipt was removed or the parent was already gone.
"""

import argparse
import contextlib
import ctypes
import dataclasses
import os
import signal
import time
import typing as typ
from pathlib import Path

from fixture_cache_ready import CLEANUP_READY_MARKER

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc

#: Stop polling after this long, even if the parent PID appears alive.
DEFAULT_LIFETIME_SECONDS = 24 * 60 * 60

#: How often the parent process is checked.
POLL_SECONDS = 1.0


def _windows_process_alive(pid: int) -> bool:
    """Probe *pid* with the Win32 wait API.

    ``os.kill(pid, 0)`` is not a POSIX-style liveness probe on Windows: signal
    zero can send a console control event. Opening the process with
    ``SYNCHRONIZE`` and testing its wait state is the documented probe.

    Returns
    -------
    bool
        True while the process exists and has not exited.
    """
    synchronize = 0x00100000
    wait_timeout = 0x00000102
    # WinDLL is Windows-only, so the attribute is looked up at call time
    # without upsetting the Linux type-check.
    kernel32 = ctypes.__dict__["WinDLL"]("kernel32", use_last_error=True)
    kernel32.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    kernel32.OpenProcess.restype = ctypes.c_void_p
    kernel32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    kernel32.WaitForSingleObject.restype = ctypes.c_uint32
    kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
    handle = kernel32.OpenProcess(synchronize, 0, pid)
    if not handle:
        return False
    try:
        return kernel32.WaitForSingleObject(handle, 0) == wait_timeout
    finally:
        kernel32.CloseHandle(handle)


def process_alive(pid: int) -> bool:
    """Return whether *pid* names a live process.

    Returns
    -------
    bool
        False only when the OS reports that the process does not exist.
    """
    if os.name == "nt":
        return _windows_process_alive(pid)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def unlink_receipt(path: Path) -> None:
    """Remove *path* if it exists."""
    path.unlink(missing_ok=True)


@dataclasses.dataclass(frozen=True, slots=True)
class Watcher:
    """The inputs and effects one cleanup watch depends on.

    Grouping them keeps the wait loop inside the argument budget and lets tests
    drive the clock, sleep, liveness probe, and unlink directly.
    """

    parent_pid: int
    receipt_path: Path
    is_alive: cabc.Callable[[int], bool]
    clock: cabc.Callable[[], float]
    sleep: cabc.Callable[[float], None]
    unlink: cabc.Callable[[Path], None]
    lifetime_seconds: float


def watch(watcher: Watcher) -> None:
    """Wait for the parent to exit, then remove the receipt.

    The loop polls until the parent disappears or the lifetime expires, then
    unlinks the receipt. Removing an absent file is a no-op, so a successful
    recipe's own cleanup does not race this one.
    """
    deadline = watcher.clock() + watcher.lifetime_seconds
    while watcher.clock() < deadline:
        if not watcher.is_alive(watcher.parent_pid):
            watcher.unlink(watcher.receipt_path)
            return
        watcher.sleep(POLL_SECONDS)
    watcher.unlink(watcher.receipt_path)


def production_watcher(
    parent_pid: int, receipt_path: Path, lifetime_seconds: float
) -> Watcher:
    """Return a watcher wired to the real process and filesystem effects."""
    return Watcher(
        parent_pid=parent_pid,
        receipt_path=receipt_path,
        is_alive=process_alive,
        clock=time.monotonic,
        sleep=time.sleep,
        unlink=unlink_receipt,
        lifetime_seconds=lifetime_seconds,
    )


def _detach() -> None:
    """Detach from the terminal and ignore interactive stop signals.

    ``setsid`` is POSIX-only; on Windows the launcher's new process group is
    the only detachment available, and the watcher still polls normally.
    """
    for name in ("SIGINT", "SIGTERM", "SIGHUP"):
        signum = getattr(signal, name, None)
        if signum is not None:
            with contextlib.suppress(OSError, ValueError):
                signal.signal(signum, signal.SIG_IGN)
    # The launcher already put us in a new session; failure to repeat it is
    # harmless.
    if hasattr(os, "setsid"):
        with contextlib.suppress(OSError):
            os.setsid()


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse the watcher's command-line arguments.

    Returns
    -------
    argparse.Namespace
        The parent PID, receipt path, lifetime, and readiness path.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--parent-pid", type=int, required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument(
        "--lifetime-seconds",
        type=float,
        default=DEFAULT_LIFETIME_SECONDS,
    )
    parser.add_argument("--ready-path", type=Path, default=None)
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """Watch for the parent's exit and remove the receipt."""
    args = parse_args(argv)
    _detach()
    if args.ready_path is not None:
        # The owner treats this file as proof the wait loop is about to run;
        # write it only after detaching so a failed detach cannot acknowledge.
        args.ready_path.write_text(CLEANUP_READY_MARKER, encoding="utf-8")
    watch(production_watcher(args.parent_pid, args.receipt, args.lifetime_seconds))
    return 0


if __name__ == "__main__":  # pragma: no cover - process entry point
    raise SystemExit(main())
