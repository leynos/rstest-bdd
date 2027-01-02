"""Workflow-pin coverage for the Verus proof gates.

These checks live beside the Makefile contract tests so each Python module
stays within the repository's 400-line limit.
"""

import re
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[2]
REF_FILE = REPO_ROOT / "tools/rust-prover-tools/REF"
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"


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
