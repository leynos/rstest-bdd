#!/usr/bin/env python3
"""Run warm-up recipes with bounded output, deadlines and cache statistics.

Child processes run in their own process group so a timeout terminates the
whole tree, output is drained concurrently but only a bounded tail is retained,
and every recipe is bracketed by sccache statistics snapshots. A failed or
timed-out command raises :class:`WarmupError` naming its argv and directory.
"""

import contextlib
import dataclasses
import os
import shutil
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - Popen receives fixed argv and no shell.
import threading
import time
import typing as typ

from plumbum import CommandNotFound, local
from warm_fixture_errors import OUTPUT_TAIL_LIMIT, WarmupError, fail_command
from warm_fixture_stats import format_report, stats_delta

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from warm_fixture_recipe_model import CommandSpec, Recipe

#: Maximum characters retained from each child stream.
CAPTURE_LIMIT = 65_536

#: Poll interval while waiting for a child process.
_POLL_INTERVAL = 0.05

#: Grace period for readers and for a killed process to be reaped.
_CLEANUP_TIMEOUT = 5.0


@dataclasses.dataclass(frozen=True, slots=True)
class ProcessOutput:
    """Bounded output and status of a completed child process."""

    returncode: int
    stdout: str
    stderr: str


@dataclasses.dataclass(frozen=True, slots=True)
class ExecutionEffects:
    """Injected statistics reader, clock and report sink."""

    read_stats: cabc.Callable[[], dict[str, object]]
    print_line: cabc.Callable[[str], None]
    clock: cabc.Callable[[], float] = time.monotonic


class _TailBuffer:
    """A bounded tail collector safe for one reader thread."""

    def __init__(self) -> None:
        """Create an empty bounded buffer."""
        self._text = ""

    def append(self, chunk: str) -> None:
        """Append *chunk* and retain only the trailing :data:`CAPTURE_LIMIT`."""
        self._text = (self._text + chunk)[-CAPTURE_LIMIT:]

    @property
    def value(self) -> str:
        """Retained text."""
        return self._text


@dataclasses.dataclass(frozen=True, slots=True)
class _Capture:
    """A running process together with its drained output buffers."""

    process: subprocess.Popen[str]
    stdout: _TailBuffer
    stderr: _TailBuffer
    readers: tuple[threading.Thread, ...]

    def output(self) -> str:
        """Return the combined bounded output."""
        return _combined_output(self.stdout.value, self.stderr.value)


def _drain(stream: typ.TextIO, sink: _TailBuffer) -> None:
    """Drain a text stream into *sink* until end of file."""
    while True:
        chunk = stream.read(8192)
        if not chunk:
            return
        sink.append(chunk)


def _spawn(spec: CommandSpec) -> subprocess.Popen[str]:
    """Spawn *spec* in a new session with its supplied environment."""
    with local.env():
        local.env.clear()
        local.env.update(spec.env)
        command = local[spec.argv[0]][spec.argv[1:]]
        return typ.cast(
            "subprocess.Popen[str]",
            command.popen(
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="replace",
                new_session=True,
                cwd=str(spec.cwd),
            ),
        )


def _terminate_group(process: subprocess.Popen[str]) -> None:
    """Kill *process* and its process group, falling back to the child."""
    if os.name == "posix":
        with contextlib.suppress(ProcessLookupError):
            os.killpg(process.pid, signal.SIGKILL)
        return
    process.kill()


def _wait_for_exit(process: subprocess.Popen[str], timeout: float) -> bool:
    """Wait until *process* exits or *timeout* elapses."""
    deadline = time.monotonic() + timeout
    while process.poll() is None:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            return False
        with contextlib.suppress(subprocess.TimeoutExpired):
            process.wait(timeout=min(_POLL_INTERVAL, remaining))
    return True


def _join(readers: tuple[threading.Thread, ...], timeout: float) -> None:
    """Join every reader thread, allowing *timeout* seconds each."""
    for reader in readers:
        reader.join(timeout=timeout)


def _combined_output(stdout: str, stderr: str) -> str:
    """Format bounded stdout and stderr for diagnostics."""
    parts: list[str] = []
    if stdout:
        parts.append(f"stdout:\n{stdout}")
    if stderr:
        parts.append(f"stderr:\n{stderr}")
    return "\n".join(parts)[-CAPTURE_LIMIT:]


