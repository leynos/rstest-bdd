"""Integration coverage for the registry-driven Verus Makefile targets."""

import re
import shlex
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - integration test invokes the trusted local Makefile.
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

from verus_makefile_contract_support import (
    EXPECTED_VERUS_ARGUMENTS,
    FAKE,
    MAKEFILE,
    PROOF_ROOTS,
    REF_FILE,
    REGISTRY,
    REPO_ROOT,
    SUMS_FILE,
    VERSION_FILE,
    MakeOptions,
    _shell_path,
    make_environment,
    recorded_analyses,
    recorded_arguments,
    recorded_runs,
    run_make,
    write_executable,
)


def test_pin_files_are_well_formed() -> None:
    """The three pins are present, pinned, and name the same archive."""
    ref_text = REF_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"ref: [0-9a-f]{40}", ref_text), ref_text
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    assert re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+\.[0-9a-f]+", version), version
    sums = SUMS_FILE.read_text(encoding="utf-8")
    assert f"verus-{version}-x86-linux.zip" in sums, sums
    assert re.search(r"^[0-9a-f]{64}\s", sums, flags=re.MULTILINE), sums


def test_verus_runs_every_registered_root_and_keeps_evidence(tmp_path: Path) -> None:
    """Every registered root runs and leaves per-root transcript evidence."""
    invocation = run_make("verus", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert recorded_runs(invocation) == EXPECTED_VERUS_ARGUMENTS, invocation.records
    analyses = recorded_analyses(invocation)
    assert len(analyses) == len(PROOF_ROOTS), invocation.records
    assert all("--require-full" in call and "--format" in call for call in analyses), (
        analyses
    )
    evidence = list((tmp_path / "verus-run").glob("positive-*"))
    assert len(evidence) == 1, evidence
    for root in REGISTRY.roots:
        assert (evidence[0] / root.id / "positive.log").is_file(), root.id
        assert (evidence[0] / root.id / "positive-analysis.json").is_file(), root.id


def test_proof_targets_clear_verus_binary_overrides(tmp_path: Path) -> None:
    """An ambient verifier override never reaches the prover-tools runner."""
    overrides = {
        "VERUS_BIN": "/nonexistent/verus",
        "INPUT_VERUS_BIN": "/nonexistent/verus",
    }
    invocation = run_make("verus", tmp_path, MakeOptions(environment_extra=overrides))

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert recorded_runs(invocation) == EXPECTED_VERUS_ARGUMENTS, invocation.records


def test_verus_negative_runs_and_locates_every_registered_control(
    tmp_path: Path,
) -> None:
    """Every registered control fails and is located in its registered region."""
    invocation = run_make("verus-negative", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    controls = [control for _, control in REGISTRY.controls]
    runs = recorded_runs(invocation)
    analyses = recorded_analyses(invocation)
    assert [call[call.index("--proof-file") + 1] for call in runs] == [
        control.entry for control in controls
    ], f"negative runs drifted: {runs}"
    assert [call[call.index("--expect-failure") + 1] for call in analyses] == [
        control.region for control in controls
    ], f"negative regions drifted: {analyses}"
    evidence = list((tmp_path / "verus-run").glob("negative-*"))
    assert len(evidence) == 1, evidence
    for root, control in REGISTRY.controls:
        base = evidence[0] / root.id / "negative" / control.id
        assert (base / "run.log").is_file(), control.id
        assert (base / "analysis.json").is_file(), control.id


def test_harness_keeps_all_six_controls() -> None:
    """The harness-borrow root retains its six seeded controls."""
    harness = next(root for root in REGISTRY.roots if root.id == "harness_borrow")
    assert [control.id for control in harness.controls] == [
        "N0",
        "N1",
        "N2",
        "N3",
        "N4",
        "N5",
    ], f"harness controls changed: {[control.id for control in harness.controls]}"
    for control in harness.controls:
        assert "/negative/main_" in control.entry, control.entry


def test_verus_negative_fails_when_a_control_verifies(tmp_path: Path) -> None:
    """A control that passes verification fails the target."""
    invocation = run_make(
        "verus-negative",
        tmp_path,
        MakeOptions(environment_extra={"FAKE_VERIFY_NEGATIVE": "1"}),
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "unexpectedly verified" in invocation.result.stdout, invocation.result.stdout


def test_verus_negative_fails_on_wrong_region(tmp_path: Path) -> None:
    """A failure outside the registered region does not pass a control."""
    invocation = run_make(
        "verus-negative",
        tmp_path,
        MakeOptions(environment_extra={"FAKE_WRONG_REGION": "1"}),
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "control N0" in invocation.result.stdout, invocation.result.stdout
    assert "analyser rejected the control" in invocation.result.stdout, (
        invocation.result.stdout
    )


def test_verus_negative_fails_on_timeout(tmp_path: Path) -> None:
    """A timed-out negative control cannot be counted as a rejected control."""
    invocation = run_make(
        "verus-negative",
        tmp_path,
        MakeOptions(
            environment_extra={"FAKE_SLEEP": "5"},
            make_args=("VERUS_TIMEOUT_SECONDS=0.2",),
        ),
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "timed out" in invocation.result.stdout, invocation.result.stdout


def test_verus_negative_fails_when_tool_is_missing(tmp_path: Path) -> None:
    """A missing prover-tools executable cannot pass a negative check."""
    invocation = run_make(
        "verus-negative",
        tmp_path,
        MakeOptions(prover_tools=tmp_path / "missing-prover-tools"),
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "could not start prover-tools" in invocation.result.stdout, (
        invocation.result.stdout
    )


def test_verus_trust_audit_covers_all_registered_targets(tmp_path: Path) -> None:
    """The audit covers every registered proof root and negative control."""
    invocation = run_make("verus-trust-audit", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    audited = [
        call[-1]
        for call in recorded_arguments(invocation)
        if call[:2] == ("audit", "trust")
    ]
    expected = list(PROOF_ROOTS) + [control.entry for _, control in REGISTRY.controls]
    assert audited == expected, invocation.records
    evidence = list((tmp_path / "verus-run").glob("trust-audit-*"))
    assert len(evidence) == 1, evidence
    assert (evidence[0] / "summary.json").is_file(), "missing trust-audit summary"


def test_verus_trust_audit_fails_on_a_trusted_item(tmp_path: Path) -> None:
    """The audit target turns a non-zero item count into a failure."""
    invocation = run_make(
        "verus-trust-audit",
        tmp_path,
        MakeOptions(environment_extra={"TRUSTED_ITEMS": "2"}),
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
        [
            executable,
            "--no-print-directory",
            "verus",
            f"VERUS_RUN_DIR={shlex.quote(_shell_path(tmp_path / 'verus-run'))}",
        ],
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
        assert "scripts/run_verus_proofs.py" in recipe, recipe
        for forbidden in ("curl", "unzip", "sha256sum", "rustup"):
            assert forbidden not in recipe, f"{target} runs {forbidden}"
    install_start = text.index("\ninstall-verus:")
    install_end = text.index("\n\n", install_start)
    install_recipe = text[install_start:install_end]
    assert "$(PROVER_TOOLS) verus install" in install_recipe, install_recipe
    assert "$(PROVER_TOOLS) z3 install" in install_recipe, install_recipe


def test_verus_flags_are_forwarded_only_to_positive_runs(tmp_path: Path) -> None:
    """VERUS_FLAGS reaches every positive run and never the negative target."""
    positive = run_make(
        "verus",
        tmp_path,
        MakeOptions(make_args=("VERUS_FLAGS=--log-all",)),
    )

    assert positive.result.returncode == 0, positive.result.stdout
    runs = recorded_runs(positive)
    assert all(call[-1:] == ("--log-all",) for call in runs), runs

    negative_dir = tmp_path / "negative"
    negative_dir.mkdir()
    negative = run_make(
        "verus-negative",
        negative_dir,
        MakeOptions(make_args=("VERUS_FLAGS=--log-all",)),
    )

    assert negative.result.returncode == 0, negative.result.stdout
    negative_runs = recorded_runs(negative)
    assert negative_runs, "negative target should run every registered control"
    assert all("--log-all" not in call for call in negative_runs), negative_runs


def test_makefile_defers_mapping_to_registry() -> None:
    """The Makefile carries no duplicate root, control, or trust list."""
    text = MAKEFILE.read_text(encoding="utf-8")
    for stale in ("VERUS_PROOF_FILES", "VERUS_NEGATIVE_CONTROLS", "VERUS_TRUST_ROOTS"):
        assert stale not in text, f"Makefile still defines {stale}"
    assert "scripts/check_verus_proofs.py --repo-root ." in text, text
    lint_start = text.index("\nlint:")
    lint_end = text.index("\n\n", lint_start)
    assert "scripts/check_verus_proofs.py --repo-root ." in text[lint_start:lint_end], (
        "lint recipe must run the registry-driven proof checker"
    )
