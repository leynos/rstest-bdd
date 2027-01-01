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
    """One proof gate failed and the message attributes the owner."""


@dc.dataclass(frozen=True, slots=True)
class Evidence:
    """The files one runner invocation recorded."""

    directory: Path
    files: tuple[Path, ...]


@dc.dataclass(frozen=True, slots=True)
class GateRequest:
    """The repository, pinned command, and options one gate shares."""

    root: Path
    prover_tools: tuple[str, ...]
    verus_flags: tuple[str, ...] = ()
    run_dir: Path | None = None
    timeout: float = DEFAULT_TIMEOUT_SECONDS


@dc.dataclass(frozen=True, slots=True)
class GateContext:
    """The repository, pinned command, and evidence directory for one gate."""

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
    """Split leading NAME=VALUE assignments from the pinned command argv."""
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
    """Validate a structured prover-tools token list and return it."""
    command_parts(values)
    return tuple(values)


def combined(completed: subprocess.CompletedProcess[str]) -> str:
    """Return both child streams as one transcript."""
    if not completed.stderr:
        return completed.stdout
    if not completed.stdout:
        return completed.stderr
    separator = "" if completed.stdout.endswith("\n") else "\n"
    return f"{completed.stdout}{separator}{completed.stderr}"


def fresh_directory(parent: Path, gate: str) -> Path:
    """Create a fresh, uniquely named evidence directory under *parent*."""
    resolved = parent.resolve()
    try:
        resolved.mkdir(parents=True, exist_ok=True)
        return Path(tempfile.mkdtemp(prefix=f"{gate}-", dir=resolved))
    except OSError as error:
        msg = f"could not create evidence directory under {resolved}: {error}"
        raise RunnerError(msg) from error


def write_evidence(path: Path, text: str) -> Path:
    """Write one evidence file and return it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def parse_json_object(text: str, label: str) -> dict[str, object]:
    """Decode one JSON object or fail with an attributed message."""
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
    """Fail when a child exited non-zero."""
    if completed.returncode != 0:
        detail = combined(completed).strip()
        msg = f"{label}: exited {completed.returncode}: {detail}"
        raise RunnerError(msg)


def safe_report(text: str) -> str:
    """Return a bounded child message for an error line."""
    stripped = text.strip()
    return (
        stripped[-SAFE_REPORT_LIMIT:] if len(stripped) > SAFE_REPORT_LIMIT else stripped
    )


def announce(message: str) -> None:
    """Print one attributed gate line for the run transcript."""
    print(message, flush=True)


def run_child(
    context: GateContext,
    arguments: list[str],
    label: str,
) -> subprocess.CompletedProcess[str]:
    """Run one prover-tools command and translate start/timeout failures."""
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