def _launch(spec: CommandSpec) -> _Capture:
    """Spawn *spec* and start draining its output streams."""
    process = _spawn(spec)
    if process.stdout is None or process.stderr is None:
        process.kill()
        fail_command("spawned command exposed no output pipe", spec.argv, str(spec.cwd))
    stdout = _TailBuffer()
    stderr = _TailBuffer()
    readers = (
        threading.Thread(target=_drain, args=(process.stdout, stdout), daemon=True),
        threading.Thread(target=_drain, args=(process.stderr, stderr), daemon=True),
    )
    for reader in readers:
        reader.start()
    return _Capture(process, stdout, stderr, readers)


def _await_capture(capture: _Capture, spec: CommandSpec) -> ProcessOutput:
    """Wait for *capture*, enforcing its deadline and exit status."""
    process = capture.process
    if not _wait_for_exit(process, spec.timeout):
        _terminate_group(process)
        try:
            process.wait(timeout=_CLEANUP_TIMEOUT)
        except subprocess.TimeoutExpired:
            process.kill()
        _join(capture.readers, 2.0)
        fail_command(
            f"command timed out after {spec.timeout:g}s",
            spec.argv,
            str(spec.cwd),
            capture.output(),
        )
    _join(capture.readers, _CLEANUP_TIMEOUT)
    if process.returncode != 0:
        fail_command(
            f"command exited with status {process.returncode}",
            spec.argv,
            str(spec.cwd),
            capture.output(),
        )
    return ProcessOutput(process.returncode, capture.stdout.value, capture.stderr.value)


def run_command(spec: CommandSpec) -> ProcessOutput:
    """Run one bounded command, raising a named error on timeout or failure.

    Parameters
    ----------
    spec : CommandSpec
        The command vector, directory, environment and wall-clock bound.

    Returns
    -------
    ProcessOutput
        Captured bounded output and exit status on success.
    """
    try:
        capture = _launch(spec)
    except CommandNotFound as error:
        fail_command(f"command not found: {error.program}", spec.argv, str(spec.cwd))
    except OSError as error:
        fail_command(f"failed to start command: {error}", spec.argv, str(spec.cwd))
    return _await_capture(capture, spec)


def _call_prepare(recipe: Recipe) -> None:
    """Run a recipe's prepare hook, naming the recipe's first command on error."""
    if recipe.prepare is None:
        return
    try:
        recipe.prepare()
    except WarmupError:
        raise
    except (OSError, ValueError, shutil.Error) as error:
        first = recipe.commands[0]
        fail_command(
            f"recipe {recipe.name} prepare failed: {error}",
            first.argv,
            str(first.cwd),
            str(error)[-OUTPUT_TAIL_LIMIT:],
        )


def _call_cleanup(recipe: Recipe) -> None:
    """Run a recipe's cleanup hook, naming the recipe's first command on error."""
    if recipe.cleanup is None:
        return
    try:
        recipe.cleanup()
    except WarmupError:
        raise
    except (OSError, ValueError, shutil.Error) as error:
        first = recipe.commands[0]
        fail_command(
            f"recipe {recipe.name} cleanup failed: {error}",
            first.argv,
            str(first.cwd),
        )


def _cleanup_after_failure(recipe: Recipe, error: BaseException) -> None:
    """Run cleanup without replacing an in-flight recipe failure."""
    try:
        _call_cleanup(recipe)
    except WarmupError as cleanup_error:
        error.add_note(f"recipe cleanup also failed: {cleanup_error}")


def _run_prepared(recipe: Recipe) -> None:
    """Run a recipe's commands and always attempt its cleanup hook."""
    try:
        _call_prepare(recipe)
        for command in recipe.commands:
            run_command(command)
    except BaseException as error:
        _cleanup_after_failure(recipe, error)
        raise
    _call_cleanup(recipe)


def execute_recipes(recipes: cabc.Sequence[Recipe], effects: ExecutionEffects) -> None:
    """Execute *recipes* serially and print one report line per recipe.

    Parameters
    ----------
    recipes : cabc.Sequence[Recipe]
        Ordered allowlist to run.
    effects : ExecutionEffects
        Statistics reader, clock and report sink.
    """
    for recipe in recipes:
        before = effects.read_stats()
        started = effects.clock()
        _run_prepared(recipe)
        elapsed = effects.clock() - started
        after = effects.read_stats()
        delta = stats_delta(before, after)
        effects.print_line(format_report(recipe.name, elapsed, delta))
