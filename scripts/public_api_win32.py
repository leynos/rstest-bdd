"""Win32 kernel32 bindings for the gate's Windows process-tree owner.

POSIX ends a child's tree by signalling its process group. Windows has no
process group that reaches every descendant, so :mod:`public_api_windows`
owns the tree through a Job Object instead. This module is the layer beneath
that policy: it configures the kernel32 prototypes and wraps each call in a
small typed method that raises :class:`Win32Error` with the reported error.

Keeping the bindings here lets the job rules be tested against a stand-in
kernel32 on every platform, while production loads the real library lazily so
importing the module on POSIX stays harmless.
"""

import ctypes
import typing as typ

from public_api_win32_types import (
    ERROR_NO_MORE_FILES,
    INVALID_HANDLE_VALUE,
    JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOB_OBJECT_BASIC_PROCESS_ID_LIST,
    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
    PROCESS_SET_QUOTA,
    PROCESS_TERMINATE,
    TH32CS_SNAPTHREAD,
    THREAD_SUSPEND_RESUME,
    WAIT_FAILED,
    JobInformation,
    JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation,
    ProcessIdList,
    ThreadEntry32,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: ResumeThread result indicating that the thread could not be resumed.
_INVALID_RESUME_COUNT = 0xFFFFFFFF


class Win32Error(OSError):
    """A Win32 call failed, carrying the error code it reported."""

    def __init__(self, operation: str, error: int) -> None:
        """Record *operation* and the *error* code it failed with."""
        message = (
            f"{operation} failed with Windows error {error}" if error else operation
        )
        super().__init__(message)
        self.operation = operation
        self.error = error

    @classmethod
    def for_missing_thread(cls, pid: int) -> Win32Error:
        """Return an error for a process that had no resumable thread."""
        return cls(f"no thread found for process {pid}", 0)


def _make_process_id_list(capacity: int) -> ProcessIdList:
    """Return a job process-id list with room for *capacity* process ids."""
    structure = type(
        "JobObjectBasicProcessIdList",
        (ProcessIdList,),
        {
            "_fields_": [
                ("NumberOfAssignedProcesses", ctypes.c_uint32),
                ("NumberOfProcessIdsInList", ctypes.c_uint32),
                ("ProcessIdList", ctypes.c_size_t * capacity),
            ]
        },
    )
    listing = structure()
    listing.NumberOfAssignedProcesses = capacity
    return typ.cast("ProcessIdList", listing)


def _ctypes_last_error() -> int:
    """Return the thread's most recent Win32 error code."""
    getter = ctypes.__dict__["get_last_error"]
    return typ.cast("int", getter())


def _configure(dll: ctypes.CDLL) -> None:
    """Set argument and result types for the kernel32 calls this module makes."""
    dll.CreateJobObjectW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p]
    dll.CreateJobObjectW.restype = ctypes.c_void_p
    dll.SetInformationJobObject.argtypes = [
        ctypes.c_void_p,
        ctypes.c_int,
        ctypes.POINTER(JobObjectExtendedLimitInformation),
        ctypes.c_uint32,
    ]
    dll.SetInformationJobObject.restype = ctypes.c_int
    dll.AssignProcessToJobObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    dll.AssignProcessToJobObject.restype = ctypes.c_int
    dll.TerminateJobObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    dll.TerminateJobObject.restype = ctypes.c_int
    dll.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    dll.OpenProcess.restype = ctypes.c_void_p
    dll.CloseHandle.argtypes = [ctypes.c_void_p]
    dll.CloseHandle.restype = ctypes.c_int
    dll.TerminateProcess.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    dll.TerminateProcess.restype = ctypes.c_int
    dll.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    dll.WaitForSingleObject.restype = ctypes.c_uint32
    dll.IsProcessInJob.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.POINTER(ctypes.c_int),
    ]
    dll.IsProcessInJob.restype = ctypes.c_int
    dll.CreateToolhelp32Snapshot.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
    dll.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
    dll.Thread32First.argtypes = [ctypes.c_void_p, ctypes.POINTER(ThreadEntry32)]
    dll.Thread32First.restype = ctypes.c_int
    dll.Thread32Next.argtypes = [ctypes.c_void_p, ctypes.POINTER(ThreadEntry32)]
    dll.Thread32Next.restype = ctypes.c_int
    dll.OpenThread.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    dll.OpenThread.restype = ctypes.c_void_p
    dll.ResumeThread.argtypes = [ctypes.c_void_p]
    dll.ResumeThread.restype = ctypes.c_uint32
    dll.QueryInformationJobObject.restype = ctypes.c_int


