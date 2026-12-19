"""Find and reclaim the process groups of a supervised runner's children.

The supervisor starts its runner in one session, and the runner starts the
bounded child in another. The child publishes its process-group id from its
``preexec`` hook before ``exec``, so a runner that stalls before its own
publication cannot hide that group. Process-table discovery is a second,
independent route. A pre-exec hook that cannot publish aborts the spawn; a hook
that stalls before writing leaves only the forked hook process in an unrecorded
group, and no gate program has started. The outer test wrapper reads both
recorded files and uses discovery when the supervisor's own cleanup fails,
stalls, or is abandoned at its grace deadline.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs a fixed ps listing.
import time
import typing as typ
from pathlib import Path

from public_api_process_signals import (
    await_group_gone,
    await_groups,
    group_exists,
    read_pid,
    signal_group,
)

if typ.TYPE_CHECKING:
    from public_api_bounded_supervisor import SupervisedRun

#: How long the fallback POSIX ``ps`` listing may take.
PS_TIMEOUT_SECONDS = 1.0


class ProcessDiscoveryError(RuntimeError):
    """Process-table discovery could not be completed."""


def _is_child_group(parent: int, group: int, parent_pid: int) -> bool:
    """Return whether *group* is a child group of *parent_pid*."""
    return parent == parent_pid and group not in {0, parent_pid}


def _proc_child_group(entry: Path, parent_pid: int) -> int | None:
    """Return the matching child group recorded in one ``/proc`` entry."""
    if not entry.name.isdigit():
        return None
    try:
        stat = (entry / "stat").read_text(encoding="utf-8")
        tail = stat.rsplit(")", 1)[1].split()
        parent = int(tail[1])
        group = int(tail[2])
    except OSError, IndexError, ValueError:
        return None
    return group if _is_child_group(parent, group, parent_pid) else None


def _proc_child_groups(parent_pid: int) -> tuple[int, ...]:
    """Return child process groups discovered from Linux ``/proc``."""
    groups = {
        group
        for entry in Path("/proc").iterdir()
        if (group := _proc_child_group(entry, parent_pid)) is not None
    }
    return tuple(sorted(groups))


def _ps_child_group(line: str, parent_pid: int) -> int | None:
    """Return the matching child group recorded in one ``ps`` line."""
    try:
        _pid, parent, group = (int(field) for field in line.split())
    except ValueError:
        return None
    return group if _is_child_group(parent, group, parent_pid) else None


def _parse_ps_groups(output: str, parent_pid: int) -> tuple[int, ...]:
    """Return child groups parsed from POSIX ``ps`` *output*."""
    groups = {
        group
        for line in output.splitlines()
        if (group := _ps_child_group(line, parent_pid)) is not None
    }
    return tuple(sorted(groups))


def _ps_child_groups(parent_pid: int) -> tuple[int, ...]:
    """Return child process groups discovered with POSIX ``ps``."""
    try:
        completed = subprocess.run(
            ["ps", "-A", "-o", "pid=,ppid=,pgid="],  # ruff: ignore[start-process-with-partial-path] - ps comes from PATH.
            capture_output=True,
            text=True,
            timeout=PS_TIMEOUT_SECONDS,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        message = f"discovering child groups of {parent_pid} timed out"
        raise ProcessDiscoveryError(message) from error
    except OSError as error:
        message = f"could not run ps to discover child groups of {parent_pid}"
        raise ProcessDiscoveryError(message) from error
    if completed.returncode != 0:
        message = (
            f"ps could not discover child groups of {parent_pid}: "
            f"status {completed.returncode}"
        )
        raise ProcessDiscoveryError(message)
    return _parse_ps_groups(completed.stdout, parent_pid)


def child_process_groups(parent_pid: int) -> tuple[int, ...]:
    """Return process groups led by direct children of *parent_pid*.

    Parameters
    ----------
    parent_pid : int
        The parent whose direct children are inspected.

    Returns
    -------
    tuple[int, ...]
        The sorted child process-group ids, excluding *parent_pid* and zero.
        A failed fallback ``ps`` discovery propagates as
        `ProcessDiscoveryError`.
    """
    if Path("/proc").is_dir():
        try:
            return _proc_child_groups(parent_pid)
        except OSError:
            pass
    return _ps_child_groups(parent_pid)


def _recorded_child_pids(*pid_files: Path) -> set[int]:
    """Return the parseable child groups recorded in *pid_files*."""
    return {pid for path in pid_files if (pid := read_pid(path)) is not None}


def cleanup_recorded(run: SupervisedRun) -> None:
    """Kill any process groups recorded for a run whose report failed.

    Parameters
    ----------
    run : SupervisedRun
        The supervised run whose runner, child, and early child pid files are
        read and signalled.
    """
    for pid_file in (
        run.runner_pid_file,
        run.child_pid_file,
        run.child_early_pid_file,
    ):
        pid = read_pid(pid_file)
        if pid is not None:
            signal_group(pid, signal.SIGKILL)


def kill_tree(leader_pid: int, child_pid_file: Path, early_pid_file: Path) -> set[int]:
    """Stop *leader_pid*, kill its child groups, and return every group.

    Discovery failures are suppressed because the recorded child-group files
    are sufficient once pre-exec publication completes. A child whose hook
    cannot publish aborts before any program starts. If the hook itself stalls
    before writing its file, only the forked hook process exists in an
    unrecorded group; with discovery also unavailable that process cannot be
    identified, and no gate program has started in that window.

    Parameters
    ----------
    leader_pid : int
        The process-group leader to stop and kill.
    child_pid_file : Path
        The file where the runner records the child's process-group id.
    early_pid_file : Path
        The file where the child's pre-exec hook records its process-group id.

    Returns
    -------
    set[int]
        Every group targeted, including the leader's own group.
    """
    signal_group(leader_pid, signal.SIGSTOP)
    children: set[int] = set()
    with contextlib.suppress(ProcessDiscoveryError):
        children.update(child_process_groups(leader_pid))
    children.update(_recorded_child_pids(child_pid_file, early_pid_file))
    for group in sorted(children):
        signal_group(group, signal.SIGKILL)
    signal_group(leader_pid, signal.SIGKILL)
    return children | {leader_pid}


def reclaim_leftover_runner(
    run: SupervisedRun,
    *,
    cleanup_seconds: float,
    poll_seconds: float,
) -> None:
    """Reclaim a runner left alive after its supervisor exited.

    Recorded child groups are reclaimed even when the runner's own group is
    absent or has already exited, because a child can outlive its runner.

    Parameters
    ----------
    run : SupervisedRun
        The supervised run whose recorded runner and child groups are checked.
    cleanup_seconds : float
        How long to wait for targeted groups to empty.
    poll_seconds : float
        How long to sleep between group probes.
    """
    runner_pid = read_pid(run.runner_pid_file)
    if runner_pid is not None and group_exists(runner_pid):
        groups = kill_tree(runner_pid, run.child_pid_file, run.child_early_pid_file)
    else:
        groups = _recorded_child_pids(run.child_pid_file, run.child_early_pid_file)
        for group in sorted(groups):
            signal_group(group, signal.SIGKILL)
    await_groups(groups, cleanup_seconds=cleanup_seconds, poll_seconds=poll_seconds)


def _reclaim_supervisor_children(supervisor_pid: int, run: SupervisedRun) -> set[int]:
    """Reclaim the supervisor's child groups and return every found group."""
    groups: set[int] = set()
    runner_pid = read_pid(run.runner_pid_file)
    if runner_pid is not None and group_exists(runner_pid):
        groups.update(
            kill_tree(runner_pid, run.child_pid_file, run.child_early_pid_file)
        )
    try:
        direct = child_process_groups(supervisor_pid)
    except ProcessDiscoveryError:
        direct = ()
    for group in direct:
        if group == supervisor_pid or group in groups:
            continue
        if group_exists(group):
            groups.update(
                kill_tree(group, run.child_pid_file, run.child_early_pid_file)
            )
    return groups


