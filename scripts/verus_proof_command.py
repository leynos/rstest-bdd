"""Shared command and evidence helpers for the Verus proof runner.

The proof gates share one bounded child runner, one transcript combiner, and
one fresh-evidence writer. Keeping them here leaves the gate policy in
``verus_proof_runner`` and gives the timeout and missing-tool translation a
single testable surface.
"""

import dataclasses as dc
import json
import os
import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the pinned prover-tools command as a bounded child.
import tempfile
import typing as typ
from pathlib import Path

from public_api_bounded import TreeSurvivedError, run_bounded

if typ.TYPE_CHECKING:
    import collections.abc as cabc

DEFAULT_TIMEOUT_SECONDS: typ.Final[float] = 900.0
SAFE_REPORT_LIMIT: typ.Final[int] = 600


class RunnerError(Exception):
    """One proof gate failed and its message attributes the owner."""


@dc.dataclass(frozen=True, slots=True)
class Evidence:
    """The files one runner invocation recorded.

    Attributes
    ----------
    directory : pathlib.Path
        Fresh evidence directory created for the invocation.
    files : tuple[pathlib.Path, ...]
        Evidence files written in deterministic order.
    """

    directory: Path
    files: tuple[Path, ...]


@dc.dataclass(frozen=True, slots=True)
class GateRequest:
    """The repository, pinned command, and options one gate shares.

    Attributes
    ----------
    root : pathlib.Path
        Repository root whose registry and files are read.
    prover_tools : tuple[str, ...]
        Structured prover-tools argv, including leading ``NAME=VALUE``
        environment assignments.
    verus_flags : tuple[str, ...]
        Extra arguments appended to each positive or negative ``verus run``.
    run_dir : pathlib.Path | None
        Parent directory for fresh evidence; defaults to
        ``root/target/verus-run``.
    timeout : float
        Timeout in seconds for each child process tree.
    """

    root: Path
    prover_tools: tuple[str, ...]
    verus_flags: tuple[str, ...] = ()
    run_dir: Path | None = None
    timeout: float = DEFAULT_TIMEOUT_SECONDS


@dc.dataclass(frozen=True, slots=True)
class GateContext:
    """The repository, pinned command, and evidence directory for one gate.

    Attributes
    ----------
    root : pathlib.Path
        Repository root used as the child working directory.
    prover_tools : tuple[str, ...]
        Structured prover-tools argv including environment assignments.
    verus_flags : tuple[str, ...]
        Extra arguments passed to each ``verus run``.
    evidence_dir : pathlib.Path
        Fresh directory receiving transcripts and reports.
    timeout : float
        Timeout in seconds for each child process tree.
    """

    root: Path
    prover_tools: tuple[str, ...]
    verus_flags: tuple[str, ...]
    evidence_dir: Path
    timeout: float


def _tool_environ(extra: cabc.Mapping[str, str] | None = None) -> dict[str, str]:
    """Return the child environment with verifier overrides removed."""
    environment = dict(os.environ)
    if extra:
        environment.update(extra)
    environment.pop("VERUS_BIN", None)
    environment.pop("INPUT_VERUS_BIN", None)
    return environment


def command_parts(values: cabc.Sequence[str]) -> tuple[dict[str, str], tuple[str, ...]]:
    """Split leading NAME=VALUE assignments from the pinned command argv.

    Parameters
    ----------
    values : collections.abc.Sequence[str]
        Structured command tokens supplied by the Make recipe.

    Returns
    -------
    tuple[dict[str, str], tuple[str, ...]]
        Leading environment assignments and the remaining command argv.

    Raises
    ------
    RunnerError
        Raised when no command token remains after the assignments.
    """
    env: dict[str, str] = {}
    index = 0
    while index < len(values):
        token = values[index]
        name, separator, value = token.partition("=")
        if not separator or re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name) is None:
            break
        env[name] = value
        index += 1
    argv = tuple(values[index:])
    if not argv:
        msg = "prover-tools command is empty"
        raise RunnerError(msg)
    return env, argv


def resolve_prover_tools(values: cabc.Sequence[str]) -> tuple[str, ...]:
    """Validate a structured prover-tools token list and return it.

    Parameters
    ----------
    values : collections.abc.Sequence[str]
        Structured command tokens supplied by the caller.

    Returns
    -------
    tuple[str, ...]
        The validated tokens unchanged.

    Notes
    -----
    An empty command after any environment assignments surfaces as
    ``RunnerError`` from ``command_parts``.
    """
    command_parts(values)
    return tuple(values)


