"""Unit tests for the Windows job ownership rules, on every platform.

The rules normally run against kernel32 through :class:`public_api_win32`.
These cases substitute a scriptable kernel spy so the job lifecycle, the drain
loop, its error backstops, and the suspended-child cleanup are all exercised on
the Linux coverage lane as well as on Windows.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - tests the gate's own child seam.
import time
import typing as typ

if typ.TYPE_CHECKING:
    import io

import public_api_win32_types as win32_types
import public_api_windows as windows
import pytest
from public_api_windows_support import (
    BREAKAWAY_FLAGS,
    MEMBER_RIGHTS,
    KernelSpy,
    ScriptedProcess,
    as_process,
    live_member,
    make_bounds,
)


def test_create_job_sets_kill_on_close_and_closes_on_failure() -> None:
    """A new job keeps kill-on-close, and a failed setup closes its handle."""
    spy = KernelSpy()
    job = windows._create_job(typ.cast("windows.Kernel32", spy), make_bounds())
    flags = spy.limits.BasicLimitInformation.LimitFlags
    assert flags & win32_types.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, (
        "the job must terminate its members when its handle closes"
    )
    assert not spy.closed, "a successfully created job stays open"
    job.close()
    job.close()
    assert spy.closed == [55], "closing twice must close the handle once"

    failing = KernelSpy()
    failing.set_limits_error = windows.Win32Error("SetInformationJobObject", 5)
    with pytest.raises(windows.Win32Error):
        windows._create_job(typ.cast("windows.Kernel32", failing), make_bounds())
    assert failing.closed == [55], "a failed setup must close its new handle"

    uncreated = KernelSpy()
    uncreated.create_error = windows.Win32Error("CreateJobObjectW", 5)
    with pytest.raises(windows.Win32Error):
        windows._create_job(typ.cast("windows.Kernel32", uncreated), make_bounds())
    assert not uncreated.closed, "a failed creation has no handle to close"


def test_closed_jobs_report_themselves_for_assignment_and_termination() -> None:
    """A closed job refuses both operations without calling kernel32."""
    spy = KernelSpy()
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    job.close()
    with pytest.raises(windows.WindowsJobError, match="already closed"):
        job.assign_and_resume(321)
    assert job.terminate(time.monotonic() + 1.0) == (
        "the Windows job handle was already closed"
    ), "termination of a closed job must be reported"
    assert not spy.assigned, "a closed job must not assign"
    assert not spy.resumed, "a closed job must not resume"
    assert not spy.terminated_jobs, "a closed job must not terminate a job"


def test_assign_and_resume_assigns_before_resuming() -> None:
    """The suspended process is assigned first and then resumed."""
    spy = KernelSpy()
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    job.assign_and_resume(321)
    assert spy.assigned == [(55, 321)], "the process must be assigned to the job"
    assert spy.resumed == [321], "the assigned process must then be resumed"


@pytest.mark.parametrize("failing", ["assign", "resume"])
def test_assign_and_resume_reports_each_failure(failing: str) -> None:
    """An assignment or resume failure is propagated to the starter."""
    spy = KernelSpy()
    error = windows.Win32Error("call", 5)
    if failing == "assign":
        spy.assign_error = error
    else:
        spy.resume_error = error
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    with pytest.raises(windows.Win32Error) as raised:
        job.assign_and_resume(321)
    assert raised.value is error, "the kernel32 failure must be propagated"
    if failing == "assign":
        assert not spy.resumed, "resume must not run after an assignment failure"


def test_terminate_drains_a_live_member_without_closing_the_job() -> None:
    """A running member is terminated, waited for, and the job left open."""
    spy = KernelSpy()
    spy.pid_lists = [[101], []]
    spy.active_counts = [0]
    live_member(spy, 101, 201)
    spy.wait_results[201].append(win32_types.WAIT_OBJECT_0)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is None, "a drained job must be confirmed gone"
    limits = spy.limits.BasicLimitInformation
    assert limits.LimitFlags & win32_types.JOB_OBJECT_LIMIT_ACTIVE_PROCESS, (
        "the zero active-process limit must be enabled"
    )
    assert limits.LimitFlags & BREAKAWAY_FLAGS == 0, (
        "breakaway rights must be cleared while draining"
    )
    assert limits.ActiveProcessLimit == 0, "new members must be blocked"
    assert spy.open_calls == [(MEMBER_RIGHTS, 101)], (
        "the member must be opened with the needed rights"
    )
    assert spy.terminated == [201], "the live member must be terminated"
    assert spy.waits[0] == (201, 0), "the member must first be probed"
    assert spy.waits[1][0] == 201, "the member must then be waited for"
    assert spy.waits[1][1] > 0, "the wait must use the remaining grace period"
    assert spy.closed == [201], "the member handle must be closed after waiting"
    assert not spy.terminated_jobs, "a successful drain needs no job backstop"


def test_terminate_grows_the_process_list_on_more_data() -> None:
    """A too-small process-list buffer is retried with a larger capacity."""
    spy = KernelSpy()
    more = windows.Win32Error("QueryInformationJobObject", win32_types.ERROR_MORE_DATA)
    spy.pid_lists = [more, more, []]
    spy.active_counts = [0]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is None, "an empty job must drain once the list fits"
    assert spy.capacities == [64, 128, 256], (
        "the process list buffer must grow geometrically"
    )


def test_terminate_reports_a_process_list_past_its_bound() -> None:
    """A process list that never fits ends the drain with the backstop."""
    spy = KernelSpy()
    more = windows.Win32Error("QueryInformationJobObject", win32_types.ERROR_MORE_DATA)
    spy.pid_lists = [more] * 20
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is not None, "an oversized process list must fail"
    assert "supported bound" in failure, "the unsupported bound must be reported"
    assert spy.capacities[-1] == 1 << 14, "the growth must stop at the bound"
    assert spy.terminated_jobs == [55], "the job must be terminated as a backstop"


def test_terminate_reports_an_unexpected_process_list_failure() -> None:
    """A process-list query failure other than ``ERROR_MORE_DATA`` is reported."""
    spy = KernelSpy()
    spy.pid_lists = [windows.Win32Error("QueryInformationJobObject", 5)]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is not None, "an unexpected query failure must be reported"
    assert "error 5" in failure, "the kernel32 error must be reported"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_live_members_skips_departed_members() -> None:
    """A member that exited before it could be opened is omitted."""
    spy = KernelSpy()
    spy.pid_lists = [[102]]
    spy.open_errors[102] = windows.Win32Error("OpenProcess", 87)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    assert not job._live_members(55), "a departed member must not be returned"


def test_terminate_reports_a_failed_limit_update_with_the_backstop() -> None:
    """A limits query failure is reported and the job is terminated outright."""
    spy = KernelSpy()
    spy.query_limits_error = windows.Win32Error("QueryInformationJobObject", 5)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is not None, "a failed limit update must be reported"
    assert "error 5" in failure, "the kernel32 error must be reported"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_terminate_reports_an_accounting_failure_with_the_backstop() -> None:
    """An accounting query failure is reported and the job is terminated."""
    spy = KernelSpy()
    spy.pid_lists = [[]]
    spy.active_counts = [windows.Win32Error("QueryInformationJobObject", 5)]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is not None, "a failed accounting query must be reported"
    assert "error 5" in failure, "the kernel32 error must be reported"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_terminate_polls_active_processes_until_empty() -> None:
    """Accounting that still reports active processes is polled again."""
    spy = KernelSpy()
    spy.pid_lists = [[], []]
    spy.active_counts = [1, 0]
    job = windows.WindowsJob(
        55, typ.cast("windows.Kernel32", spy), make_bounds(grace=0.5, poll=0.001)
    )
    failure = job.terminate(time.monotonic() + 0.5)
    assert failure is None, "the job must be confirmed gone after polling"
    assert not spy.active_counts, "both accounting answers must be read"


def test_terminate_reports_remaining_active_processes_at_the_deadline() -> None:
    """Active accounting that outlives the deadline is reported."""
    spy = KernelSpy()
    spy.pid_lists = [[]]
    spy.active_counts = [1]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() - 1.0)
    assert failure is not None, "remaining active processes must be reported"
    assert "1 active process" in failure, "the remaining active count must be named"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_terminate_reports_live_processes_remaining_at_the_deadline() -> None:
    """A member stopped after the deadline still fails the confirmation."""
    spy = KernelSpy()
    spy.pid_lists = [[101]]
    spy.active_counts = []
    live_member(spy, 101, 201)
    spy.wait_results[201].append(win32_types.WAIT_OBJECT_0)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() - 1.0)
    assert failure is not None, "live processes at the deadline must be reported"
    assert "live processes" in failure, "the live processes must be named"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_terminate_reports_a_member_that_does_not_exit_in_time() -> None:
    """A member whose terminate wait times out fails the confirmation."""
    spy = KernelSpy()
    spy.pid_lists = [[101], []]
    spy.active_counts = []
    live_member(spy, 101, 201)
    spy.wait_results[201].append(win32_types.WAIT_TIMEOUT)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    failure = job.terminate(time.monotonic() + 10.0)
    assert failure is not None, "the non-exiting member must be reported"
    assert "did not exit" in failure, "the non-exiting member must be named"
    assert spy.closed == [201], "the member handle must still be closed"
    assert spy.terminated_jobs == [55], "the job backstop must run"


def test_open_live_member_filters_and_closes_handles() -> None:
    """Open failures, foreign processes, and exits are filtered and closed."""
    spy = KernelSpy()
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    spy.open_errors[102] = windows.Win32Error("OpenProcess", 87)
    assert job._open_live_member(55, 102) is None, "an already-gone pid must be skipped"
    spy.open_handles[103] = 203
    spy.in_job[203] = False
    assert job._open_live_member(55, 103) is None, (
        "a process outside the job must be skipped"
    )
    assert 203 in spy.closed, "a skipped handle must be closed"
    spy.open_handles[104] = 204
    spy.in_job[204] = True
    assert job._open_live_member(55, 104) is None, (
        "an already-signalled process must be skipped"
    )
    assert 204 in spy.closed, "the signalled handle must be closed"
    spy.open_handles[105] = 205
    spy.in_job[205] = True
    spy.wait_results[205] = [win32_types.WAIT_TIMEOUT]
    assert job._open_live_member(55, 105) == 205, "a live member must be returned open"
    assert 205 not in spy.closed, "a live member handle stays open"
    spy.open_errors[106] = windows.Win32Error("OpenProcess", 5)
    with pytest.raises(windows.Win32Error):
        job._open_live_member(55, 106)
    spy.open_handles[107] = 207
    spy.in_job[207] = True
    spy.wait_results[207] = [windows.Win32Error("WaitForSingleObject", 5)]
    with pytest.raises(windows.Win32Error):
        job._open_live_member(55, 107)
    assert 207 in spy.closed, "a failed wait must close the opened handle"


def test_live_members_closes_earlier_handles_on_failure() -> None:
    """A failure while opening a later member closes the earlier handles."""
    spy = KernelSpy()
    spy.pid_lists = [[101, 102]]
    live_member(spy, 101, 201)
    spy.open_errors[102] = windows.Win32Error("OpenProcess", 5)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    with pytest.raises(windows.Win32Error):
        job._live_members(55)
    assert 201 in spy.closed, "the already-opened member handle must be closed"


def test_discard_suspended_ends_and_closes_a_running_child() -> None:
    """A child that has not exited is killed and its streams are closed."""
    spy = KernelSpy()
    spy.pid_lists = [[]]
    spy.active_counts = [0]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    process = ScriptedProcess()
    failure = windows._discard_suspended(as_process(process), job, 1.0)
    assert failure is None, "a cleaned-up child reports no failure"
    assert process.killed, "the suspended child must be killed"
    assert process.timeouts == [1.0], "the reap must be bounded"
    assert process.stdout.closed, "standard output must be closed"
    assert process.stderr.closed, "standard error must be closed"
    assert spy.closed == [55], "the job handle must be closed"


def test_discard_suspended_leaves_an_exited_child_alone() -> None:
    """An exited child is not killed, and a job failure is still returned."""
    spy = KernelSpy()
    spy.pid_lists = [[]]
    spy.query_limits_error = windows.Win32Error("QueryInformationJobObject", 5)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    process = ScriptedProcess(poll_result=0)
    failure = windows._discard_suspended(as_process(process), job, 1.0)
    assert failure is not None, "a failed job drain must be reported"
    assert "error 5" in failure, "the job failure must be named"
    assert not process.killed, "an exited child must not be killed"
    assert process.stdout.closed, "a reaped child's streams must be closed"
    assert process.stderr.closed, "a reaped child's streams must be closed"


def test_discard_suspended_tolerates_missing_streams() -> None:
    """A child without captured pipes is reaped without closing a stream."""
    spy = KernelSpy()
    spy.pid_lists = [[]]
    spy.active_counts = [0]
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    process = ScriptedProcess(poll_result=0)
    process.stdout = typ.cast("io.StringIO", None)
    process.stderr = typ.cast("io.StringIO", None)
    failure = windows._discard_suspended(as_process(process), job, 1.0)
    assert failure is None, "a cleanly reaped child without pipes reports no failure"
    assert spy.closed == [55], "the job handle must still be closed"


def test_discard_suspended_reports_an_unreaped_child_and_job_failure() -> None:
    """A child that cannot be reaped is reported alongside any job failure."""
    spy = KernelSpy()
    spy.query_limits_error = windows.Win32Error("QueryInformationJobObject", 5)
    job = windows.WindowsJob(55, typ.cast("windows.Kernel32", spy), make_bounds())
    process = ScriptedProcess(
        wait_error=subprocess.TimeoutExpired(["cargo"], 1.0),
        kill_error=OSError("already gone"),
    )
    failure = windows._discard_suspended(as_process(process), job, 1.0)
    assert failure is not None, "an unreaped child must be reported"
    assert "did not exit" in failure, "the unreaped child must be named"
    assert "error 5" in failure, "the job failure must be named"
    assert not process.stdout.closed, "an unreaped child's streams stay open"
    assert spy.closed == [55], "the job handle must be closed despite the failure"
