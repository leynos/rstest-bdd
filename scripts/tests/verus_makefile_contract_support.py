"""Shared Make invocation and recording stand-in support for proof tests."""

import dataclasses as dc
import os
import shlex
import shutil
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - integration test invokes the trusted local Makefile.
import sys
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
from verus_proof_registry import load_registry

REPO_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPO_ROOT / "Makefile"
REF_FILE = REPO_ROOT / "tools/rust-prover-tools/REF"
VERSION_FILE = REPO_ROOT / "tools/verus/VERSION"
SUMS_FILE = REPO_ROOT / "tools/verus/SHA256SUMS"
REGISTRY = load_registry(REPO_ROOT)
PROOF_ROOTS = REGISTRY.proof_roots


def _shell_path(path: Path | str) -> str:
    """Return *path* as the recipe shell will resolve it."""
    reference = shell_safe_executable_reference(path, recipe_shell_environment())
    if os.name == "nt" and is_native_windows_path(reference):
        return msys_unix_path(reference)
    return reference


EXPECTED_VERUS_ARGUMENTS: list[tuple[str, ...]] = [
    (
        "verus",
        "run",
        "--repo-root",
        ".",
        "--z3",
        "pinned",
        "--no-install-missing",
        "--proof-file",
        proof_root,
    )
    for proof_root in PROOF_ROOTS
]

_WRONG_REGION_JSON = (
    '{"schema_version":1,"outcome":"errors","run_mode":"full",'
    '"passed":false,"reason":"failure outside expectation","failures":[],'
    '"expectation":{"matched":false}}'
)
_MATCHED_CONTROL_JSON = (
    '{"schema_version":1,"outcome":"errors","run_mode":"full",'
    '"passed":true,"reason":"the log reports 1 failing function","failures":[],'
    '"expectation":{"matched":true}}'
)
_VERIFIED_JSON = (
    '{"schema_version":1,"outcome":"verified","run_mode":"full",'
    '"passed":true,"reason":"the log reports 1 verified and no errors",'
    '"failures":[],"expectation":null}'
)
_AUDIT_EMPTY_JSON = (
    '{"schema_version":1,"provers":["verus"],"files_audited":1,"items":[]}'
)
_AUDIT_PREFIX_JSON = (
    '{"schema_version":1,"provers":["verus"],"files_audited":1,"items":['
)

_FAKE_TEMPLATE = """\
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
if [ -n "${FAKE_SLEEP:-}" ]; then
    sleep "$FAKE_SLEEP"
fi
proof_file=
expect_failure=
previous=
for argument in "$@"; do
    if [ "$previous" = "--proof-file" ]; then
        proof_file=$argument
    fi
    if [ "$previous" = "--expect-failure" ]; then
        expect_failure=$argument
    fi
    previous=$argument
done
if [ "$1" = "verus" ] && [ "$2" = "run" ]; then
    printf '%s\\n' "verification results:: 1 verified, 0 errors"
    case "$proof_file" in
        *main.rs) exit 0 ;;
        *)
            if [ "${FAKE_VERIFY_NEGATIVE:-0}" = "1" ]; then
                exit 0
            fi
            exit 1
            ;;
    esac
fi
if [ "$1" = "verus" ] && [ "$2" = "analyse-log" ]; then
    if [ -n "$expect_failure" ]; then
        if [ "${FAKE_WRONG_REGION:-0}" = "1" ]; then
            printf '%s\\n' '@WRONG_REGION@'
            exit 2
        fi
        printf '%s\\n' '@MATCHED_CONTROL@'
        exit 0
    fi
    printf '%s\\n' '@VERIFIED@'
    exit 0
fi
if [ "$1" = "audit" ]; then
    trusted=${TRUSTED_ITEMS:-0}
    if [ "$trusted" = "0" ]; then
        printf '%s\\n' '@AUDIT_EMPTY@'
    else
        printf '@AUDIT_PREFIX@'
        i=0
        while [ "$i" -lt "$trusted" ]; do
            if [ "$i" -gt 0 ]; then printf ','; fi
            printf '{"item":"assume","path":"x","line":1,"column":1}'
            i=$((i + 1))
        done
        printf ']}\\n'
    fi
    exit 0
fi
exit 0
"""

