"""Start one variant-admission validation step against an isolated target root.

The step module owns the argv builders and bounds; this module turns them into
processes. It hands each step the command-boundary report path and clears any
inherited activation marker, so a checker launched from an activated shell
cannot silently activate an ordinary runner route. The preparation routes carry
their own command-local marker from the Makefile recipe or workflow command.
"""

import contextlib
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs fixed argvs; no shell.
import typing as typ

from prepared_fixture_step import VARIANT_ADMISSION_REPORT_ENV
from prepared_fixture_tree import settle
from variant_admission_workflow_report import report_path
from variant_admission_workflow_step import (
    REPO_ROOT,
    STEP_TIMEOUT_SECONDS,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

#: The command-local variable that activates the preparation hook.
PREPARATION_MARKER_ENV = "RSTEST_BDD_VARIANT_ADMISSION_PREPARE"


def _step_environment(
    target_dir: Path, env_overrides: dict[str, str] | None
) -> dict[str, str]:
    """Return the environment one checker step runs under.

    Parameters
    ----------
    target_dir : Path
        The isolated target root every step shares.
    env_overrides : dict[str, str] | None
        Extra environment values for the step.

    Returns
    -------
    dict[str, str]
        The environment with inherited activation cleared.
    """
    env = os.environ.copy()
    env.pop(PREPARATION_MARKER_ENV, None)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env[VARIANT_ADMISSION_REPORT_ENV] = str(report_path(target_dir))
    if env_overrides:
        env.update(env_overrides)
    return env


def run_step(
    argv: list[str],
    *,
    target_dir: Path,
    env_overrides: dict[str, str] | None = None,
    timeout_seconds: float = STEP_TIMEOUT_SECONDS,
) -> subprocess.CompletedProcess[str]:
    """Run one validation command against *target_dir*.

    Only ``CARGO_TARGET_DIR``, the command-boundary report path and any
    ``env_overrides`` are set. ``RUSTFLAGS`` and the other build settings stay
    the Makefile's to own for the Make-routed steps, so preparation and
    consumers cannot disagree about the environment fingerprint.

    Parameters
    ----------
    argv : list[str]
        The command and its arguments.
    target_dir : Path
        The isolated target root every step shares.
    env_overrides : dict[str, str] | None
        Extra environment values for the plain Cargo route, which must match
        the preparation's effective environment.
    timeout_seconds : float
        The wall-clock bound for the step. Assertion steps keep
        ``STEP_TIMEOUT_SECONDS``; the preparation step passes
        ``PREPARATION_TIMEOUT_SECONDS`` so its own shared deadline can run
        its course.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The captured result, never raised on a non-zero status.

    Raises
    ------
    subprocess.TimeoutExpired
        When the step outlives *timeout_seconds*.
    KeyboardInterrupt
        When the driver is interrupted while the step runs.
    """
    env = _step_environment(target_dir, env_overrides)
    with contextlib.ExitStack() as stack:
        process = stack.enter_context(
            subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
                argv,
                cwd=REPO_ROOT,
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                start_new_session=True,
            )
        )
        try:
            stdout, stderr = process.communicate(timeout=timeout_seconds)
        except subprocess.TimeoutExpired, KeyboardInterrupt:
            settle(stack, process)
            raise
        return subprocess.CompletedProcess(argv, process.returncode, stdout, stderr)


def start_step(
    argv: list[str],
    *,
    target_dir: Path,
    env_overrides: dict[str, str] | None = None,
    log_path: Path | None = None,
) -> subprocess.Popen[str]:
    """Start one validation command against *target_dir* without waiting.

    Used by the interrupted-preparation control, which must signal the whole
    process tree while it is still starting the preparation. The environment is
    assembled exactly as [`run_step`] assembles it, so the step records its
    fixture commands and resolves the same target tree.

    Parameters
    ----------
    argv : list[str]
        The command and its arguments.
    target_dir : Path
        The isolated target root every step shares.
    env_overrides : dict[str, str] | None
        Extra environment values for the step.
    log_path : Path | None
        When given, the step's stdout and stderr are written to this file
        (created if its directory is missing) instead of pipes, so a caller
        that leaves the step running can inspect its output without reading a
        pipe that may fill. A failure to create or open the file propagates as
        an [`OSError`].

    Returns
    -------
    subprocess.Popen[str]
        The running step in its own process group. The caller owns reaping it,
        which [`prepared_fixture_tree.settle`] does.
    """
    env = _step_environment(target_dir, env_overrides)
    if log_path is not None:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        with log_path.open("w", encoding="utf-8") as log:
            return subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
                argv,
                cwd=REPO_ROOT,
                env=env,
                stdout=log,
                stderr=subprocess.STDOUT,
                text=True,
                start_new_session=True,
            )
    return subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        argv,
        cwd=REPO_ROOT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    )
