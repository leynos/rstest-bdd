"""Integration coverage for the Verus Makefile and workflow pins."""

import dataclasses as dc
import os
import re
import shlex
import shutil
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - integration test invokes the trusted local Makefile.
import typing as typ
from pathlib import Path

import yaml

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
REF_FILE = REPO_ROOT / "tools/rust-prover-tools/REF"
VERSION_FILE = REPO_ROOT / "tools/verus/VERSION"
SUMS_FILE = REPO_ROOT / "tools/verus/SHA256SUMS"
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"
PROOF_ROOTS = (
    "verus/harness_borrow/main.rs",
    "verus/docstring_location/main.rs",
    "verus/source_admission/main.rs",
    "verus/step_resolution/main.rs",
)


# Make hands recipe words to its recipe shell, which on MinGW/MSYS is a POSIX
# shell that cannot read a drive-qualified Windows path. Convert every path
# this module passes to make so the fake executables resolve on both hosts.
# Probe lazily at call time and, on a Windows host, force the MSYS namespace
# for any drive-qualified path the probe left native: recipes there always run
# under a POSIX sh, and the probe can misread the shell during collection.
def _shell_path(path: Path | str) -> str:
    """Return *path* as the recipe shell will resolve it."""
    reference = shell_safe_executable_reference(path, recipe_shell_environment())
    if os.name == "nt" and is_native_windows_path(reference):
        return msys_unix_path(reference)
    return reference


# The exact argument vector `make verus` must hand to the pinned tool, naming
# every registered proof root in Makefile order.
EXPECTED_VERUS_ARGUMENTS: list[tuple[str, ...]] = [
    (
        "verus",
        "run",
        "--repo-root",
        ".",
        "--z3",
        "pinned",
        *(
            argument
            for proof_root in PROOF_ROOTS
            for argument in ("--proof-file", proof_root)
        ),
    )
]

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
            *main.rs) ;;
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


def expanded_make_variable(name: str) -> str:
    """Return a Makefile variable with `$(NAME)` references expanded."""
    pattern = re.compile(r"\$\(([A-Za-z_][A-Za-z0-9_]*)\)")
    cache: dict[str, str] = {}

    def lookup(variable: str) -> str:
        if variable not in cache:
            cache[variable] = make_variable_with_continuations(variable)
        return cache[variable]

    value = lookup(name)
    for _ in range(10):
        expanded = pattern.sub(lambda match: lookup(match.group(1)), value)
        if expanded == value:
            return value
        value = expanded
    return value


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
    environment["FAKE_PROVER_TOOLS_LOG"] = _shell_path(log)
    if environment_extra:
        environment.update(environment_extra)
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Makefile is trusted.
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


def test_pin_files_are_well_formed() -> None:
    """The three pins are present, pinned, and name the same archive."""
    ref_text = REF_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"ref: [0-9a-f]{40}", ref_text), ref_text
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+\.[0-9a-f]+", version), version
    sums = SUMS_FILE.read_text(encoding="utf-8")
    assert f"verus-{version}-x86-linux.zip" in sums, sums
    assert re.search(r"^[0-9a-f]{64}\s", sums, flags=re.MULTILINE), sums