class Kernel32:
    """Typed access to the kernel32 calls that own a Windows process tree."""

    def __init__(
        self,
        dll: ctypes.CDLL | None = None,
        *,
        last_error: cabc.Callable[[], int] | None = None,
    ) -> None:
        """Load kernel32 unless *dll* is supplied, and configure its calls."""
        if dll is None:
            loader = ctypes.__dict__["WinDLL"]
            dll = typ.cast("ctypes.CDLL", loader("kernel32", use_last_error=True))
        self._dll = dll
        self._last_error = last_error if last_error is not None else _ctypes_last_error
        _configure(dll)

    @property
    def last_error(self) -> int:
        """The most recent Windows error code."""
        return self._last_error()

    def create_job_object(self) -> int:
        """Create an unnamed job object.

        Returns
        -------
        int
            The new job handle.

        Raises
        ------
        Win32Error
            When ``CreateJobObjectW`` returns no handle.
        """
        handle = self._dll.CreateJobObjectW(None, None)
        if not handle:
            raise Win32Error("CreateJobObjectW", self.last_error)
        return typ.cast("int", handle)

    def set_extended_limits(
        self, job: int, info: JobObjectExtendedLimitInformation
    ) -> None:
        """Apply *info* to *job*, raising ``Win32Error`` on failure."""
        applied = self._dll.SetInformationJobObject(
            job,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
            info,
            ctypes.sizeof(info),
        )
        if not applied:
            raise Win32Error("SetInformationJobObject", self.last_error)

    def query_extended_limits(self, job: int) -> JobObjectExtendedLimitInformation:
        """Read *job*'s extended limits.

        Returns
        -------
        JobObjectExtendedLimitInformation
            The job's current extended limits.

        Raises
        ------
        Win32Error
            When the limits cannot be read.
        """
        info = JobObjectExtendedLimitInformation()
        if not self._query(job, JOB_OBJECT_EXTENDED_LIMIT_INFORMATION, info):
            raise Win32Error("QueryInformationJobObject", self.last_error)
        return info

    def query_accounting(self, job: int) -> JobObjectBasicAccountingInformation:
        """Read *job*'s accounting counters.

        Returns
        -------
        JobObjectBasicAccountingInformation
            The job's current accounting counters.

        Raises
        ------
        Win32Error
            When the counters cannot be read.
        """
        info = JobObjectBasicAccountingInformation()
        if not self._query(job, JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION, info):
            raise Win32Error("QueryInformationJobObject", self.last_error)
        return info

    def query_process_ids(self, job: int, capacity: int) -> list[int]:
        """List up to *capacity* process ids currently in *job*.

        Returns
        -------
        list[int]
            The process ids the job currently holds, at most *capacity*.

        Raises
        ------
        Win32Error
            When the job cannot list its processes; an ``error`` of
            ``ERROR_MORE_DATA`` means *capacity* was too small.
        """
        listing = _make_process_id_list(capacity)
        if not self._query(job, JOB_OBJECT_BASIC_PROCESS_ID_LIST, listing):
            raise Win32Error("QueryInformationJobObject", self.last_error)
        count = min(int(listing.NumberOfProcessIdsInList), capacity)
        return [int(listing.ProcessIdList[index]) for index in range(count)]

    def _query(self, job: int, info_class: int, info: ctypes.Structure) -> bool:
        """Query *job* for *info_class*, filling *info*, and report success."""
        query = self._dll.QueryInformationJobObject
        query.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.POINTER(JobInformation),
            ctypes.c_uint32,
            ctypes.c_void_p,
        ]
        return bool(query(job, info_class, info, ctypes.sizeof(info), None))

    def assign_process(self, job: int, pid: int) -> None:
        """Assign process *pid* to *job*.

        Raises
        ------
        Win32Error
            When the process cannot be opened or assigned.
        """
        access = PROCESS_SET_QUOTA | PROCESS_TERMINATE
        process = self._dll.OpenProcess(access, 0, pid)
        if not process:
            raise Win32Error("OpenProcess", self.last_error)
        try:
            if not self._dll.AssignProcessToJobObject(job, process):
                raise Win32Error("AssignProcessToJobObject", self.last_error)
        finally:
            self._dll.CloseHandle(process)

    def resume_process(self, pid: int) -> None:
        """Resume every thread belonging to *pid*.

        Raises
        ------
        Win32Error
            When thread enumeration fails, no thread matches *pid*, or a
            thread cannot be opened or resumed.
        """
        snapshot = self._dll.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
        if not snapshot or snapshot == INVALID_HANDLE_VALUE:
            raise Win32Error("CreateToolhelp32Snapshot", self.last_error)
        try:
            self._resume_threads(pid, snapshot)
        finally:
            self._dll.CloseHandle(snapshot)

    def _resume_threads(self, pid: int, snapshot: int) -> None:
        """Resume all snapshot threads owned by *pid*."""
        entry = ThreadEntry32()
        entry.dwSize = ctypes.sizeof(ThreadEntry32)
        if not self._dll.Thread32First(snapshot, entry):
            raise Win32Error("Thread32First", self.last_error)
        if self._walk_threads(pid, snapshot, entry) == 0:
            raise Win32Error.for_missing_thread(pid)

    def _walk_threads(self, pid: int, snapshot: int, entry: ThreadEntry32) -> int:
        """Resume matching snapshot entries until the walk ends."""
        resumed = 0
        while True:
            resumed += self._resume_owned_thread(pid, entry)
            if not self._next_thread(snapshot, entry):
                return resumed

    def _resume_owned_thread(self, pid: int, entry: ThreadEntry32) -> int:
        """Resume *entry* when its owner is *pid*, reporting what was resumed."""
        if entry.th32OwnerProcessID != pid:
            return 0
        self._resume_thread(entry.th32ThreadID)
        return 1

    def _next_thread(self, snapshot: int, entry: ThreadEntry32) -> bool:
        """Advance *entry* to the next snapshot thread, or report the end."""
        if self._dll.Thread32Next(snapshot, entry):
            return True
        error = self.last_error
        if error != ERROR_NO_MORE_FILES:
            raise Win32Error("Thread32Next", error)
        return False

    def _resume_thread(self, thread_id: int) -> None:
        """Open *thread_id* and resume it, raising on failure."""
        thread = self._dll.OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id)
        if not thread:
            raise Win32Error("OpenThread", self.last_error)
        try:
            previous = self._dll.ResumeThread(thread)
            if previous == _INVALID_RESUME_COUNT:
                raise Win32Error("ResumeThread", self.last_error)
        finally:
            self._dll.CloseHandle(thread)

    def open_process(self, access: int, pid: int) -> int:
        """Open process *pid* with *access*, raising ``Win32Error`` on failure."""
        handle = self._dll.OpenProcess(access, 0, pid)
        if not handle:
            raise Win32Error("OpenProcess", self.last_error)
        return typ.cast("int", handle)

    def terminate_process(self, handle: int) -> None:
        """Ask Windows to terminate the process behind *handle*."""
        self._dll.TerminateProcess(handle, 1)

    def terminate_job(self, job: int) -> None:
        """Ask Windows to terminate every process in *job*."""
        self._dll.TerminateJobObject(job, 1)

    def wait_for_single_object(self, handle: int, milliseconds: int) -> int:
        """Wait up to *milliseconds* for *handle* and report the wait state.

        Returns
        -------
        int
            The wait result: ``WAIT_OBJECT_0`` when signalled, ``WAIT_TIMEOUT``
            when the bound expired.

        Raises
        ------
        Win32Error
            When ``WaitForSingleObject`` reports ``WAIT_FAILED``.
        """
        result = typ.cast("int", self._dll.WaitForSingleObject(handle, milliseconds))
        if result == WAIT_FAILED:
            raise Win32Error("WaitForSingleObject", self.last_error)
        return result

    def is_process_in_job(self, process: int, job: int) -> bool:
        """Return whether *process* belongs to *job*."""
        in_job = ctypes.c_int(0)
        if not self._dll.IsProcessInJob(process, job, in_job):
            return False
        return bool(in_job.value)

    def close_handle(self, handle: int) -> bool:
        """Close *handle* and report whether Windows accepted the close.

        Returns
        -------
        bool
            ``True`` when ``CloseHandle`` succeeded.
        """
        closed = self._dll.CloseHandle(handle)
        return bool(closed)
