"""Integration coverage for the Kani Makefile and workflow pins."""

import dataclasses as dc
import fnmatch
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
VERSION_FILE = REPO_ROOT / "tools/kani/VERSION"
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"
MUTATION_WORKFLOW = REPO_ROOT / ".github/workflows/mutation-testing.yml"
KANI_MODULE = "crates/rstest-bdd/src/reporting/conversion/kani.rs"
CONVERSION_MODULE = "crates/rstest-bdd/src/reporting/conversion.rs"

SMOKE_HARNESSES = (
    "junit_counts_are_total",
    "an_empty_pass_is_not_converted",
    "conversion_decision_is_total",
)

EXPECTED_KANI_SMOKE_ARGUMENTS: tuple[str, ...] = (
    "-p",
    "rstest-bdd",
    *(argument for harness in SMOKE_HARNESSES for argument in ("--harness", harness)),
)
EXPECTED_KANI_FULL_ARGUMENTS: tuple[str, ...] = ("-p", "rstest-bdd")

FAKE_PROVER_TOOLS = """\
#!/usr/bin/env sh
printf '%s' "$0" >> "$FAKE_PROVER_TOOLS_LOG"
for argument in "$@"; do
    printf '\\0%s' "$argument" >> "$FAKE_PROVER_TOOLS_LOG"
done
printf '\\n' >> "$FAKE_PROVER_TOOLS_LOG"
exit 0
"""

FAKE_KANI = """\
#!/usr/bin/env sh
printf '%s' "$0" >> "$FAKE_KANI_LOG"
for argument in "$@"; do
    printf '\\0%s' "$argument" >> "$FAKE_KANI_LOG"
done
printf '\\n' >> "$FAKE_KANI_LOG"
exit "${FAKE_KANI_EXIT:-0}"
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


@dc.dataclass(frozen=True, slots=True)
class MakeInvocation:
    """A make run with the recording prover-tools and Kani fakes."""

    result: subprocess.CompletedProcess[str]
    prover_tools_records: tuple[tuple[str, ...], ...]
    kani_records: tuple[tuple[str, ...], ...]

    @property
    def prover_tools_calls(self) -> list[tuple[str, ...]]:
        """The recorded prover-tools argument vectors."""
        return list(self.prover_tools_records)

    @property
    def kani_calls(self) -> list[tuple[str, ...]]:
        """The recorded Kani argument vectors."""
        return list(self.kani_records)


def _records(log: Path) -> tuple[tuple[str, ...], ...]:
    """Read a recording log into argument vectors."""
    if not log.exists():
        return ()
    return tuple(
        tuple(line.split("\0"))
        for line in log.read_text(encoding="utf-8").splitlines()
        if line
    )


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
    fake_kani_extra: str = "",
) -> MakeInvocation:
    """Run one target with recording prover-tools and Kani fakes."""
    fake_tools = write_executable(tmp_path / "prover-tools", FAKE_PROVER_TOOLS)
    fake_kani = write_executable(tmp_path / "fake-kani", FAKE_KANI + fake_kani_extra)
    tools_log = tmp_path / "prover-tools.log"
    kani_log = tmp_path / "kani.log"
    environment = make_environment()
    environment["FAKE_PROVER_TOOLS_LOG"] = _shell_path(tools_log)
    environment["FAKE_KANI_LOG"] = _shell_path(kani_log)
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
            f"PROVER_TOOLS={shlex.quote(_shell_path(fake_tools))}",
            f"KANI={shlex.quote(_shell_path(fake_kani))}",
        ],
        cwd=REPO_ROOT,
        env=environment,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
        timeout=60,
    )
    return MakeInvocation(result, _records(tools_log), _records(kani_log))


def recorded_arguments(
    invocation: MakeInvocation,
) -> cabc.Iterator[tuple[str, ...]]:
    """Yield each recorded prover-tools argument vector without the binary."""
    for record in invocation.prover_tools_calls:
        yield record[1:]


def _kani_arguments(invocation: MakeInvocation) -> list[tuple[str, ...]]:
    """Return each recorded Kani argument vector without the binary."""
    return [record[1:] for record in invocation.kani_calls]


def _proofs_workflow() -> dict[str, typ.Any]:
    """Parse the proofs workflow."""
    return yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))


def _triggers(workflow: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return the ``on:`` mapping (PyYAML parses the bare key as True)."""
    triggers = workflow.get("on", workflow.get(True))
    assert isinstance(triggers, dict), "the workflow must declare an on: mapping"
    return triggers