def test_verus_runs_the_registered_proof(tmp_path: Path) -> None:
    """The proof target runs every registered root with the pinned solver."""
    invocation = run_make("verus", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert list(recorded_arguments(invocation)) == EXPECTED_VERUS_ARGUMENTS, (
        invocation.records
    )


def test_proof_targets_clear_verus_binary_overrides(tmp_path: Path) -> None:
    """An ambient verifier override never reaches the prover-tools runner."""
    overrides = {
        "VERUS_BIN": "/nonexistent/verus",
        "INPUT_VERUS_BIN": "/nonexistent/verus",
    }
    invocation = run_make("verus", tmp_path, environment_extra=overrides)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert list(recorded_arguments(invocation)) == EXPECTED_VERUS_ARGUMENTS, (
        invocation.records
    )


def test_verus_negative_runs_and_locates_every_control(tmp_path: Path) -> None:
    """Every control is rejected and then located by the analyser."""
    invocation = run_make("verus-negative", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    calls = list(recorded_arguments(invocation))
    runs = [call for call in calls if call[:2] == ("verus", "run")]
    analyses = [call for call in calls if call[:2] == ("verus", "analyse-log")]
    controls = make_variable_with_continuations("VERUS_NEGATIVE_CONTROLS").split()
    assert len(runs) == len(controls), calls
    assert len(analyses) == len(controls), calls
    for control, run, analysis in zip(controls, runs, analyses, strict=True):
        root, region = control.split(":", 1)
        assert run[-1] == root, run
        assert "--expect-failure" in analysis, analysis
        assert analysis[analysis.index("--expect-failure") + 1] == region, analysis


def test_every_registered_proof_root_has_negative_controls() -> None:
    """Each proof root named by `make verus` is exercised by a control."""
    roots = expanded_make_variable("VERUS_PROOF_FILES").split()
    controls = make_variable_with_continuations("VERUS_NEGATIVE_CONTROLS").split()
    control_roots = {control.split(":", 1)[0] for control in controls}
    for root in roots:
        prefix = root.removesuffix("/main.rs") + "/negative/"
        assert any(control_root.startswith(prefix) for control_root in control_roots), (
            f"{root} has no negative control under {prefix}"
        )


def test_verus_negative_fails_when_a_control_verifies(tmp_path: Path) -> None:
    """A control that passes verification fails the target."""
    fake = write_executable(tmp_path / "prover-tools-ok", FAKE)
    # Rewrite every proof-file branch to succeed, simulating a missed fault.
    fake.write_text(
        FAKE.replace(
            "            *main.rs) ;;\n            *) run_mode=1 ;;",
            "            *) ;;",
        ),
        encoding="utf-8",
    )
    log = tmp_path / "ok.log"
    environment = make_environment()
    environment["FAKE_PROVER_TOOLS_LOG"] = _shell_path(log)
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - trusted local Makefile.
        [
            executable,
            "--no-print-directory",
            "verus-negative",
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
    assert result.returncode != 0, result.stdout
    assert "unexpectedly verified" in result.stdout, result.stdout


def test_verus_trust_audit_fails_on_a_trusted_item(tmp_path: Path) -> None:
    """The audit target turns a non-zero count into a failure."""
    invocation = run_make(
        "verus-trust-audit", tmp_path, environment_extra={"TRUSTED_ITEMS": "2"}
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "2 trusted items" in invocation.result.stdout, invocation.result.stdout


def test_environment_cannot_unlock_the_contract_seam(tmp_path: Path) -> None:
    """Environment values never substitute the pinned prover-tools command."""
    fake = write_executable(tmp_path / "prover-tools-env", FAKE)
    log = tmp_path / "env.log"
    recorder = write_executable(
        tmp_path / "uv",
        """\
#!/usr/bin/env sh
printf '%s' "$0" >> "$FAKE_UV_LOG"
for argument in "$@"; do
    printf '\\0%s' "$argument" >> "$FAKE_UV_LOG"
done
printf '\\n' >> "$FAKE_UV_LOG"
exit 0
""",
    )
    environment = make_environment()
    environment.update({
        "PROVER_TOOLS": _shell_path(fake),
        "PROVER_TOOLS_CONTRACT_TEST": "1",
        "FAKE_PROVER_TOOLS_LOG": _shell_path(log),
        "FAKE_UV_LOG": _shell_path(tmp_path / "uv.log"),
        "UV": shlex.quote(_shell_path(recorder)),
    })
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - trusted local Makefile.
        [executable, "--no-print-directory", "verus"],
        cwd=REPO_ROOT,
        env=environment,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
        timeout=60,
    )
    assert result.returncode == 0, result.stdout
    assert not log.exists(), "the environment fake must not be invoked"
    recorded = (tmp_path / "uv.log").read_text(encoding="utf-8")
    ref = re.search(r"ref: ([0-9a-f]{40})", REF_FILE.read_text(encoding="utf-8"))
    assert ref is not None, "tools/rust-prover-tools/REF should name a revision"
    assert f"git+https://github.com/leynos/rust-prover-tools.git@{ref.group(1)}" in (
        recorded
    ), recorded
    assert "prover-tools" in recorded, recorded


def test_recipes_delegate_and_never_install_inline() -> None:
    """Verus recipes delegate through the pin and run no installer command."""
    text = MAKEFILE.read_text(encoding="utf-8")
    for target in ("verus:", "verus-negative:", "verus-trust-audit:"):
        start = text.index(f"\n{target}")
        end = text.find("\n\n", start)
        if end < 0:
            end = len(text)
        recipe = text[start:end]
        assert "$(PROVER_TOOLS)" in recipe, recipe
        for forbidden in ("curl", "unzip", "sha256sum", "rustup"):
            assert forbidden not in recipe, f"{target} runs {forbidden}"
    install_start = text.index("\ninstall-verus:")
    install_end = text.index("\n\n", install_start)
    install_recipe = text[install_start:install_end]
    assert "$(PROVER_TOOLS) verus install" in install_recipe, install_recipe
    assert "$(PROVER_TOOLS) z3 install" in install_recipe, install_recipe


def test_workflow_pin_matches_the_prover_tools_ref() -> None:
    """CI installs the same rust-prover-tools revision the Makefile runs."""
    ref = re.search(r"ref: ([0-9a-f]{40})", REF_FILE.read_text(encoding="utf-8"))
    assert ref is not None, "tools/rust-prover-tools/REF should name a revision"
    workflow = WORKFLOW.read_text(encoding="utf-8")
    expected = (
        f"prover-tools-sha: {ref.group(1)}",
        "tools: verus",
        "make verus",
        "make verus-negative",
        "make verus-trust-audit",
    )
    missing = [needle for needle in expected if needle not in workflow]
    assert not missing, f"proofs.yml is missing {missing}"


def test_workflow_installs_z3_at_the_pinned_solver_path() -> None:
    """The action's solver must land where `--z3 pinned` looks for it."""
    readme = (REPO_ROOT / "tools/verus/README.md").read_text(encoding="utf-8")
    version = re.search(r"Z3 ([0-9]+\.[0-9]+\.[0-9]+)", readme)
    assert version is not None, readme
    workflow = WORKFLOW.read_text(encoding="utf-8")

    assert f"z3-install-dir: .cache/z3/{version.group(1)}" in workflow, workflow


def test_workflow_runs_on_push_and_uploads_transcripts() -> None:
    """D23 requires a push trigger and uploaded proof transcripts."""
    workflow = WORKFLOW.read_text(encoding="utf-8")
    triggers = yaml.safe_load(workflow)[True]
    assert "push" in triggers, "proofs.yml must also run on push (D23)"
    assert "actions/upload-artifact@" in workflow, (
        "proofs.yml must upload the proof transcripts (D23)"
    )
    for transcript in (
        "verus-transcript.log",
        "verus-negative-transcript.log",
        "verus-trust-audit-transcript.log",
    ):
        assert transcript in workflow, f"proofs.yml must capture {transcript}"