FAKE = (
    _FAKE_TEMPLATE
    .replace("@WRONG_REGION@", _WRONG_REGION_JSON)
    .replace("@MATCHED_CONTROL@", _MATCHED_CONTROL_JSON)
    .replace("@VERIFIED@", _VERIFIED_JSON)
    .replace("@AUDIT_EMPTY@", _AUDIT_EMPTY_JSON)
    .replace("@AUDIT_PREFIX@", _AUDIT_PREFIX_JSON)
)

# The Make recipes run the proof runner as a native child process, which on
# Windows cannot execute a POSIX shell script by path. Running the fake through
# the test interpreter as a Python script keeps one cross-platform stand-in
# while recording the same NUL-separated argument log.
_PYTHON_FAKE_TEMPLATE = """\
import os
import sys
import time

if os.environ.get("VERUS_BIN") or os.environ.get("INPUT_VERUS_BIN"):
    print(
        "inherited verifier override: "
        f"{os.environ.get('VERUS_BIN', '')} "
        f"{os.environ.get('INPUT_VERUS_BIN', '')}",
        file=sys.stderr,
    )
    raise SystemExit(97)

log = os.environ["FAKE_PROVER_TOOLS_LOG"]
with open(log, "ab") as handle:
    handle.write("\\0".join([sys.argv[0], *sys.argv[1:]]).encode("utf-8"))
    handle.write(b"\\n")

sleep = os.environ.get("FAKE_SLEEP")
if sleep:
    time.sleep(float(sleep))

arguments = sys.argv[1:]
proof_file = None
expect_failure = None
for index, argument in enumerate(arguments[:-1]):
    if argument == "--proof-file":
        proof_file = arguments[index + 1]
    elif argument == "--expect-failure":
        expect_failure = arguments[index + 1]
if arguments[:2] == ["verus", "run"]:
    print("verification results:: 1 verified, 0 errors")
    if proof_file is not None and proof_file.endswith("main.rs"):
        raise SystemExit(0)
    if os.environ.get("FAKE_VERIFY_NEGATIVE") == "1":
        raise SystemExit(0)
    raise SystemExit(1)
if arguments[:2] == ["verus", "analyse-log"]:
    if expect_failure is not None:
        if os.environ.get("FAKE_WRONG_REGION") == "1":
            print('@WRONG_REGION@')
            raise SystemExit(2)
        print('@MATCHED_CONTROL@')
        raise SystemExit(0)
    print('@VERIFIED@')
    raise SystemExit(0)
if arguments[:1] == ["audit"]:
    trusted = int(os.environ.get("TRUSTED_ITEMS", "0"))
    if trusted == 0:
        print('@AUDIT_EMPTY@')
    else:
        items = ",".join(
            '{"item":"assume","path":"x","line":1,"column":1}'
            for _ in range(trusted)
        )
        print('@AUDIT_PREFIX@' + items + "]}")
    raise SystemExit(0)
raise SystemExit(0)
"""