def test_pin_file_is_well_formed() -> None:
    """The Kani pin names a release version."""
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version), version


def test_install_kani_delegates_to_prover_tools(tmp_path: Path) -> None:
    """The install target delegates through the pinned prover-tools."""
    invocation = run_make("install-kani", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert list(recorded_arguments(invocation)) == [
        ("kani", "install", "--repo-root", ".")
    ], invocation.prover_tools_records


def test_kani_check_compares_the_installed_verifier(tmp_path: Path) -> None:
    """The version check runs before any proof and names the Kani command."""
    invocation = run_make("kani-check", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    calls = list(recorded_arguments(invocation))
    assert len(calls) == 1, invocation.prover_tools_records
    call = calls[0]
    assert call[:4] == ("kani", "check-version", "--repo-root", "."), call
    assert call[4] == "--kani-command", call
    assert call[5].endswith("fake-kani"), call


def test_kani_runs_the_smoke_harnesses_after_the_pin_check(
    tmp_path: Path,
) -> None:
    """The smoke tier checks the pin, then runs the named harnesses."""
    invocation = run_make("kani", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert _kani_arguments(invocation) == [EXPECTED_KANI_SMOKE_ARGUMENTS], (
        invocation.kani_records
    )
    tools_calls = list(recorded_arguments(invocation))
    assert tools_calls[0][:2] == ("kani", "check-version"), tools_calls


def test_kani_full_runs_every_harness_in_the_package(tmp_path: Path) -> None:
    """The nightly tier runs the package without a harness filter."""
    invocation = run_make("kani-full", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert _kani_arguments(invocation) == [EXPECTED_KANI_FULL_ARGUMENTS], (
        invocation.kani_records
    )


def test_kani_failure_propagates(tmp_path: Path) -> None:
    """A failing harness fails the target."""
    invocation = run_make("kani", tmp_path, environment_extra={"FAKE_KANI_EXIT": "3"})

    assert invocation.result.returncode != 0, invocation.result.stdout


def test_kani_check_failure_stops_the_proof(tmp_path: Path) -> None:
    """A version mismatch prevents the proof from starting."""
    fake_tools = write_executable(
        tmp_path / "prover-tools-failing",
        FAKE_PROVER_TOOLS.replace("exit 0", "exit 1"),
    )
    fake_kani = write_executable(tmp_path / "fake-kani", FAKE_KANI)
    kani_log = tmp_path / "kani.log"
    environment = make_environment()
    environment["FAKE_KANI_LOG"] = _shell_path(kani_log)
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - trusted local Makefile.
        [
            executable,
            "--no-print-directory",
            "kani",
            "PROVER_TOOLS_CONTRACT_TEST=1",
            f"PROVER_TOOLS={shlex.quote(_shell_path(fake_tools))}",
            f"KANI={shlex.quote(_shell_path(fake_kani))}",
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
    assert not kani_log.exists(), "the harness must not run after a failed pin check"


def test_recipes_delegate_and_never_install_inline() -> None:
    """Kani recipes delegate and run no installer command."""
    text = MAKEFILE.read_text(encoding="utf-8")
    for target in ("kani-check:", "kani:", "kani-full:", "install-kani:"):
        start = text.index(f"\n{target}")
        end = text.find("\n\n", start)
        if end < 0:
            end = len(text)
        recipe = text[start:end]
        for forbidden in (
            "curl",
            "unzip",
            "sha256sum",
            "rustup",
            "cargo install",
            "cargo kani setup",
        ):
            assert forbidden not in recipe, f"{target} runs {forbidden}"
    for target in ("kani:", "kani-full:"):
        start = text.index(f"\n{target}")
        end = text.find("\n\n", start)
        recipe = text[start:end]
        assert "$(KANI)" in recipe, recipe
    for target in ("kani-check:", "install-kani:"):
        start = text.index(f"\n{target}")
        end = text.find("\n\n", start)
        recipe = text[start:end]
        assert "$(PROVER_TOOLS)" in recipe, recipe


def test_smoke_job_order_and_bounds() -> None:
    """The smoke job restores the tool, checks the pin, then proves."""
    workflow = _proofs_workflow()
    jobs = workflow["jobs"]
    assert "kani-smoke" in jobs, sorted(jobs)
    job = jobs["kani-smoke"]
    assert isinstance(job.get("timeout-minutes"), int), job.get("timeout-minutes")
    assert 20 <= job["timeout-minutes"] <= 30, job["timeout-minutes"]
    assert job["concurrency"]["cancel-in-progress"] is True, job["concurrency"]
    steps = job["steps"]
    names = [step.get("name", "") for step in steps]
    install = next(
        index
        for index, step in enumerate(steps)
        if "install-prover-tools" in str(step.get("uses", ""))
    )
    assert steps[install]["with"]["tools"] == "kani", steps[install]["with"]
    check = next(
        index
        for index, step in enumerate(steps)
        if "make kani-check" in str(step.get("run", ""))
    )
    proof = next(
        index
        for index, step in enumerate(steps)
        if step.get("name") == "Run the Kani smoke harnesses"
    )
    assert install < check < proof, names
    assert "make kani-full" not in str(steps[proof].get("run", "")), names


def test_nightly_job_runs_the_full_tier() -> None:
    """The nightly job runs every harness with a longer ceiling."""
    workflow = _proofs_workflow()
    jobs = workflow["jobs"]
    assert "kani-nightly" in jobs, sorted(jobs)
    smoke = jobs["kani-smoke"]
    nightly = jobs["kani-nightly"]
    assert nightly["timeout-minutes"] > smoke["timeout-minutes"], nightly
    runs = [str(step.get("run", "")) for step in nightly["steps"]]
    assert any("make kani-full" in run for run in runs), runs
    assert "schedule" in _triggers(workflow), _triggers(workflow)


def test_path_filters_cover_every_kani_input() -> None:
    """Every manifest and harness file the Kani build compiles is filtered."""
    workflow = _proofs_workflow()
    required = {
        "crates/rstest-bdd/Cargo.toml",
        "Cargo.toml",
        "Cargo.lock",
        KANI_MODULE,
        CONVERSION_MODULE,
        "crates/rstest-bdd/src/reporting/conversion/**",
        "tools/kani/VERSION",
        "Makefile",
        "tools/rust-prover-tools/REF",
    }
    for trigger in ("push", "pull_request"):
        filters = list(_triggers(workflow)[trigger]["paths"])
        missing = [
            path
            for path in required
            if not any(fnmatch.fnmatchcase(path, pattern) for pattern in filters)
        ]
        assert not missing, f"{trigger} filters miss {sorted(missing)}"


def test_workflow_pin_matches_the_prover_tools_ref() -> None:
    """CI installs the same rust-prover-tools revision the Makefile runs."""
    ref = re.search(r"ref: ([0-9a-f]{40})", REF_FILE.read_text(encoding="utf-8"))
    assert ref is not None, "tools/rust-prover-tools/REF should name a revision"
    workflow = WORKFLOW.read_text(encoding="utf-8")
    assert workflow.count(f"prover-tools-sha: {ref.group(1)}") >= 3, workflow


def test_mutation_testing_excludes_the_kani_module() -> None:
    """cargo-mutants does not evaluate cfg(kani), so its module is excluded."""
    workflow = yaml.safe_load(MUTATION_WORKFLOW.read_text(encoding="utf-8"))
    job = workflow["jobs"]["mutation"]
    globs = job["with"]["exclude-globs"].split(",")
    assert KANI_MODULE in globs, globs
