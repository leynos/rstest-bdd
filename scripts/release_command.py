"""Run release tooling commands in isolated environments through Cuprum.

Every child process the release gate starts — ``cargo``, ``rustc``, ``git`` —
goes through one small wrapper here rather than :mod:`subprocess`. Each call
builds a one-program Cuprum catalogue for the executable it starts, captured
output is returned as text, and a timeout is always explicit so a stuck
compiler cannot hang the gate. Environment variables are passed as a complete
replacement environment, which is what makes the isolated consumer ``CARGO_HOME``
and the scrubbed ``RUSTFLAGS``/``RUSTC_WRAPPER`` controlled by this gate.
"""

import dataclasses as dc
import os
import typing as typ

from cuprum import (
    ExecutionContext,
    Program,
    ProgramCatalogue,
    ProjectSettings,
    RunOutputOptions,
    TimeoutExpired,
    UnknownProgramError,
    sh,
)
from cuprum.context import EnvMode

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from cuprum.sh.safe_cmd import SafeCmd

#: Wall-clock seconds one child command may run before it is terminated.
DEFAULT_TIMEOUT_SECONDS = 1800.0

#: Environment variables that select a compiler, resolver policy or flags.
#: They are dropped before a release command runs, so the consumer sees only
#: the toolchain and settings the gate chose.
_SCRUBBED_PREFIXES = ("CARGO", "RUSTC", "RUSTDOC", "RUSTFLAGS", "RUSTUP_TOOLCHAIN")
_SCRUBBED_NAMES = frozenset({"RUSTUP_HOME", "PYTEST_ADDOPTS"})

#: Git variables that would redirect a command to another repository.
_GIT_LOCATION = frozenset({
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_WORK_TREE",
})


class ReleaseGateError(RuntimeError):
    """A release qualification or publication condition failed by name."""


@dc.dataclass(frozen=True, slots=True)
class CommandOutcome:
    """The outcome of one completed command.

    Attributes
    ----------
    program:
        Executable that ran.
    argv:
        Arguments after the program name.
    exit_code:
        Process exit status, or ``None`` when the child timed out.
    stdout:
        Captured standard output.
    stderr:
        Captured standard error.
    timed_out:
        Whether the wall-clock bound expired before the child exited.
    """

    program: str
    argv: tuple[str, ...]
    exit_code: int | None
    stdout: str
    stderr: str
    timed_out: bool = False

    @property
    def is_success(self) -> bool:
        """Whether the child exited with status zero."""
        return self.exit_code == 0

    @property
    def status(self) -> str:
        """Short status label: ``timeout`` or the exit status."""
        return "timeout" if self.timed_out else f"exit {self.exit_code}"

    def require(self, subject: str) -> CommandOutcome:
        """Raise when the command failed, naming *subject* and its stderr."""
        if self.is_success:
            return self
        tail = (self.stderr or self.stdout).strip()[-2000:]
        message = f"{subject} failed ({self.status}): {tail}"
        raise ReleaseGateError(message)


def _catalogue_for(program: Program) -> ProgramCatalogue:
    """Return a one-program catalogue for *program*."""
    return ProgramCatalogue(
        projects=(
            ProjectSettings(
                name="rstest-bdd-release",
                programs=(program,),
                documentation_locations=("docs/releasing-crates.md",),
                noise_rules=(),
            ),
        )
    )


def _scrubbed_environment(inherited: cabc.Mapping[str, str]) -> dict[str, str]:
    """Return *inherited* without compiler, Cargo or Git location settings."""
    return {
        key: value
        for key, value in inherited.items()
        if not (
            key.startswith(_SCRUBBED_PREFIXES)
            or key in _SCRUBBED_NAMES
            or key in _GIT_LOCATION
        )
    }


def run_command(
    argv: cabc.Sequence[str],
    *,
    cwd: Path | None = None,
    env: cabc.Mapping[str, str] | None = None,
    timeout: float = DEFAULT_TIMEOUT_SECONDS,
) -> CommandOutcome:
    """Run ``argv`` once and return its captured outcome.

    Parameters
    ----------
    argv:
        The program followed by its arguments.
    cwd:
        Working directory for the child.
    env:
        Complete environment for the child. ``None`` runs with a scrubbed copy
        of *inherited* (or the current process environment) so inherited
        Cargo and compiler configuration cannot leak into the consumer.
    timeout:
        Seconds before the child is terminated.

    Returns
    -------
    CommandOutcome
        Exit status and captured streams. A timeout is reported with
        ``timed_out=True`` rather than raised, so callers record the stage.

    Raises
    ------
    ReleaseGateError
        If *argv* is empty or the command cannot be started.
    """
    if not argv:
        message = "cannot run an empty command"
        raise ReleaseGateError(message)
    command = _sh_command(argv)
    context = _execution_context(cwd, env)
    return _run_sync(command, context, argv, timeout)


def _run_sync(
    command: SafeCmd,
    context: ExecutionContext,
    argv: cabc.Sequence[str],
    timeout: float,
) -> CommandOutcome:
    """Run *command* synchronously and return its recorded outcome."""
    try:
        result = command.run_sync(
            output=RunOutputOptions(capture=True),
            context=context,
            timeout=timeout,
        )
    except TimeoutExpired as error:
        return _outcome(
            argv,
            None,
            str(error.stdout or ""),
            str(error.stderr or ""),
        )
    except OSError as error:
        message = f"cannot start {argv[0]!r}: {error}"
        raise ReleaseGateError(message) from error
    return _outcome(argv, result.exit_code, result.stdout or "", result.stderr or "")


def _sh_command(argv: cabc.Sequence[str]) -> SafeCmd:
    """Return the Cuprum command for *argv*, refusing an unknown program."""
    program = Program(argv[0])
    try:
        return sh.make(program, catalogue=_catalogue_for(program))(*argv[1:])
    except UnknownProgramError as error:
        message = f"cannot build command for {argv[0]!r}: {error}"
        raise ReleaseGateError(message) from error


def _execution_context(
    cwd: Path | None, env: cabc.Mapping[str, str] | None
) -> ExecutionContext:
    """Return the child execution context for *cwd* and *env*."""
    environment = dict(env) if env is not None else _scrubbed_environment(os.environ)
    return ExecutionContext(
        cwd=cwd,
        env=environment,
        env_mode=EnvMode.REPLACE,
    )


def _outcome(
    argv: cabc.Sequence[str],
    exit_code: int | None,
    stdout: str,
    stderr: str,
) -> CommandOutcome:
    """Return a recorded command outcome."""
    return CommandOutcome(
        program=str(argv[0]),
        argv=tuple(argv[1:]),
        exit_code=exit_code,
        stdout=stdout,
        stderr=stderr,
        timed_out=exit_code is None,
    )
