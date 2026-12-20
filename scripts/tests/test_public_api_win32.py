"""Unit tests for the Win32 kernel32 bindings, on every platform.

The bindings normally talk to a real kernel32. These cases substitute a fake
DLL whose functions record their arguments and return scripted results, so
each wrapper's conversion, error code, and cleanup path is exercised on the
Linux coverage lane as well as on Windows.
"""

import ctypes
import typing as typ

import public_api_win32 as win32
import public_api_win32_types as win32_types
import pytest
from public_api_win32_support import (
    FakeDll,
    configure_thread_entries,
)
from public_api_win32_support import (
    kernel as make_kernel,
)


def test_kernel32_loads_the_library_and_uses_saved_last_error(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A default binding loads kernel32 with last-error capture and configures it."""
    dll = FakeDll()
    loaded: list[tuple[tuple[object, ...], dict[str, object]]] = []

    def loader(*args: object, **kwargs: object) -> FakeDll:
        """Record the loader arguments and answer *dll*."""
        loaded.append((args, kwargs))
        return dll

    monkeypatch.setattr(ctypes, "WinDLL", loader, raising=False)
    monkeypatch.setattr(ctypes, "get_last_error", lambda: 7, raising=False)
    kernel = win32.Kernel32()
    assert kernel.last_error == 7, "the saved Windows error must be read"
    assert loaded == [(("kernel32",), {"use_last_error": True})], (
        "the library must be loaded with last-error capture"
    )
    create = dll.functions["CreateJobObjectW"]
    assert create.restype is ctypes.c_void_p, "the result type must be configured"
    assert create.argtypes == [ctypes.c_void_p, ctypes.c_wchar_p], (
        "the argument types must be configured"
    )


def test_create_job_object_returns_the_handle() -> None:
    """A successful CreateJobObjectW call returns its handle."""
    dll = FakeDll()
    dll.functions["CreateJobObjectW"].result = 1234
    assert make_kernel(dll).create_job_object() == 1234, "the handle must be returned"


def test_create_job_object_reports_the_windows_error() -> None:
    """A null job handle is an error carrying the reported code."""
    dll = FakeDll()
    dll.functions["CreateJobObjectW"].result = 0
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error=5).create_job_object()
    assert raised.value.error == 5, "the Windows error code must be preserved"
    assert raised.value.operation == "CreateJobObjectW", "the call must be named"


def test_set_extended_limits_applies_the_structure() -> None:
    """The limits structure reaches the DLL with its size."""
    dll = FakeDll()
    dll.functions["SetInformationJobObject"].result = 1
    info = win32_types.JobObjectExtendedLimitInformation()
    make_kernel(dll).set_extended_limits(77, info)
    args = dll.functions["SetInformationJobObject"].calls[0]
    assert args[:3] == (77, 9, info), "the job, class, and structure must be passed"
    assert args[3] == ctypes.sizeof(info), "the structure size must be passed"


def test_set_extended_limits_reports_a_failure() -> None:
    """A rejected limits update raises with the Windows error."""
    dll = FakeDll()
    dll.functions["SetInformationJobObject"].result = 0
    with pytest.raises(win32.Win32Error, match="error 8"):
        make_kernel(dll, error=8).set_extended_limits(
            77, win32_types.JobObjectExtendedLimitInformation()
        )


def test_queries_fill_their_structures() -> None:
    """Each information query returns the fields the DLL filled in."""
    dll = FakeDll()
    query = dll.functions["QueryInformationJobObject"]
    classes: list[int] = []

    def fill(*args: object) -> int:
        """Record the queried class and fill the matching structure."""
        info_class = typ.cast("int", args[1])
        info = args[2]
        classes.append(info_class)
        match info_class:
            case win32_types.JOB_OBJECT_EXTENDED_LIMIT_INFORMATION:
                limits = typ.cast("win32_types.JobObjectExtendedLimitInformation", info)
                limits.BasicLimitInformation.LimitFlags = 0x2000
            case win32_types.JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION:
                accounting = typ.cast(
                    "win32_types.JobObjectBasicAccountingInformation", info
                )
                accounting.ActiveProcesses = 3
            case _:
                listing = typ.cast("win32_types.ProcessIdList", info)
                listing.NumberOfProcessIdsInList = 2
                listing.ProcessIdList[0] = 10
                listing.ProcessIdList[1] = 20
        return 1

    query.side_effect = fill
    kernel = make_kernel(dll)
    limits = kernel.query_extended_limits(77)
    assert limits.BasicLimitInformation.LimitFlags == 0x2000, (
        "the extended limits must be read"
    )
    accounting = kernel.query_accounting(77)
    assert accounting.ActiveProcesses == 3, "the accounting counters must be read"
    assert kernel.query_process_ids(77, 2) == [10, 20], "the process ids must be read"
    assert classes == [9, 1, 3], "each query must use its information class"
    listing = typ.cast("win32_types.ProcessIdList", query.calls[2][2])
    assert listing.NumberOfAssignedProcesses == 2, (
        "the requested capacity must be offered to the call"
    )


@pytest.mark.parametrize(
    "query_name",
    ["query_extended_limits", "query_accounting", "query_process_ids"],
)
def test_queries_report_failure(query_name: str) -> None:
    """A failed information query raises with the reported Windows error."""
    dll = FakeDll()
    dll.functions["QueryInformationJobObject"].result = 0
    kernel = make_kernel(dll, error=87)
    query = getattr(kernel, query_name)
    arguments = (77,) if query_name != "query_process_ids" else (77, 4)
    with pytest.raises(win32.Win32Error) as raised:
        query(*arguments)
    assert raised.value.error == 87, "the Windows error code must be preserved"


def test_assign_process_opens_assigns_and_closes() -> None:
    """Assignment uses the quota and terminate rights and closes its handle."""
    dll = FakeDll()
    errors = [0]
    dll.functions["OpenProcess"].result = 55
    dll.functions["AssignProcessToJobObject"].result = 1
    dll.functions["CloseHandle"].result = 1
    make_kernel(dll, error_box=errors).assign_process(77, 4242)
    opened = dll.functions["OpenProcess"].calls[0]
    assert opened == (0x101, 0, 4242), "the process must open with the needed rights"
    assert dll.functions["AssignProcessToJobObject"].calls == [(77, 55)], (
        "the opened handle must be assigned to the job"
    )
    assert dll.functions["CloseHandle"].calls == [(55,)], (
        "the process handle must be closed"
    )


def test_assign_process_reports_an_open_failure() -> None:
    """An unopenable process raises without assigning or closing."""
    dll = FakeDll()
    dll.functions["OpenProcess"].result = 0
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error=5).assign_process(77, 4242)
    assert raised.value.operation == "OpenProcess", "the failed call must be named"
    assert not dll.functions["AssignProcessToJobObject"].calls, (
        "no assignment is attempted without a handle"
    )
    assert not dll.functions["CloseHandle"].calls, "no handle must be closed"


def test_assign_process_captures_the_error_before_closing() -> None:
    """Closing the handle cannot overwrite the assignment error code."""
    dll = FakeDll()
    dll.functions["OpenProcess"].result = 55
    errors = [0]

    def fail_assign(_job: int, _process: int) -> int:
        """Set the error code and report assignment failure."""
        errors[0] = 17
        return 0

    def close(_handle: int) -> int:
        """Overwrite the error code as a real CloseHandle could."""
        errors[0] = 99
        return 1

    dll.functions["AssignProcessToJobObject"].side_effect = fail_assign
    dll.functions["CloseHandle"].side_effect = close
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error_box=errors).assign_process(77, 4242)
    assert raised.value.error == 17, "the assignment error must be captured first"
    assert dll.functions["CloseHandle"].calls == [(55,)], (
        "the handle must still be closed"
    )


def test_resume_process_resumes_only_the_matching_process_threads() -> None:
    """Threads of other processes are skipped and every handle is closed."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    entries = [(999, 9), (100, 11), (100, 12)]
    errors = configure_thread_entries(dll, entries)
    dll.functions["OpenThread"].side_effect = lambda _access, _inherit, tid: tid + 1000
    dll.functions["ResumeThread"].result = 1
    make_kernel(dll, error_box=errors).resume_process(100)
    opened = [call[2] for call in dll.functions["OpenThread"].calls]
    assert opened == [11, 12], "only threads owned by the process may be resumed"
    assert dll.functions["ResumeThread"].calls == [(1011,), (1012,)], (
        "each matching thread must be resumed"
    )
    closed = [call[0] for call in dll.functions["CloseHandle"].calls]
    assert closed == [1011, 1012, 55], "threads and the snapshot must be closed"


@pytest.mark.parametrize("snapshot", [0, win32_types.INVALID_HANDLE_VALUE])
def test_resume_process_rejects_an_invalid_snapshot(snapshot: int) -> None:
    """A null or invalid Toolhelp snapshot is reported."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = snapshot
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error=6).resume_process(100)
    assert raised.value.operation == "CreateToolhelp32Snapshot", (
        "the snapshot call must be named"
    )


def test_resume_process_reports_thread_enumeration_failure() -> None:
    """A failed Thread32First call raises and closes the snapshot."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    dll.functions["Thread32First"].result = 0
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error=5).resume_process(100)
    assert raised.value.operation == "Thread32First", "the failing call must be named"
    assert dll.functions["CloseHandle"].calls == [(55,)], (
        "the snapshot must be closed after failure"
    )


