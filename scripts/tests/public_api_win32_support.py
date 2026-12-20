"""Support fakes for the Win32 kernel32 binding tests, on every platform.

``test_public_api_win32`` and its resume companion substitute these stand-ins
for a real kernel32 so every binding can be exercised on the Linux coverage
lane as well as on Windows.
"""

import typing as typ

import public_api_win32 as win32
import public_api_win32_types as win32_types

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import ctypes

_FUNCTIONS = (
    "CreateJobObjectW",
    "SetInformationJobObject",
    "QueryInformationJobObject",
    "AssignProcessToJobObject",
    "TerminateJobObject",
    "OpenProcess",
    "CloseHandle",
    "TerminateProcess",
    "WaitForSingleObject",
    "IsProcessInJob",
    "CreateToolhelp32Snapshot",
    "Thread32First",
    "Thread32Next",
    "OpenThread",
    "ResumeThread",
)


class FakeFunction:
    """A kernel32 function that records calls and returns a scripted result."""

    def __init__(self) -> None:
        """Start with a successful zero result and no side effect."""
        self.result: object = 0
        self.calls: list[tuple[typ.Any, ...]] = []
        self.side_effect: cabc.Callable[..., object] | None = None
        self.argtypes: list[object] = []
        self.restype: object = None

    def __call__(self, *args: object) -> object:
        """Record *args* and answer through the side effect or result."""
        self.calls.append(args)
        if self.side_effect is not None:
            return self.side_effect(*args)
        return self.result


class FakeDll:
    """A standing DLL with every kernel32 call the bindings configure."""

    def __init__(self) -> None:
        """Create one :class:`FakeFunction` per configured kernel32 call."""
        self.functions = {name: FakeFunction() for name in _FUNCTIONS}
        for name, function in self.functions.items():
            setattr(self, name, function)


def kernel(
    dll: FakeDll, *, error: int = 0, error_box: list[int] | None = None
) -> win32.Kernel32:
    """Return bindings over *dll* whose last-error reader answers *error*."""
    if error_box is None:

        def constant() -> int:
            """Return the fixed error code."""
            return error

        reader: cabc.Callable[[], int] = constant
    else:

        def read_box() -> int:
            """Return the error code currently in the box."""
            return error_box[0]

        reader = read_box
    return win32.Kernel32(typ.cast("ctypes.CDLL", dll), last_error=reader)


def configure_thread_entries(
    dll: FakeDll,
    entries: list[tuple[int, int]],
    *,
    end_error: int = win32_types.ERROR_NO_MORE_FILES,
) -> list[int]:
    """Configure the Toolhelp walk and return its mutable last-error box."""
    errors = [0]
    remaining = list(entries)

    def first(_snapshot: int, entry: win32_types.ThreadEntry32) -> int:
        """Fill *entry* with the first recorded thread, if any."""
        if not remaining:
            return 0
        owner, thread_id = remaining.pop(0)
        entry.th32OwnerProcessID = owner
        entry.th32ThreadID = thread_id
        return 1

    def walk_next(_snapshot: int, entry: win32_types.ThreadEntry32) -> int:
        """Fill *entry* with the next thread, or end the walk."""
        if not remaining:
            errors[0] = end_error
            return 0
        owner, thread_id = remaining.pop(0)
        entry.th32OwnerProcessID = owner
        entry.th32ThreadID = thread_id
        return 1

    dll.functions["Thread32First"].side_effect = first
    dll.functions["Thread32Next"].side_effect = walk_next
    return errors