FAKE_PYTHON = (
    _PYTHON_FAKE_TEMPLATE
    .replace("@WRONG_REGION@", _WRONG_REGION_JSON)
    .replace("@MATCHED_CONTROL@", _MATCHED_CONTROL_JSON)
    .replace("@VERIFIED@", _VERIFIED_JSON)
    .replace("@AUDIT_EMPTY@", _AUDIT_EMPTY_JSON)
    .replace("@AUDIT_PREFIX@", _AUDIT_PREFIX_JSON)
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


@dc.dataclass(frozen=True, slots=True)
class MakeOptions:
    """Optional overrides for one Make invocation."""

    environment_extra: cabc.Mapping[str, str] | None = None
    prover_tools: Path | None = None
    make_args: tuple[str, ...] = ()


def _make_executable() -> str:
    """Return the local Make executable or fail with a clear message."""
    executable = shutil.which("make")
    if executable is None:
        msg = "make executable should be available"
        raise RuntimeError(msg)
    return executable


def _prover_tools_argument(selected: Path, *, is_default_fake: bool) -> str:
    """Return the quoted Make value for ``PROVER_TOOLS``.

    Parameters
    ----------
    selected : pathlib.Path
        The stand-in or caller-supplied prover-tools path.
    is_default_fake : bool
        Whether *selected* is the generated Python stand-in that needs this
        interpreter before its script path.

    Returns
    -------
    str
        The shell-quoted command value. An explicit override (such as a
        missing path) is quoted as given so the runner reports its own start
        failure.
    """
    if not is_default_fake:
        return shlex.quote(_shell_path(selected))
    interpreter = shlex.quote(_shell_path(sys.executable))
    return f"{interpreter} {shlex.quote(_shell_path(selected))}"


def _recorded_calls(log: Path) -> tuple[tuple[str, ...], ...]:
    """Return the recorded argument vectors in a stand-in log, if any."""
    if not log.exists():
        return ()
    return tuple(
        tuple(line.split("\0"))
        for line in log.read_text(encoding="utf-8").splitlines()
        if line
    )


def run_make(
    target: str,
    tmp_path: Path,
    options: MakeOptions | None = None,
) -> MakeInvocation:
    """Run one target with a recording prover-tools fake."""
    selected_options = options or MakeOptions()
    fake = tmp_path / "prover-tools.py"
    fake.write_text(FAKE_PYTHON, encoding="utf-8")
    log = tmp_path / "prover-tools.log"
    environment = make_environment()
    # The stand-in is a native Python child, so it opens the log by the
    # platform path rather than the recipe shell's POSIX spelling.
    environment["FAKE_PROVER_TOOLS_LOG"] = str(log)
    if selected_options.environment_extra:
        environment.update(selected_options.environment_extra)
    is_default_fake = selected_options.prover_tools is None
    selected = fake if is_default_fake else selected_options.prover_tools
    if selected is None:
        msg = "selected stand-in path must be defined"
        raise RuntimeError(msg)
    prover_tools = _prover_tools_argument(selected, is_default_fake=is_default_fake)
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Makefile is trusted.
        [
            _make_executable(),
            "--no-print-directory",
            target,
            "PROVER_TOOLS_CONTRACT_TEST=1",
            f"PROVER_TOOLS={prover_tools}",
            f"VERUS_RUN_DIR={shlex.quote(_shell_path(tmp_path / 'verus-run'))}",
            # Override the uv launcher with this test interpreter. On Windows
            # `command -v uv` expands to a native drive path whose backslashes
            # the POSIX recipe shell strips, so the target cannot launch uv.
            f"PROJECT_PYTHON={shlex.quote(_shell_path(sys.executable))}",
            *selected_options.make_args,
        ],
        cwd=REPO_ROOT,
        env=environment,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
        timeout=60,
    )
    return MakeInvocation(result, _recorded_calls(log))


def recorded_arguments(
    invocation: MakeInvocation,
) -> cabc.Iterator[tuple[str, ...]]:
    """Yield each recorded argument vector without the executable field."""
    for record in invocation.calls:
        yield record[1:]


def recorded_runs(invocation: MakeInvocation) -> list[tuple[str, ...]]:
    """Return recorded ``verus run`` argument vectors."""
    return [
        call for call in recorded_arguments(invocation) if call[:2] == ("verus", "run")
    ]


def recorded_analyses(invocation: MakeInvocation) -> list[tuple[str, ...]]:
    """Return recorded ``verus analyse-log`` argument vectors."""
    return [
        call
        for call in recorded_arguments(invocation)
        if call[:2] == ("verus", "analyse-log")
    ]
