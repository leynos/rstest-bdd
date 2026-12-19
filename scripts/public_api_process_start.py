"""Start one bounded child with an optional pre-exec publication hook.

The bounded runner starts its child in a new POSIX session so a timeout can
signal the whole process group. A caller may supply a hook that runs after
that session is created and before ``exec``; this lets the child publish its
own process-group id before running a program that could stall. A raising hook
prevents the program from starting at all.

Windows has no process group or pre-exec hook. Its child starts inside a Job
Object through :mod:`public_api_windows` instead.
"""

import contextlib
import dataclasses
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - fixed argv, no shell.
import typing as typ

import public_api_windows

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from public_api_timeout import ReapBounds


@dataclasses.dataclass(frozen=True, slots=True)
class ProcessStart:
    """One child start request for the bounded runner.

    Attributes
    ----------
    argv : collections.abc.Sequence[str]
        The fixed command and its arguments.
    cwd : pathlib.Path
        The working directory for the child.
    env : collections.abc.Mapping[str, str]
        The complete environment for the child.
    preexec : collections.abc.Callable[[], None] | None
        An optional POSIX hook run in the forked child after its new session
        is created and before ``exec``. A hook that raises prevents the
        program from starting.
    """

    argv: cabc.Sequence[str]
    cwd: Path
    env: cabc.Mapping[str, str]
    preexec: cabc.Callable[[], None] | None = None


def start_process(
    stack: contextlib.ExitStack,
    start: ProcessStart,
    *,
    bounds: ReapBounds,
    on_unwind: cabc.Callable[
        [subprocess.Popen[str], public_api_windows.WindowsJob | None], None
    ]
    | None = None,
) -> tuple[subprocess.Popen[str], public_api_windows.WindowsJob | None]:
    """Start the requested child owned by *stack*.

    On Windows the child starts suspended inside a Job Object, so the job
    callback is registered before the process's ``Popen`` cleanup runs. That
    way an unexpected unwind closes the job first and terminates the tree
    before ``Popen`` waits for it. When *on_unwind* is supplied, it is called
    before the stack's own process cleanup whenever an exception unwinds the
    stack, so a child started in its own POSIX session cannot survive an
    interrupt between startup and the caller's wait.

    Parameters
    ----------
    stack : contextlib.ExitStack
        The stack that owns the started child.
    start : ProcessStart
        The command, directory, environment, and optional pre-exec hook.
    bounds : ReapBounds
        The grace period and polling bounds used when Windows owns the child.
    on_unwind : collections.abc.Callable | None, default=None
        Optional cleanup called with the child and its job if the stack
        unwinds because an exception is propagating.

    Returns
    -------
    tuple[subprocess.Popen[str], public_api_windows.WindowsJob | None]
        The started child, and the Job Object owning its tree on Windows or
        ``None`` on POSIX.

    Raises
    ------
    ValueError
        When a pre-exec hook is supplied on Windows.
    """
    if typ.cast("str", os.name) != "posix":
        if start.preexec is not None:
            message = "preexec publication is only supported on POSIX"
            raise ValueError(message)
        process, job = public_api_windows.start_process(
            start.argv, cwd=start.cwd, env=start.env, bounds=bounds
        )
        stack.enter_context(process)
        stack.callback(job.close)
        if on_unwind is not None:
            stack.enter_context(_terminate_on_unwind(on_unwind, process, job))
        return process, job
    # The caller's stack owns the child, not this function's scope. The POSIX
    # runner is single-threaded, so the pre-exec hook is safe.
    # pylint: disable-next=consider-using-with,subprocess-popen-preexec-fn
    process = subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        tuple(start.argv),
        cwd=start.cwd,
        env=dict(start.env),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        # POSIX gives the child a group of its own so a timeout can signal
        # the tree.
        start_new_session=True,
        preexec_fn=start.preexec,
    )
    stack.enter_context(process)
    if on_unwind is not None:
        stack.enter_context(_terminate_on_unwind(on_unwind, process, None))
    return process, None


@contextlib.contextmanager
def _terminate_on_unwind(
    on_unwind: cabc.Callable[
        [subprocess.Popen[str], public_api_windows.WindowsJob | None], None
    ],
    process: subprocess.Popen[str],
    job: public_api_windows.WindowsJob | None,
) -> cabc.Generator[None]:
    """Call *on_unwind* if the owning stack unwinds with an exception."""
    try:
        yield
    except BaseException:
        on_unwind(process, job)
        raise