def test_resume_process_reports_an_enumeration_error_other_than_end() -> None:
    """A Thread32Next failure that is not end-of-files is reported."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    errors = configure_thread_entries(dll, [(999, 9)], end_error=5)
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error_box=errors).resume_process(100)
    assert raised.value.operation == "Thread32Next", "the failing call must be named"
    assert raised.value.error == 5, "the walk error code must be preserved"


def test_resume_process_reports_when_no_thread_matches() -> None:
    """A process with no enumerable thread is reported."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    errors = configure_thread_entries(dll, [(999, 9)])
    with pytest.raises(win32.Win32Error, match="no thread found for process 100"):
        make_kernel(dll, error_box=errors).resume_process(100)


def test_resume_process_reports_open_thread_failure() -> None:
    """An unopenable thread raises and still closes the snapshot."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    errors = configure_thread_entries(dll, [(100, 11)])
    dll.functions["OpenThread"].result = 0
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error_box=errors).resume_process(100)
    assert raised.value.operation == "OpenThread", "the failing call must be named"
    assert dll.functions["CloseHandle"].calls == [(55,)], (
        "the snapshot must be closed after an open failure"
    )


def test_resume_process_reports_resume_thread_failure() -> None:
    """A failed ResumeThread raises and closes both thread and snapshot."""
    dll = FakeDll()
    dll.functions["CreateToolhelp32Snapshot"].result = 55
    errors = configure_thread_entries(dll, [(100, 11)])

    def fail_resume(_thread: int) -> int:
        """Set the error code and report a failed resume."""
        errors[0] = 5
        return 0xFFFFFFFF

    dll.functions["OpenThread"].result = 77
    dll.functions["ResumeThread"].side_effect = fail_resume
    with pytest.raises(win32.Win32Error) as raised:
        make_kernel(dll, error_box=errors).resume_process(100)
    assert raised.value.operation == "ResumeThread", "the failing call must be named"
    closed = [call[0] for call in dll.functions["CloseHandle"].calls]
    assert closed == [77, 55], "both the thread and snapshot handles must close"


def test_process_helpers_return_handles_wait_states_and_report_failures() -> None:
    """Open, wait, terminate, and close calls reach the DLL with their arguments."""
    dll = FakeDll()
    dll.functions["OpenProcess"].result = 88
    dll.functions["WaitForSingleObject"].result = win32_types.WAIT_TIMEOUT
    kernel = make_kernel(dll)
    assert kernel.open_process(0x1000, 42) == 88, "the process handle must return"
    assert kernel.wait_for_single_object(88, 0) == win32_types.WAIT_TIMEOUT, (
        "the wait state must return"
    )
    kernel.terminate_process(88)
    kernel.terminate_job(77)
    kernel.close_handle(99)
    assert dll.functions["TerminateProcess"].calls == [(88, 1)], (
        "the process must be terminated with exit code 1"
    )
    assert dll.functions["TerminateJobObject"].calls == [(77, 1)], (
        "the job must be terminated with exit code 1"
    )
    assert dll.functions["CloseHandle"].calls == [(99,)], "the handle must be closed"


def test_process_helpers_report_failures() -> None:
    """An unopenable process and failed wait raise their Win32 errors."""
    dll = FakeDll()
    dll.functions["OpenProcess"].result = 0
    dll.functions["WaitForSingleObject"].result = win32_types.WAIT_FAILED
    kernel = make_kernel(dll, error=5)
    with pytest.raises(win32.Win32Error) as open_error:
        kernel.open_process(0x1000, 42)
    assert open_error.value.operation == "OpenProcess", "OpenProcess must be named"
    with pytest.raises(win32.Win32Error) as wait_error:
        kernel.wait_for_single_object(88, 0)
    assert wait_error.value.operation == "WaitForSingleObject", (
        "WaitForSingleObject must be named"
    )


def test_is_process_in_job_reads_the_output_flag() -> None:
    """The membership answer comes from the filled output flag."""
    dll = FakeDll()
    probe = dll.functions["IsProcessInJob"]

    def in_job(_process: int, _job: int, answer: ctypes.c_int) -> int:
        """Set the output flag to true and report success."""
        answer.value = 1
        return 1

    probe.side_effect = in_job
    assert make_kernel(dll).is_process_in_job(88, 77), (
        "a true output flag must report membership"
    )
    assert probe.calls[0][:2] == (88, 77), "the process and job must be passed"

    def out_of_job(_process: int, _job: int, answer: ctypes.c_int) -> int:
        """Set the output flag to false and report success."""
        answer.value = 0
        return 1

    probe.side_effect = out_of_job
    assert not make_kernel(dll).is_process_in_job(88, 77), (
        "a false output flag must report non-membership"
    )
    probe.result = 0
    probe.side_effect = None
    assert not make_kernel(dll).is_process_in_job(88, 77), (
        "a failed call must report non-membership"
    )
