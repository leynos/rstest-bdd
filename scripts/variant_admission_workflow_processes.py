"""Terminate and verify a stand-in compiler that runs outside Make's group.

The preparation is started in a session of its own, so signalling its process
group reaches ``make`` and every ordinary descendant. A compiler that the
bounded Rust runner starts, however, leads a process group of its own: the
runner wraps each probe and command in a new group, which signalling Make's
group does not reach. An ambient compiler wrapper may launch the compiler in a
group it does not own at all.

Checking only the preparation's group therefore does not establish that the
stand-in compiler exited. This module terminates the recorded stand-in process
and verifies the tree that belongs to it, using the recorded ``pgid`` and
``sid``:

- A stand-in that is the leader of its own process group (``pgid == pid``)
  owns that group, the way the bounded Rust runner starts every probe and
  command: the checker signals the group as a whole and must find it empty,
  because the runner is what created it and the group cannot be shared with
  any other tree.
- A stand-in that is not a group leader was launched by an ambient compiler
  wrapper (a compile-admission supervisor or a cache server) in a group the
  wrapper itself uses; it is signalled by pid alone, never by group, because
  signalling that group could reach the wrapper's own service.

The waits are bounded; a process that outlives ``SIGKILL`` is reported as a
failure so the caller keeps its target root.
"""

import contextlib
import os
import signal
import time
import typing as typ

from prepared_fixture_tree import TREE_REAP_SECONDS

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from variant_admission_workflow_standin import StandInRecord

#: How often the recorded process or group is asked whether it has exited.
POLL_SECONDS = 0.05


def terminate_recorded(
    record: StandInRecord,
    *,
    bound: float = TREE_REAP_SECONDS,
) -> bool:
    """Terminate *record*'s process and verify the tree that belongs to it.

    Parameters
    ----------
    record : StandInRecord
        The stand-in's recorded identity.
    bound : float
        How long to wait for the process or group to exit after each signal.

    Returns
    -------
    bool
        True when the recorded process and, where it led its own process
        group, that group are gone; False when they outlived *bound* after
        ``SIGKILL``.
    """
    if record.pgid == record.pid:
        return _terminate_group(record.pgid, bound=bound)
    return _terminate_pid(record.pid, bound=bound)


def _terminate_group(group: int, *, bound: float) -> bool:
    """Terminate process group *group* and report whether it emptied."""
    try:
        _signal_group(group, signal.SIGTERM)
    except ProcessLookupError:
        return True
    if _await(lambda: not _exists_group(group), bound, group):
        return True
    try:
        _signal_group(group, signal.SIGKILL)
    except ProcessLookupError:
        return True
    return _await(lambda: not _exists_group(group), bound, group)


def _terminate_pid(pid: int, *, bound: float) -> bool:
    """Terminate process *pid* and report whether it exited.

    A zombie answers signal zero until its parent reaps it. When this process
    is the stand-in's parent (in a test driving the control with a local
    process), the reap is attempted between polls so the exit becomes visible
    promptly; a stand-in that was not our child is reaped by its own parent.

    Returns
    -------
    bool
        True when the process is gone; False when it outlived *bound* after
        ``SIGKILL``.
    """
    try:
        _signal_pid(pid, signal.SIGTERM)
    except ProcessLookupError:
        return True
    if _await(lambda: not _exists_pid(pid), bound, pid):
        return True
    try:
        _signal_pid(pid, signal.SIGKILL)
    except ProcessLookupError:
        return True
    return _await(lambda: not _exists_pid(pid), bound, pid)


def _await(predicate: cabc.Callable[[], bool], bound: float, pid: int) -> bool:
    """Poll *predicate* until it holds or *bound* seconds pass."""
    deadline = time.monotonic() + bound
    while time.monotonic() < deadline:
        if predicate():
            return True
        _reap(pid)
        time.sleep(POLL_SECONDS)
    return predicate()


def _reap(pid: int) -> None:
    """Reap *pid* if it is this process's exited child, without blocking."""
    with contextlib.suppress(ChildProcessError):
        os.waitpid(pid, os.WNOHANG)


def _signal_pid(pid: int, sig: int) -> None:
    """Send *sig* to process *pid*; a separate seam for the tests."""
    os.kill(pid, sig)


def _signal_group(group: int, sig: int) -> None:
    """Send *sig* to process group *group*; a separate seam for the tests."""
    os.killpg(group, sig)


def _exists_group(group: int) -> bool:
    """Return whether process group *group* still has any member."""
    try:
        _signal_group(group, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _exists_pid(pid: int) -> bool:
    """Return whether process *pid* still exists."""
    try:
        _signal_pid(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True
