"""Process-group ids, signals, and probes for the gate's cleanup helpers.

These helpers read and publish recorded process-group ids, ask whether a group
still has members, wait boundedly for groups to empty, and send signals to a
recorded group. They live separately from process discovery and supervision so
the supervisor and the outer test wrapper share one definition without
depending on discovery.
"""

import contextlib
import os
import time
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path


def read_pid(path: Path) -> int | None:
    """Return the process id recorded in *path*, or ``None`` when absent.

    Parameters
    ----------
    path : pathlib.Path
        The file holding a recorded process id.

    Returns
    -------
    int | None
        The recorded id, or ``None`` when the file cannot be read or parsed.
    """
    try:
        return int(path.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return None


def signal_group(pid: int, sig: int) -> None:
    """Send *sig* to the process group identified by *pid*.

    A missing group or permission failure is ignored.

    Parameters
    ----------
    pid : int
        The process-group id to signal.
    sig : int
        The signal number to send.
    """
    with contextlib.suppress(OSError):
        os.killpg(pid, sig)


def group_exists(group: int) -> bool:
    """Return whether process group *group* still has a member.

    Parameters
    ----------
    group : int
        The process-group id to probe.

    Returns
    -------
    bool
        ``True`` when the group still has a member, otherwise ``False``.
    """
    try:
        os.killpg(group, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def await_group_gone(group: int, deadline: float, poll_seconds: float) -> None:
    """Wait until *deadline* for *group* to have no members.

    Parameters
    ----------
    group : int
        The process-group id to wait for.
    deadline : float
        The monotonic time after which waiting stops.
    poll_seconds : float
        How long to sleep between group probes.
    """
    while time.monotonic() < deadline:
        if not group_exists(group):
            return
        time.sleep(poll_seconds)


def await_groups(
    groups: set[int], *, cleanup_seconds: float, poll_seconds: float
) -> None:
    """Wait boundedly for every group in *groups* to have no members.

    Parameters
    ----------
    groups : set[int]
        The process-group ids to wait for.
    cleanup_seconds : float
        The shared deadline measured from now.
    poll_seconds : float
        How long to sleep between group probes.
    """
    gone_by = time.monotonic() + cleanup_seconds
    for group in sorted(groups):
        await_group_gone(group, gone_by, poll_seconds)
