"""Windows Job Object ownership for the gate's bounded child trees.

On POSIX the gate gives a child its own process group and signals the whole
group when the wall-clock bound expires. Windows has no equivalent group that
reaches every descendant, and killing only the direct child can leave a
descendant running while it still holds the captured stdout or stderr pipe.
Closing such a pipe during ``Popen`` cleanup can then wait for the blocked
reader, so the gate would hang instead of reporting its gate-error status.

This module owns the child through a Job Object instead. The child starts
suspended, joins the job before it can run, and is resumed only after the
assignment succeeds. Descendants it creates stay in the job unless they were
granted breakaway rights, so termination can enumerate every member, end each
one, and wait for the job to account for no active processes. Every wait is
bounded by the caller's grace period; a tree that cannot be confirmed gone is
reported, not waited for. The Win32 calls themselves live in
:mod:`public_api_win32`.
"""

import contextlib
import dataclasses
import subprocess  # ruff: ignore[suspicious-subprocess-import] - starts a fixed argv child; no shell.
import time
import typing as typ

from public_api_win32 import Kernel32, Win32Error
from public_api_win32_types import (
    CREATE_SUSPENDED,
    ERROR_INVALID_PARAMETER,
    ERROR_MORE_DATA,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
    SYNCHRONIZE,
    WAIT_OBJECT_0,
    WAIT_TIMEOUT,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

#: Initial number of process ids a drain asks the job to list.
_INITIAL_PID_CAPACITY = 64
#: Largest process-id buffer the drain grows to before reporting failure.
_MAX_PID_CAPACITY = 1 << 14
#: Rights needed to inspect, wait for, and terminate one job member.
_MEMBER_ACCESS = SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION


class WindowsJobError(OSError):
    """A Windows job operation could not be completed."""

    @staticmethod
    def closed_message() -> str:
        """Return the message for using a job whose handle is closed."""
        return "the Windows job handle is already closed"

    @staticmethod
    def oversized_list_message() -> str:
        """Return the message for a process list past the supported bound."""
        return "the Windows job process list exceeded the supported bound"

    @staticmethod
    def cleanup_failed_message(error: BaseException, failure: str) -> str:
        """Return a message combining *error* with cleanup *failure*."""
        return f"{error}; cleanup failed: {failure}"


@dataclasses.dataclass(frozen=True, slots=True)
class ReapBounds:
    """The grace period and polling interval for ending a Windows job.

    Attributes
    ----------
    grace_seconds : float
        How long termination waits for every member to exit.
    poll_seconds : float
        How long a drain pass sleeps while the job reports active processes.
    """

    grace_seconds: float
    poll_seconds: float


@dataclasses.dataclass(frozen=True, slots=True)
class _LimitChange:
    """Extended-limit changes applied to a job before or during a drain."""

    set_flags: int
    clear_flags: int = 0
    active_limit: int | None = None


def _change_limits(kernel: Kernel32, handle: int, change: _LimitChange) -> None:
    """Apply *change* to the extended limits of *handle*."""
    info = kernel.query_extended_limits(handle)
    basic = info.BasicLimitInformation
    basic.LimitFlags = (basic.LimitFlags | change.set_flags) & ~change.clear_flags
    if change.active_limit is not None:
        basic.ActiveProcessLimit = change.active_limit
    kernel.set_extended_limits(handle, info)


def _create_job(kernel: Kernel32, bounds: ReapBounds) -> WindowsJob:
    """Create a job that kills its members when its last handle closes."""
    handle = kernel.create_job_object()
    try:
        _change_limits(kernel, handle, _LimitChange(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE))
    except BaseException:
        kernel.close_handle(handle)
        raise
    return WindowsJob(handle, kernel, bounds)


class WindowsJob:
    """A job object owning one child and every descendant it starts."""

    def __init__(self, handle: int, kernel: Kernel32, bounds: ReapBounds) -> None:
        """Own *handle* using *kernel* within *bounds*."""
        self._handle: int | None = handle
        self._kernel = kernel
        self._bounds = bounds

    def close(self) -> None:
        """Close the job handle, triggering kill-on-close for any survivor."""
        handle, self._handle = self._handle, None
        if handle is not None:
            self._kernel.close_handle(handle)

    def assign_and_resume(self, pid: int) -> None:
        """Assign suspended process *pid* to the job and resume its threads.

        Raises
        ------
        WindowsJobError
            When the job is closed or the process cannot be assigned or
            resumed.
        """
        handle = self._handle
        if handle is None:
            raise WindowsJobError(WindowsJobError.closed_message())
        self._kernel.assign_process(handle, pid)
        self._kernel.resume_process(pid)

    def terminate(self, deadline: float) -> str | None:
        """End every member, returning why that could not be confirmed.

        Parameters
        ----------
        deadline : float
            The ``time.monotonic`` instant by which every member must be
            confirmed gone.

        Returns
        -------
        str | None
            ``None`` once no member is left running and the job accounts for
            no active process; otherwise a message describing the failure.
        """
        handle = self._handle
        if handle is None:
            return "the Windows job handle was already closed"
        try:
            self._forbid_new_members(handle)
            failure = self._drain(handle, deadline)
        except OSError as error:
            failure = str(error)
        if failure is not None:
            self._kernel.terminate_job(handle)
        return failure

    def _forbid_new_members(self, handle: int) -> None:
        """Clear breakaway rights and set a zero active-process limit."""
        _change_limits(
            self._kernel,
            handle,
            _LimitChange(
                set_flags=(
                    JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                ),
                clear_flags=(
                    JOB_OBJECT_LIMIT_BREAKAWAY_OK | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK
                ),
                active_limit=0,
            ),
        )

    def _drain(self, handle: int, deadline: float) -> str | None:
        """End every live member and wait for the job to report itself empty."""
        while True:
            live = self._live_members(handle)
            if live:
                failure = self._stop_live_members(live, deadline)
                if failure is not None:
                    return failure
                if time.monotonic() >= deadline:
                    return "the Windows job still had live processes at the deadline"
                continue
            active = self._active_process_count(handle)
            if active == 0:
                return None
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return (
                    "the Windows job still reported "
                    f"{active} active process(es) at the deadline"
                )
            time.sleep(min(self._bounds.poll_seconds, remaining))

    def _active_process_count(self, handle: int) -> int:
        """Return how many processes the job still accounts for as active."""
        return int(self._kernel.query_accounting(handle).ActiveProcesses)

    def _live_members(self, handle: int) -> list[int]:
        """Open handles for every job member that is still running."""
        live: list[int] = []
        try:
            for pid in self._job_process_ids(handle):
                member = self._open_live_member(handle, pid)
                if member is not None:
                    live.append(member)
        except BaseException:
            self._close_handles(live)
            raise
        return live

    def _job_process_ids(self, handle: int) -> list[int]:
        """List the job's processes, growing the buffer on ``ERROR_MORE_DATA``."""
        capacity = _INITIAL_PID_CAPACITY
        while True:
            try:
                pids = self._kernel.query_process_ids(handle, capacity)
            except Win32Error as error:
                if error.error != ERROR_MORE_DATA:
                    raise
            else:
                return pids
            if capacity >= _MAX_PID_CAPACITY:
                raise WindowsJobError(WindowsJobError.oversized_list_message())
            capacity = min(capacity * 2, _MAX_PID_CAPACITY)

    def _open_live_member(self, handle: int, pid: int) -> int | None:
        """Return an open handle when *pid* is still a live job member."""
        try:
            process = self._kernel.open_process(_MEMBER_ACCESS, pid)
        except Win32Error as error:
            if error.error == ERROR_INVALID_PARAMETER:
                return None
            raise
        try:
            is_live = self._kernel.is_process_in_job(process, handle) and (
                self._kernel.wait_for_single_object(process, 0) == WAIT_TIMEOUT
            )
        except BaseException:
            self._kernel.close_handle(process)
            raise
        if is_live:
            return process
        self._kernel.close_handle(process)
        return None

    def _stop_live_members(self, live: list[int], deadline: float) -> str | None:
        """Terminate and wait for each open member handle."""
        for member in live:
            self._kernel.terminate_process(member)
        signalled = True
        try:
            for member in live:
                remaining = max(0.0, deadline - time.monotonic())
                wait_ms = int(remaining * 1000)
                result = self._kernel.wait_for_single_object(member, wait_ms)
                if result != WAIT_OBJECT_0:
                    signalled = False
        finally:
            self._close_handles(live)
        if signalled:
            return None
        return "a process in the Windows job did not exit within the grace period"

    def _close_handles(self, handles: list[int]) -> None:
        """Close every process handle in *handles*."""
        for handle in handles:
            self._kernel.close_handle(handle)


def start_process(
    argv: cabc.Sequence[str],
    *,
    cwd: Path,
    env: cabc.Mapping[str, str],
    bounds: ReapBounds,
) -> tuple[subprocess.Popen[str], WindowsJob]:
    """Start *argv* suspended, assign it to a job, then resume it.

    Parameters
    ----------
    argv : collections.abc.Sequence[str]
        The fixed command and its arguments. No shell is involved.
    cwd : pathlib.Path
        The working directory for the child.
    env : collections.abc.Mapping[str, str]
        The complete environment for the child.
    bounds : ReapBounds
        The graceful bounds that later termination must respect.

    Returns
    -------
    tuple[subprocess.Popen[str], WindowsJob]
        The running child and the job that owns its descendants.

    Raises
    ------
    WindowsJobError
        When assignment fails and cleanup also fails, in which case the
        message carries both causes.

    Notes
    -----
    A failure to create the job, start the child, or assign or resume it is
    raised with its original error type; any child already started has been
    ended first.

    Windows resolves a batch launcher such as ``cargo.cmd`` through an
    intermediate ``cmd.exe``. Starting suspended and resuming only after the
    assignment keeps that launcher and every later descendant inside the job.
    """
    kernel = Kernel32()
    job = _create_job(kernel, bounds)
    try:
        process = _spawn_suspended(argv, cwd=cwd, env=env)
    except BaseException:
        job.close()
        raise
    try:
        job.assign_and_resume(process.pid)
    except BaseException as error:
        failure = _discard_suspended(process, job, bounds.grace_seconds)
        if failure is None:
            raise
        raise WindowsJobError(
            WindowsJobError.cleanup_failed_message(error, failure)
        ) from error
    return process, job


def _spawn_suspended(
    argv: cabc.Sequence[str],
    *,
    cwd: Path,
    env: cabc.Mapping[str, str],
) -> subprocess.Popen[str]:
    """Start *argv* suspended with captured pipes and no shell."""
    return subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        tuple(argv),
        cwd=cwd,
        env=dict(env),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        creationflags=CREATE_SUSPENDED,
    )


def _discard_suspended(
    process: subprocess.Popen[str], job: WindowsJob, grace_seconds: float
) -> str | None:
    """End a suspended child whose job assignment could not be completed."""
    job_failure = job.terminate(time.monotonic() + grace_seconds)
    job.close()
    if process.poll() is None:
        with contextlib.suppress(OSError):
            process.kill()
    try:
        process.wait(timeout=grace_seconds)
    except subprocess.TimeoutExpired:
        reason = f"process {process.pid} did not exit after its job assignment failed"
        return f"{job_failure}; {reason}" if job_failure else reason
    for stream in (process.stdout, process.stderr):
        if stream is not None:
            stream.close()
    return job_failure