def abandon_supervisor(
    supervisor: subprocess.Popen[bytes],
    run: SupervisedRun,
    *,
    cleanup_seconds: float,
    poll_seconds: float,
) -> None:
    """Stop *supervisor* and reclaim runner, child, and recorded groups.

    Parameters
    ----------
    supervisor : subprocess.Popen[bytes]
        The supervisor process to stop and kill.
    run : SupervisedRun
        The supervised run whose recorded groups are also cleaned up.
    cleanup_seconds : float
        How long to wait for the supervisor and targeted groups to exit.
    poll_seconds : float
        How long to sleep between group probes.
    """
    signal_group(supervisor.pid, signal.SIGSTOP)
    groups = _reclaim_supervisor_children(supervisor.pid, run)
    for group in sorted(groups - {supervisor.pid}):
        signal_group(group, signal.SIGKILL)
    signal_group(supervisor.pid, signal.SIGKILL)
    cleanup_recorded(run)
    with contextlib.suppress(subprocess.TimeoutExpired):
        supervisor.wait(timeout=cleanup_seconds)
    await_groups(
        groups | {supervisor.pid},
        cleanup_seconds=cleanup_seconds,
        poll_seconds=poll_seconds,
    )


def _discovery_result(runner_pid: int) -> set[int] | None:
    """Return discovered child groups, or ``None`` if discovery failed."""
    try:
        return set(child_process_groups(runner_pid))
    except ProcessDiscoveryError:
        return None


