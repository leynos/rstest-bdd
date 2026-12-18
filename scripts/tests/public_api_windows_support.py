"""Support fakes for the Windows job-ownership tests, on every platform.

``test_public_api_windows`` and its start-process companion drive the job
rules against these stand-ins instead of kernel32. Keeping them here lets both
test modules stay inside the repository's module-size limit and share one
definition of the scripted kernel and suspended-child fakes.
"""

import io
import typing as typ

import public_api_win32_types as win32_types
import public_api_windows as windows

if typ.TYPE_CHECKING:
    import subprocess

BREAKAWAY_FLAGS = (
    win32_types.JOB_OBJECT_LIMIT_BREAKAWAY_OK
    | win32_types.JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK
)
MEMBER_RIGHTS = (
    win32_types.SYNCHRONIZE
    | win32_types.PROCESS_TERMINATE
    | win32_types.PROCESS_QUERY_LIMITED_INFORMATION
)


class KernelSpy:
    """A scriptable kernel32 stand-in for the Windows job rules."""

    def __init__(self) -> None:
        """Start with an empty job and no injected failures."""
        self.created = 0
        self.create_handle = 55
        self.create_error: OSError | None = None
        self.limits = win32_types.JobObjectExtendedLimitInformation()
        self.limits.BasicLimitInformation.LimitFlags = BREAKAWAY_FLAGS
        self.limits_set: list[win32_types.JobObjectExtendedLimitInformation] = []
        self.query_limits_error: OSError | None = None
        self.set_limits_error: OSError | None = None
        self.assigned: list[tuple[int, int]] = []
        self.resumed: list[int] = []
        self.assign_error: OSError | None = None
        self.resume_error: OSError | None = None
        self.terminated_jobs: list[int] = []
        self.closed: list[int] = []
        self.terminated: list[int] = []
        self.pid_lists: list[list[int] | OSError] = [[]]
        self.capacities: list[int] = []
        self.open_handles: dict[int, int] = {}
        self.open_errors: dict[int, OSError] = {}
        self.open_calls: list[tuple[int, int]] = []
        self.in_job: dict[int, bool] = {}
        self.wait_results: dict[int, list[int | OSError]] = {}
        self.waits: list[tuple[int, int]] = []
        self.active_counts: list[int | OSError] = [0]

    def create_job_object(self) -> int:
        """Record the creation and answer the configured job handle."""
        self.created += 1
        if self.create_error is not None:
            raise self.create_error
        return self.create_handle

    def query_extended_limits(
        self, _handle: int
    ) -> win32_types.JobObjectExtendedLimitInformation:
        """Return the recorded extended limits or the injected failure."""
        if self.query_limits_error is not None:
            raise self.query_limits_error
        return self.limits

    def set_extended_limits(
        self, _handle: int, info: win32_types.JobObjectExtendedLimitInformation
    ) -> None:
        """Record the new limits or raise the injected failure."""
        if self.set_limits_error is not None:
            raise self.set_limits_error
        self.limits = info
        self.limits_set.append(info)

    def query_process_ids(self, _handle: int, capacity: int) -> list[int]:
        """Record the capacity and answer the next scripted list or failure."""
        self.capacities.append(capacity)
        item = self.pid_lists.pop(0)
        if isinstance(item, OSError):
            raise item
        return item

    def open_process(self, access: int, pid: int) -> int:
        """Record the open and answer the configured handle or failure."""
        self.open_calls.append((access, pid))
        if pid in self.open_errors:
            raise self.open_errors[pid]
        return self.open_handles[pid]

    def is_process_in_job(self, process: int, _job: int) -> bool:
        """Report the recorded membership of the opened process handle."""
        return self.in_job.get(process, False)

    def wait_for_single_object(self, handle: int, milliseconds: int) -> int:
        """Record the wait and answer the next scripted state or failure."""
        self.waits.append((handle, milliseconds))
        remaining = self.wait_results.get(handle, [])
        if not remaining:
            return win32_types.WAIT_OBJECT_0
        item = remaining.pop(0)
        if isinstance(item, OSError):
            raise item
        return item

    def terminate_process(self, handle: int) -> None:
        """Record the process handle asked to terminate, once."""
        if handle not in self.terminated:
            self.terminated.append(handle)

    def terminate_job(self, job: int) -> None:
        """Record the job asked to terminate as a backstop, once."""
        if job not in self.terminated_jobs:
            self.terminated_jobs.append(job)

    def close_handle(self, handle: int) -> bool:
        """Record the handle closed and report success."""
        if handle not in self.closed:
            self.closed.append(handle)
        return True

    def query_accounting(
        self, _handle: int
    ) -> win32_types.JobObjectBasicAccountingInformation:
        """Answer the next scripted active-process count or failure."""
        item = self.active_counts.pop(0)
        if isinstance(item, OSError):
            raise item
        info = win32_types.JobObjectBasicAccountingInformation()
        info.ActiveProcesses = item
        return info

    def assign_process(self, job: int, pid: int) -> None:
        """Record the assignment or raise the injected failure."""
        if self.assign_error is not None:
            raise self.assign_error
        self.assigned.append((job, pid))

    def resume_process(self, pid: int) -> None:
        """Record the resume or raise the injected failure."""
        if self.resume_error is not None:
            raise self.resume_error
        self.resumed.append(pid)


class ScriptedProcess:
    """A stand-in Popen for the suspended-child cleanup rules."""

    def __init__(
        self,
        pid: int = 321,
        *,
        poll_result: int | None = None,
        wait_error: Exception | None = None,
        kill_error: OSError | None = None,
    ) -> None:
        """Record the pid, poll answer, and failures the case needs."""
        self.pid = pid
        self.stdout: io.StringIO = io.StringIO()
        self.stderr: io.StringIO = io.StringIO()
        self.returncode: int | None = None
        self.poll_result = poll_result
        self.wait_error = wait_error
        self.kill_error = kill_error
        self.killed = False
        self.timeouts: list[float] = []
        self.polls = 0

    def poll(self) -> int | None:
        """Record the poll and return the scripted result."""
        self.polls += 1
        return self.poll_result

    def kill(self) -> None:
        """Record the kill or raise the injected failure."""
        if self.kill_error is not None:
            raise self.kill_error
        self.killed = True
        self.returncode = 1

    def wait(self, timeout: float) -> int:
        """Record the timeout and finish or raise the injected failure."""
        self.timeouts.append(timeout)
        if self.wait_error is not None:
            raise self.wait_error
        self.returncode = 1
        return 1


def make_bounds(grace: float = 10.0, poll: float = 0.01) -> windows.ReapBounds:
    """Return job bounds with short values suitable for tests."""
    return windows.ReapBounds(grace, poll)


def as_process(scripted: ScriptedProcess) -> subprocess.Popen[str]:
    """Return *scripted* typed as the Popen the job rules expect."""
    return typ.cast("subprocess.Popen[str]", scripted)


def live_member(spy: KernelSpy, pid: int, handle: int) -> None:
    """Register *pid* as a live member reached through *handle*."""
    spy.open_handles[pid] = handle
    spy.in_job[handle] = True
    spy.wait_results[handle] = [win32_types.WAIT_TIMEOUT]
