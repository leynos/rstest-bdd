"""Find and reclaim the process groups of a supervised runner's children.

The supervisor starts its runner in one session, and the runner starts the
bounded child in another. The child publishes its process-group id from its
``preexec`` hook before ``exec``, so a runner that stalls before its own
publication cannot hide that group. Process-table discovery is a second,
independent route. The outer test wrapper reads both recorded files and uses
discovery when the supervisor's own cleanup fails, stalls, or is abandoned at
its grace deadline.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs a fixed ps listing.
import time
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    from public_api_bounded_supervisor import SupervisedRun

#: How long the fallback POSIX ``ps`` listing may take.
PS_TIMEOUT_SECONDS = 1.0


class ProcessDiscoveryError(RuntimeError):
    """Process-table discovery could not be completed."""


def read_pid(path: Path) -> int | None:
    """Return the process id recorded in *path*, or ``None`` when absent."""
    try:
        return int(path.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return None


def signal_group(pid: int, sig: int) -> None:
    """Send *sig* to the process group identified by *pid*."""
    with contextlib.suppress(OSError):
        os.killpg(pid, sig)


def group_exists(group: int) -> bool:
    """Return whether process group *group* still has a member."""
    try:
        os.killpg(group, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def await_group_gone(group: int, deadline: float, poll_seconds: float) -> None:
    """Wait until *deadline* for *group* to have no members."""
    while time.monotonic() < deadline:
        if not group_exists(group):
            return
        time.sleep(poll_seconds)


def await_groups(
    groups: set[int], *, cleanup_seconds: float, poll_seconds: float
) -> None:
    """Wait boundedly for every group in *groups* to have no members."""
    gone_by = time.monotonic() + cleanup_seconds
    for group in sorted(groups):
        await_group_gone(group, gone_by, poll_seconds)


def _proc_child_groups(parent_pid: int) -> tuple[int, ...]:
    """Return child process groups discovered from Linux ``/proc``."""
    groups: set[int] = set()
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            stat = (entry / "stat").read_text(encoding="utf-8")
            tail = stat.rsplit(")", 1)[1].split()
            parent = int(tail[1])
            group = int(tail[2])
        except OSError, IndexError, ValueError:
            continue
        if parent == parent_pid and group not in {0, parent_pid}:
            groups.add(group)
    return tuple(sorted(groups))


def _parse_ps_groups(output: str, parent_pid: int) -> tuple[int, ...]:
    """Return child groups parsed from POSIX ``ps`` *output*."""
    groups: set[int] = set()
    for line in output.splitlines():
        fields = line.split()
        try:
            _pid, parent, group = (int(field) for field in fields)
        except ValueError:
            continue
        if parent == parent_pid and group not in {0, parent_pid}:
            groups.add(group)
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
    """Return process groups led by direct children of *parent_pid*."""
    if Path("/proc").is_dir():
        try:
            return _proc_child_groups(parent_pid)
        except OSError:
            pass
    return _ps_child_groups(parent_pid)


def _recorded_child_groups(child_pid_file: Path, early_pid_file: Path) -> set[int]:
    """Return child process groups recorded by the runner or its child."""
    groups: set[int] = set()
    for pid_file in (child_pid_file, early_pid_file):
        pid = read_pid(pid_file)
        if pid is not None:
            groups.add(pid)
    return groups


def cleanup_recorded(run: SupervisedRun) -> None:
    """Kill any process groups recorded for a run whose report failed."""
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
    are sufficient when the child published before exec. A child that could
    not publish aborts before it runs, so discovery failure cannot hide a live
    group behind a missing publication.

    Returns
    -------
    set[int]
        Every group targeted, including the leader's own group.
    """
    signal_group(leader_pid, signal.SIGSTOP)
    children: set[int] = set()
    with contextlib.suppress(ProcessDiscoveryError):
        children.update(child_process_groups(leader_pid))
    children.update(_recorded_child_groups(child_pid_file, early_pid_file))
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
    """Reclaim a runner left alive after its supervisor exited."""
    runner_pid = read_pid(run.runner_pid_file)
    if runner_pid is None or not group_exists(runner_pid):
        return
    groups = kill_tree(runner_pid, run.child_pid_file, run.child_early_pid_file)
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
    """Stop *supervisor* and reclaim runner, child, and recorded groups."""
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


#: Test seam forcing the child's early publication hook to fail.
EARLY_PUBLICATION_FAILURE_ENV = "PUBLIC_API_TEST_FAIL_EARLY_CHILD_PUBLICATION"


def recorded_child_pids(*pid_files: Path) -> set[int]:
    """Return every child process-group id recorded in *pid_files*."""
    recorded: set[int] = set()
    for path in pid_files:
        pid = read_pid(path)
        if pid is not None:
            recorded.add(pid)
    return recorded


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

    Returns
    -------
    set[int] | None
        The discovered or recorded child groups, or ``None`` when discovery
        failed before any group was recorded.
    """
    for _ in range(10):
        recorded = recorded_child_pids(run.child_pid_file, run.child_early_pid_file)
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
    """Kill *runner* and its child groups, leaving it if discovery fails."""
    signal_group(runner.pid, signal.SIGSTOP)
    groups = discover_child_groups(runner, run, poll_seconds=poll_seconds)
    if groups is None:
        return False
    groups.update(recorded_child_pids(run.child_pid_file, run.child_early_pid_file))
    signal_group(runner.pid, signal.SIGKILL)
    for group in sorted(groups):
        signal_group(group, signal.SIGKILL)
    with contextlib.suppress(subprocess.TimeoutExpired):
        runner.wait(timeout=cleanup_seconds)
    gone_by = time.monotonic() + cleanup_seconds
    for group in sorted(groups | {runner.pid}):
        await_group_gone(group, gone_by, poll_seconds)
    return True


def write_process_group(path_text: str) -> None:
    """Write the forked child's process-group id to *path_text*.

    This runs in the child after ``setsid`` and before ``exec``. Raising here
    aborts the spawn, so no child process can run without its group recorded.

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
