"""Integration coverage for the pipe-capture Verus Makefile and workflow pins."""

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
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"
PIPE_CAPTURE_PROOF_ROOT = "verus/pipe_capture/main.rs"
PIPE_CAPTURE_NEGATIVE_DIR = REPO_ROOT / "verus/pipe_capture/negative"
PIPE_CAPTURE_BRIDGE_TESTS = (
    "scripts/tests/test_check_verus_kernel_bridge.py",
    "scripts/tests/test_check_verus_pipe_capture_bridge.py",
)

FAKE = """\
#!/usr/bin/env sh
if [ -n "${VERUS_BIN:-}" ] || [ -n "${INPUT_VERUS_BIN:-}" ]; then
    printf 'inherited verifier override: %s %s\\n' \\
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


def _shell_path(path: Path | str) -> str:
    """Return *path* as the recipe shell will resolve it."""
    reference = shell_safe_executable_reference(path, recipe_shell_environment())
    if os.name == "nt" and is_native_windows_path(reference):
        return msys_unix_path(reference)
    return reference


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


def make_variable_with_continuations(name: str) -> str:
    """Return a Makefile variable value, joining continuation lines."""
    text = MAKEFILE.read_text(encoding="utf-8")
    match = re.search(
        rf"^{re.escape(name)}\s*(?:\?=|:=|=)\s*(?P<value>(?:.*\\\n)*.*)$",
        text,
        flags=re.MULTILINE,
    )
    assert match is not None, f"{name} should be assigned in the Makefile"
    return " ".join(match.group("value").replace("\\\n", " ").split())


class MakeInvocation(typ.NamedTuple):
    """A make run and the argument vectors the fake recorded."""

    result: subprocess.CompletedProcess[str]
    records: tuple[tuple[str, ...], ...]

    @property
    def calls(self) -> list[tuple[str, ...]]:
        """The recorded argument vectors."""
        return list(self.records)


def run_make(
    target: str,
    tmp_path: Path,
    *,
    environment_extra: dict[str, str] | None = None,
    fake_content: str = FAKE,
) -> MakeInvocation:
    """Run one target with a recording prover-tools fake."""
    fake = write_executable(tmp_path / "prover-tools", fake_content)
    log = tmp_path / "prover-tools.log"
    environment = make_environment()
    environment["FAKE_PROVER_TOOLS_LOG"] = _shell_path(log)
    if environment_extra:
        environment.update(environment_extra)
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - trusted Makefile.
        [
            executable,
            "--no-print-directory",
            target,
            "PROVER_TOOLS_CONTRACT_TEST=1",
            f"PROVER_TOOLS={shlex.quote(_shell_path(fake))}",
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