def discover_child_groups(
    runner: subprocess.Popen[bytes],
    run: SupervisedRun,
    *,
    poll_seconds: float,
) -> set[int] | None:
    """Return child groups of *runner*, or ``None`` if discovery failed.

    The child publishes its group in *run.child_early_pid_file* from its
    ``preexec`` hook before it execs, so a stalled or killed runner cannot
    hide the group. Process-table discovery remains the fallback for a runner
    whose child started without that publication.

    Parameters
    ----------
    runner : subprocess.Popen[bytes]
        The runner whose direct children are discovered.
    run : SupervisedRun
        The supervised run whose recorded child-group files are read.
    poll_seconds : float
        How long to sleep between discovery attempts.

    Returns
    -------
    set[int] | None
        The discovered or recorded child groups, or ``None`` when discovery
        failed before any group was recorded.
    """
    for _ in range(10):
        recorded = _recorded_child_pids(run.child_pid_file, run.child_early_pid_file)
        if recorded:
            return recorded
        discovered = _discovery_result(runner.pid)
        if discovered is None:
            return None
        if discovered or runner.poll() is not None:
            return discovered
        time.sleep(poll_seconds)
    return set()


def end_groups(
    runner: subprocess.Popen[bytes],
    run: SupervisedRun,
    *,
    cleanup_seconds: float,
    poll_seconds: float,
) -> bool:
    """Kill *runner* and its child groups, leaving it if discovery fails.

    Parameters
    ----------
    runner : subprocess.Popen[bytes]
        The runner to stop and kill with its child groups.
    run : SupervisedRun
        The supervised run whose recorded child-group files are read.
    cleanup_seconds : float
        How long to wait for the runner and child groups to exit.
    poll_seconds : float
        How long to sleep between group probes.

    Returns
    -------
    bool
        ``True`` when cleanup ran, or ``False`` when discovery failed before
        any group could be identified.
    """
    signal_group(runner.pid, signal.SIGSTOP)
    groups = discover_child_groups(runner, run, poll_seconds=poll_seconds)
    if groups is None:
        return False
    groups.update(_recorded_child_pids(run.child_pid_file, run.child_early_pid_file))
    signal_group(runner.pid, signal.SIGKILL)
    for group in sorted(groups):
        signal_group(group, signal.SIGKILL)
    with contextlib.suppress(subprocess.TimeoutExpired):
        runner.wait(timeout=cleanup_seconds)
    gone_by = time.monotonic() + cleanup_seconds
    for group in sorted(groups | {runner.pid}):
        await_group_gone(group, gone_by, poll_seconds)
    return True


#: Test seam forcing the child's early publication hook to fail.
EARLY_PUBLICATION_FAILURE_ENV = "PUBLIC_API_TEST_FAIL_EARLY_CHILD_PUBLICATION"


def write_process_group(path_text: str) -> None:
    """Write the forked child's process-group id to *path_text*.

    This runs in the child after ``setsid`` and before ``exec``. Raising here
    aborts the spawn, so no child process can run without its group recorded.

    Parameters
    ----------
    path_text : str
        The path where the child records its process-group id.

    Raises
    ------
    OSError
        When the forced test seam fires or the file cannot be written.
    """
    if os.environ.get(EARLY_PUBLICATION_FAILURE_ENV):
        message = "forced early child publication failure"
        raise OSError(message)
    descriptor = os.open(path_text, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
        handle.write(f"{os.getpid()}\n")
