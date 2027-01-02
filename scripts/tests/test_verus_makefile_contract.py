"""Integration coverage for the Verus Makefile and workflow pins."""

import re
import shlex
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - integration test invokes the trusted local Makefile.
import typing as typ

import verus_makefile_fixtures as fixtures
import yaml

if typ.TYPE_CHECKING:
    from pathlib import Path

from verus_makefile_fixtures import REPO_ROOT

REF_FILE = REPO_ROOT / "tools/rust-prover-tools/REF"
VERSION_FILE = REPO_ROOT / "tools/verus/VERSION"
SUMS_FILE = REPO_ROOT / "tools/verus/SHA256SUMS"
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"


def test_pin_files_are_well_formed() -> None:
    """The three pins are present, pinned, and name the same archive."""
    ref_text = REF_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"ref: [0-9a-f]{40}", ref_text), ref_text
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+\.[0-9a-f]+", version), version
    sums = SUMS_FILE.read_text(encoding="utf-8")
    assert f"verus-{version}-x86-linux.zip" in sums, sums
    assert re.search(r"^[0-9a-f]{64}\s", sums, flags=re.MULTILINE), sums


def test_verus_runs_every_registered_proof_root() -> None:
    """The proof target registers the outline root beside the kernel."""
    roots = fixtures.make_variable_with_continuations("VERUS_PROOF_FILES").split()
    assert roots == fixtures.PROOF_ROOT_FILES, roots


def test_verus_runs_the_registered_proof(tmp_path: Path) -> None:
    """The proof target runs every registered root with the pinned solver."""
    invocation = fixtures.run_make("verus", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert (
        list(fixtures.recorded_arguments(invocation))
        == fixtures.EXPECTED_VERUS_ARGUMENTS
    ), invocation.records


def test_proof_targets_clear_verus_binary_overrides(tmp_path: Path) -> None:
    """An ambient verifier override never reaches the prover-tools runner."""
    overrides = {
        "VERUS_BIN": "/nonexistent/verus",
        "INPUT_VERUS_BIN": "/nonexistent/verus",
    }
    invocation = fixtures.run_make("verus", tmp_path, environment_extra=overrides)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert (
        list(fixtures.recorded_arguments(invocation))
        == fixtures.EXPECTED_VERUS_ARGUMENTS
    ), invocation.records


def test_verus_negative_runs_and_locates_every_control(tmp_path: Path) -> None:
    """Every control is rejected and then located by the analyser."""
    invocation = fixtures.run_make("verus-negative", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    calls = list(fixtures.recorded_arguments(invocation))
    runs = [call for call in calls if call[:2] == ("verus", "run")]
    analyses = [call for call in calls if call[:2] == ("verus", "analyse-log")]
    controls = fixtures.make_variable_with_continuations(
        "VERUS_NEGATIVE_CONTROLS"
    ).split()
    assert len(runs) == len(controls), calls
    assert len(analyses) == len(controls), calls
    for control, run, analysis in zip(controls, runs, analyses, strict=True):
        root, region = control.split(":", 1)
        assert run[-1] == root, run
        assert "--expect-failure" in analysis, analysis
        assert analysis[analysis.index("--expect-failure") + 1] == region, analysis


def test_verus_negative_fails_when_a_control_verifies(tmp_path: Path) -> None:
    """A control that passes verification fails the target."""
    # Rewrite every proof-file branch to succeed, simulating a missed fault.
    fake = fixtures.write_executable(
        tmp_path / "prover-tools-ok",
        fixtures.FAKE.replace(
            "            *main.rs) run_mode=0 ;;\n            *) run_mode=1 ;;",
            "            *) run_mode=0 ;;",
        ),
    )
    log = tmp_path / "ok.log"
    environment = fixtures.make_environment()
    environment["FAKE_PROVER_TOOLS_LOG"] = fixtures.shell_path(log)
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - trusted local Makefile.
        [
            executable,
            "--no-print-directory",
            "verus-negative",
            "PROVER_TOOLS_CONTRACT_TEST=1",
            f"PROVER_TOOLS={shlex.quote(fixtures.shell_path(fake))}",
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
    invocation = fixtures.run_make(
        "verus-trust-audit", tmp_path, environment_extra={"TRUSTED_ITEMS": "2"}
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "2 trusted items" in invocation.result.stdout, invocation.result.stdout


def test_environment_cannot_unlock_the_contract_seam(tmp_path: Path) -> None:
    """Environment values never substitute the pinned prover-tools command."""
    fake = fixtures.write_executable(tmp_path / "prover-tools-env", fixtures.FAKE)
    log = tmp_path / "env.log"
    recorder = fixtures.write_executable(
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
    environment = fixtures.make_environment()
    environment.update({
        "PROVER_TOOLS": fixtures.shell_path(fake),
        "PROVER_TOOLS_CONTRACT_TEST": "1",
        "FAKE_PROVER_TOOLS_LOG": fixtures.shell_path(log),
        "FAKE_UV_LOG": fixtures.shell_path(tmp_path / "uv.log"),
        "UV": shlex.quote(fixtures.shell_path(recorder)),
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
    text = fixtures.MAKEFILE.read_text(encoding="utf-8")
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