def combined(completed: subprocess.CompletedProcess[str]) -> str:
    """Return both child streams as one transcript.

    Parameters
    ----------
    completed : subprocess.CompletedProcess[str]
        Finished child process whose stdout and stderr are recorded.

    Returns
    -------
    str
        Stdout followed by stderr when both are present.
    """
    if not completed.stderr:
        return completed.stdout
    if not completed.stdout:
        return completed.stderr
    separator = "" if completed.stdout.endswith("\n") else "\n"
    return f"{completed.stdout}{separator}{completed.stderr}"


def fresh_directory(parent: Path, gate: str) -> Path:
    """Create a fresh, uniquely named evidence directory under *parent*.

    Parameters
    ----------
    parent : pathlib.Path
        Directory beneath which the evidence directory is created.
    gate : str
        Gate name used as the unique directory prefix.

    Returns
    -------
    pathlib.Path
        The newly created evidence directory.

    Raises
    ------
    RunnerError
        Raised when *parent* or the new directory cannot be created.
    """
    resolved = parent.resolve()
    try:
        resolved.mkdir(parents=True, exist_ok=True)
        return Path(tempfile.mkdtemp(prefix=f"{gate}-", dir=resolved))
    except OSError as error:
        msg = f"could not create evidence directory under {resolved}: {error}"
        raise RunnerError(msg) from error


def write_evidence(path: Path, text: str) -> Path:
    """Write one evidence file and return it.

    Parameters
    ----------
    path : pathlib.Path
        Destination file path.
    text : str
        UTF-8 text to record.

    Returns
    -------
    pathlib.Path
        The written file path.

    Notes
    -----
    Missing parent directories or write failures surface as ``OSError``.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def parse_json_object(text: str, label: str) -> dict[str, object]:
    """Decode one JSON object or fail with an attributed message.

    Parameters
    ----------
    text : str
        JSON text expected to contain one object.
    label : str
        Attributed owner used in failure messages.

    Returns
    -------
    dict[str, object]
        The decoded JSON object.

    Raises
    ------
    RunnerError
        Raised when *text* is malformed JSON or is not a JSON object.
    """
    try:
        value = json.loads(text)
    except json.JSONDecodeError as error:
        msg = f"{label}: produced malformed JSON: {error}"
        raise RunnerError(msg) from error
    if not isinstance(value, dict):
        msg = f"{label}: expected a JSON object"
        raise RunnerError(msg)
    return value


def require_completed(completed: subprocess.CompletedProcess[str], label: str) -> None:
    """Fail when a child exited non-zero.

    Parameters
    ----------
    completed : subprocess.CompletedProcess[str]
        Finished child process to inspect.
    label : str
        Attributed owner used in the failure message.

    Raises
    ------
    RunnerError
        Raised when the child return code is non-zero.
    """
    if completed.returncode != 0:
        detail = combined(completed).strip()
        msg = f"{label}: exited {completed.returncode}: {detail}"
        raise RunnerError(msg)


def safe_report(text: str) -> str:
    """Return a bounded child message for an error line.

    Parameters
    ----------
    text : str
        Child output to trim.

    Returns
    -------
    str
        The trailing bounded portion of the stripped output.
    """
    stripped = text.strip()
    return (
        stripped[-SAFE_REPORT_LIMIT:] if len(stripped) > SAFE_REPORT_LIMIT else stripped
    )


def announce(message: str) -> None:
    """Print one attributed gate line for the run transcript.

    Parameters
    ----------
    message : str
        Line to write immediately to stdout.
    """
    print(message, flush=True)


def run_child(
    context: GateContext,
    arguments: list[str],
    label: str,
) -> subprocess.CompletedProcess[str]:
    """Run one prover-tools command and translate start/timeout failures.

    Parameters
    ----------
    context : GateContext
        Repository, command, timeout, and environment context.
    arguments : list[str]
        Prover-tools subcommand arguments appended to the pinned command.
    label : str
        Attributed owner used in failure messages.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The completed child process.

    Raises
    ------
    RunnerError
        Raised when the command cannot start, exceeds its timeout, or its
        process tree cleanup cannot be confirmed.
    """
    extra_env, command = command_parts(context.prover_tools)
    argv = [*command, *arguments]
    try:
        return run_bounded(
            argv,
            cwd=context.root,
            env=_tool_environ(extra_env),
            timeout=context.timeout,
        )
    except OSError as error:
        msg = f"{label}: could not start prover-tools: {error}"
        raise RunnerError(msg) from error
    except subprocess.TimeoutExpired as error:
        msg = f"{label}: timed out after {context.timeout:g}s"
        raise RunnerError(msg) from error
    except TreeSurvivedError as error:
        msg = f"{label}: process cleanup could not be confirmed: {error}"
        raise RunnerError(msg) from error
