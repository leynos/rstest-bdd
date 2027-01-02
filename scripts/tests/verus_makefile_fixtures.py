"""Recording prover-tools stand-in and Make invocation fixtures.

`make verus`, `make verus-negative`, and `make verus-trust-audit` are exercised
through a fake `prover-tools` executable that records every argument vector and
reports success or failure according to the target under test. Keeping the fake
and the invocation record here keeps the contract tests to their assertions.
"""

import dataclasses as dc
import os
import re
import shlex
import shutil
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - integration test invokes the trusted local Makefile.
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc

from makefile_contract_support import (
    is_native_windows_path,
    msys_unix_path,
    recipe_shell_environment,
    shell_safe_executable_reference,
)

REPO_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPO_ROOT / "Makefile"
#: Guard against a recursive Make variable reference such as `A ?= $(A)`.
MAX_EXPANSION_DEPTH = 8
PROOF_ROOT = "verus/harness_borrow/main.rs"
DOCSTRING_PROOF_ROOT = "verus/docstring_location/main.rs"
EXTRA_PROOF_ROOT = "verus/source_admission/main.rs"
OUTLINE_PROOF_ROOT = "verus/outline_substitution/main.rs"
PROOF_ROOT_FILES = [
    PROOF_ROOT,
    DOCSTRING_PROOF_ROOT,
    EXTRA_PROOF_ROOT,
    OUTLINE_PROOF_ROOT,
]

# The exact argument vector `make verus` must hand to the pinned tool.
EXPECTED_VERUS_ARGUMENTS: list[tuple[str, ...]] = [
    (
        "verus",
        "run",
        "--repo-root",
        ".",
        "--z3",
        "pinned",
        *[argument for root in PROOF_ROOT_FILES for argument in ("--proof-file", root)],
    )
]


# Make hands recipe words to its recipe shell, which on MinGW/MSYS is a POSIX
# shell that cannot read a drive-qualified Windows path. Convert every path
# this module passes to make so the fake executables resolve on both hosts.
# Probe lazily at call time and, on a Windows host, force the MSYS namespace
# for any drive-qualified path the probe left native: recipes there always run
# under a POSIX sh, and the probe can misread the shell during collection.
def shell_path(path: Path | str) -> str:
    """Return *path* as the recipe shell will resolve it."""
    reference = shell_safe_executable_reference(path, recipe_shell_environment())
    if os.name == "nt" and is_native_windows_path(reference):
        return msys_unix_path(reference)
    return reference


FAKE = """\
#!/usr/bin/env sh
if [ -n "${VERUS_BIN:-}" ] || [ -n "${INPUT_VERUS_BIN:-}" ]; then
    printf 'inherited verifier override: %s %s\\n' \
        "${VERUS_BIN:-}" "${INPUT_VERUS_BIN:-}" >&2
    exit 97
fi
printf '%s' "$0" >> "$FAKE_PROVER_TOOLS_LOG"
for argument in "$@"; do
    printf '\\0%s' "$argument" >> "$FAKE_PROVER_TOOLS_LOG"
done
printf '\\n' >> "$FAKE_PROVER_TOOLS_LOG"
previous=
run_mode=0
for argument in "$@"; do
    if [ "$previous" = "--proof-file" ]; then
        case "$argument" in
            *main.rs) run_mode=0 ;;
            *) run_mode=1 ;;
        esac
    fi
    previous=$argument
done
if [ "$1" = "verus" ] && [ "$2" = "run" ]; then
    exit "$run_mode"
fi
if [ "$1" = "verus" ] && [ "$2" = "analyse-log" ]; then
    exit 0
fi
if [ "$1" = "audit" ]; then
    printf '%s\\n' "audited 1 file, ${TRUSTED_ITEMS:-0} trusted items"
    exit 0
fi
exit 0
"""


def _raw_variable(name: str) -> str:
    """Return the unexpanded value of one Makefile variable."""
    text = MAKEFILE.read_text(encoding="utf-8")
    match = re.search(
        rf"^{re.escape(name)}\s*(?:\?=|:=|=)\s*(?P<value>(?:.*\\\n)*.*)$",
        text,
        flags=re.MULTILINE,
    )
    if match is None:
        msg = f"{name} should be assigned in the Makefile"
        raise ValueError(msg)
    return " ".join(match.group("value").replace("\\\n", " ").split())


def _expand_reference(match: re.Match[str], depth: int) -> str:
    """Expand one `$(NAME)` reference found in a Makefile variable value."""
    return make_variable_with_continuations(match.group(1), depth=depth + 1)


def make_variable_with_continuations(name: str, *, depth: int = 0) -> str:
    """Return a Makefile variable value, joining lines and expanding references."""
    value = _raw_variable(name)
    if depth > MAX_EXPANSION_DEPTH:
        msg = f"recursive expansion of {name} did not terminate"
        raise ValueError(msg)
    return re.sub(
        r"\$\(([A-Za-z0-9_]+)\)",
        lambda match: _expand_reference(match, depth),
        value,
    )


@dc.dataclass(frozen=True, slots=True)
class MakeInvocation:
    """A make run with the recording prover-tools fake."""

    result: subprocess.CompletedProcess[str]
    records: tuple[tuple[str, ...], ...]

    @property
    def calls(self) -> list[tuple[str, ...]]:
        """The recorded argument vectors."""
        return list(self.records)


def write_executable(path: Path, content: str) -> Path:
    """Write an executable script and return its path."""
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def make_environment() -> dict[str, str]:
    """Return the ambient environment without the contract-test seam."""
    environment = os.environ.copy()
    for key in ("PROVER_TOOLS", "PROVER_TOOLS_CONTRACT_TEST"):
        environment.pop(key, None)
    return environment


def run_make(
    target: str,
    tmp_path: Path,
    *,
    environment_extra: dict[str, str] | None = None,
    fake_extra: str = "",
) -> MakeInvocation:
    """Run one target with a recording prover-tools fake."""
    fake = write_executable(tmp_path / "prover-tools", FAKE + fake_extra)
    log = tmp_path / "prover-tools.log"
    environment = make_environment()
    environment["FAKE_PROVER_TOOLS_LOG"] = shell_path(log)
    if environment_extra:
        environment.update(environment_extra)
    executable = shutil.which("make")
    if executable is None:
        msg = "make executable should be available"
        raise RuntimeError(msg)
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Makefile is trusted.
        [
            executable,
            "--no-print-directory",
            target,
            "PROVER_TOOLS_CONTRACT_TEST=1",
            f"PROVER_TOOLS={shlex.quote(shell_path(fake))}",
        ],
        cwd=REPO_ROOT,
        env=environment,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
        timeout=60,
    )
    records: tuple[tuple[str, ...], ...] = ()
    if log.exists():
        records = tuple(
            tuple(line.split("\0"))
            for line in log.read_text(encoding="utf-8").splitlines()
            if line
        )
    return MakeInvocation(result, records)


def recorded_arguments(
    invocation: MakeInvocation,
) -> cabc.Iterator[tuple[str, ...]]:
    """Yield each recorded argument vector without the executable field."""
    for record in invocation.calls:
        yield record[1:]


__all__ = [
    "EXPECTED_VERUS_ARGUMENTS",
    "FAKE",
    "MAKEFILE",
    "PROOF_ROOT",
    "PROOF_ROOT_FILES",
    "REPO_ROOT",
    "MakeInvocation",
    "make_environment",
    "make_variable_with_continuations",
    "run_make",
    "shell_path",
    "write_executable",
]
