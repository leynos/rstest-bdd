"""Integration coverage for the pipe-capture Verus Makefile targets."""

import fnmatch
import shlex
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - trusted local Makefile.
import typing as typ

import yaml

if typ.TYPE_CHECKING:
    from pathlib import Path
from verus_pipe_capture_contract_support import (
    FAKE,
    PIPE_CAPTURE_PROOF_ROOT,
    REPO_ROOT,
    WORKFLOW,
    _shell_path,
    make_environment,
    make_variable_with_continuations,
    recorded_arguments,
    run_make,
    write_executable,
)

PIPE_CAPTURE_NEGATIVE_DIR = REPO_ROOT / "verus/pipe_capture/negative"
PIPE_CAPTURE_BRIDGE_TESTS = (
    "scripts/tests/test_check_verus_kernel_bridge.py",
    "scripts/tests/test_check_verus_pipe_capture_bridge.py",
)


def test_pipe_capture_proof_runs_with_the_pinned_runner(tmp_path: Path) -> None:
    """The pipe-capture target runs its proof root with the pinned solver."""
    invocation = run_make("verus-pipe-capture", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    expected = [
        (
            "verus",
            "run",
            "--repo-root",
            ".",
            "--z3",
            "pinned",
            "--proof-file",
            PIPE_CAPTURE_PROOF_ROOT,
        )
    ]
    assert list(recorded_arguments(invocation)) == expected, invocation.records


def test_pipe_capture_clears_verus_binary_overrides(tmp_path: Path) -> None:
    """An ambient verifier override never reaches the pipe-capture recipe."""
    overrides = {
        "VERUS_BIN": "/nonexistent/verus",
        "INPUT_VERUS_BIN": "/nonexistent/verus",
    }
    invocation = run_make("verus-pipe-capture", tmp_path, environment_extra=overrides)

    assert invocation.result.returncode == 0, invocation.result.stdout
    # The fake exits 97 if either override survives into the recipe shell.
    assert list(recorded_arguments(invocation)) == [
        (
            "verus",
            "run",
            "--repo-root",
            ".",
            "--z3",
            "pinned",
            "--proof-file",
            PIPE_CAPTURE_PROOF_ROOT,
        )
    ], invocation.records


def test_pipe_capture_negative_runs_and_locates_every_control(
    tmp_path: Path,
) -> None:
    """Every pipe-capture control is rejected and then located."""
    invocation = run_make("verus-pipe-capture-negative", tmp_path)

    assert invocation.result.returncode == 0, invocation.result.stdout
    calls = list(recorded_arguments(invocation))
    runs = [call for call in calls if call[:2] == ("verus", "run")]
    analyses = [call for call in calls if call[:2] == ("verus", "analyse-log")]
    controls = make_variable_with_continuations(
        "PIPE_CAPTURE_NEGATIVE_CONTROLS"
    ).split()
    assert len(runs) == len(controls), calls
    assert len(analyses) == len(controls), calls
    for control, run, analysis in zip(controls, runs, analyses, strict=True):
        root, region = control.split(":", 1)
        assert run[-1] == root, run
        assert "--expect-failure" in analysis, analysis
        assert analysis[analysis.index("--expect-failure") + 1] == region, analysis


def test_pipe_capture_negative_fails_when_a_control_verifies(
    tmp_path: Path,
) -> None:
    """A pipe-capture control that passes verification fails the target."""
    fake = write_executable(
        tmp_path / "prover-tools-ok",
        FAKE.replace(
            "            *main.rs) run_mode=0 ;;\n            *) run_mode=1 ;;",
            "            *) run_mode=0 ;;",
        ),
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
            "verus-pipe-capture-negative",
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


def test_pipe_capture_trust_audit_fails_on_a_trusted_item(
    tmp_path: Path,
) -> None:
    """The pipe-capture audit turns a non-zero count into a failure."""
    invocation = run_make(
        "verus-pipe-capture-trust-audit",
        tmp_path,
        environment_extra={"TRUSTED_ITEMS": "2"},
    )

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert "2 trusted items" in invocation.result.stdout, invocation.result.stdout


def test_workflow_runs_the_pipe_capture_proofs() -> None:
    """CI runs the three pipe-capture targets and captures their transcripts."""
    workflow = WORKFLOW.read_text(encoding="utf-8")
    pairs = (
        ("verus-pipe-capture", "verus-pipe-capture-transcript.log"),
        ("verus-pipe-capture-negative", "verus-pipe-capture-negative-transcript.log"),
        (
            "verus-pipe-capture-trust-audit",
            "verus-pipe-capture-trust-audit-transcript.log",
        ),
    )
    for target, transcript in pairs:
        expected = f"make {target} 2>&1 | tee {transcript}"
        assert expected in workflow, f"proofs.yml is missing {expected!r}"
        assert transcript in workflow, f"proofs.yml must capture {transcript}"


def test_workflow_path_filters_cover_the_pipe_capture_proof_tree() -> None:
    """Negative controls and bridge tests each trigger the proof lane."""
    triggers = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))[True]
    negative_controls = sorted(
        f"verus/pipe_capture/negative/{path.name}"
        for path in PIPE_CAPTURE_NEGATIVE_DIR.glob("*.rs")
    )
    assert negative_controls, "the pipe-capture negative controls should exist"
    candidates = [
        *negative_controls,
        *(path for path in PIPE_CAPTURE_BRIDGE_TESTS if (REPO_ROOT / path).is_file()),
    ]
    for event in ("push", "pull_request"):
        paths = triggers[event]["paths"]
        unmatched = [
            path
            for path in candidates
            if not any(fnmatch.fnmatchcase(path, pattern) for pattern in paths)
        ]
        assert not unmatched, f"proofs.yml {event} filters miss {unmatched}"
