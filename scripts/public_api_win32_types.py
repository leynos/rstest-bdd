"""Win32 constants and ctypes layouts for the gate's Windows job owner.

These declarations are the vocabulary shared by the kernel32 bindings in
:mod:`public_api_win32`, the job rules in :mod:`public_api_windows`, and the
stand-in kernel32 used by the tests on every platform. Keeping the constants
and structures free of calls lets both sides describe the same ABI without
importing a Windows library.
"""

import ctypes

# Start the child suspended so it can join the job before running user code.
CREATE_SUSPENDED = 0x00000004
# Job object extended limits and information classes.
JOB_OBJECT_LIMIT_ACTIVE_PROCESS = 0x00000008
JOB_OBJECT_LIMIT_BREAKAWAY_OK = 0x00000800
JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK = 0x00001000
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION = 1
JOB_OBJECT_BASIC_PROCESS_ID_LIST = 3
JOB_OBJECT_EXTENDED_LIMIT_INFORMATION = 9
# Process, thread, and Toolhelp access rights and flags.
PROCESS_TERMINATE = 0x0001
PROCESS_SET_QUOTA = 0x0100
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
SYNCHRONIZE = 0x00100000
THREAD_SUSPEND_RESUME = 0x0002
TH32CS_SNAPTHREAD = 0x00000004
# Wait states and Win32 error codes reported by the kernel32 calls.
WAIT_OBJECT_0 = 0x00000000
WAIT_TIMEOUT = 0x00000102
WAIT_FAILED = 0xFFFFFFFF
ERROR_INVALID_PARAMETER = 87
ERROR_NO_MORE_FILES = 18
ERROR_MORE_DATA = 234

#: The handle value that CreateToolhelp32Snapshot returns on failure.
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value


class JobInformation(ctypes.Structure):
    """Base layout for structures queried through a job information class."""


class BasicLimitInformation(ctypes.Structure):
    """The JOBOBJECT_BASIC_LIMIT_INFORMATION layout."""

    _fields_ = [
        ("PerProcessUserTimeLimit", ctypes.c_int64),
        ("PerJobUserTimeLimit", ctypes.c_int64),
        ("LimitFlags", ctypes.c_uint32),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", ctypes.c_uint32),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", ctypes.c_uint32),
        ("SchedulingClass", ctypes.c_uint32),
    ]


class IoCounters(ctypes.Structure):
    """The IO_COUNTERS layout."""

    _fields_ = [
        ("ReadOperationCount", ctypes.c_uint64),
        ("WriteOperationCount", ctypes.c_uint64),
        ("OtherOperationCount", ctypes.c_uint64),
        ("ReadTransferCount", ctypes.c_uint64),
        ("WriteTransferCount", ctypes.c_uint64),
        ("OtherTransferCount", ctypes.c_uint64),
    ]


class JobObjectExtendedLimitInformation(JobInformation):
    """The JOBOBJECT_EXTENDED_LIMIT_INFORMATION layout."""

    _fields_ = [
        ("BasicLimitInformation", BasicLimitInformation),
        ("IoInfo", IoCounters),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


class JobObjectBasicAccountingInformation(JobInformation):
    """The JOBOBJECT_BASIC_ACCOUNTING_INFORMATION layout."""

    _fields_ = [
        ("TotalUserTime", ctypes.c_int64),
        ("TotalKernelTime", ctypes.c_int64),
        ("ThisPeriodTotalUserTime", ctypes.c_int64),
        ("ThisPeriodTotalKernelTime", ctypes.c_int64),
        ("TotalPageFaultCount", ctypes.c_uint32),
        ("TotalProcesses", ctypes.c_uint32),
        ("ActiveProcesses", ctypes.c_uint32),
        ("TotalTerminatedProcesses", ctypes.c_uint32),
    ]


class ThreadEntry32(ctypes.Structure):
    """The THREADENTRY32 layout used to find a suspended child's threads."""

    _fields_ = [
        ("dwSize", ctypes.c_uint32),
        ("cntUsage", ctypes.c_uint32),
        ("th32ThreadID", ctypes.c_uint32),
        ("th32OwnerProcessID", ctypes.c_uint32),
        ("tpBasePri", ctypes.c_int32),
        ("tpDeltaPri", ctypes.c_int32),
        ("dwFlags", ctypes.c_uint32),
    ]


class ProcessIdList(JobInformation):
    """The variable-length JOBOBJECT_BASIC_PROCESS_ID_LIST layout."""

    NumberOfAssignedProcesses: int
    NumberOfProcessIdsInList: int
    ProcessIdList: list[int]
