"""Workflow-pin coverage for the Verus proof gates.

These checks live beside the Makefile contract tests so each Python module
stays within the repository's 400-line limit.
"""

import re
import typing as typ
from pathlib import Path

import yaml
from verus_proof_registry import load_registry

REPO_ROOT = Path(__file__).resolve().parents[2]
REF_FILE = REPO_ROOT / "tools/rust-prover-tools/REF"
WORKFLOW = REPO_ROOT / ".github/workflows/proofs.yml"
REGISTRY = load_registry(REPO_ROOT)


def _workflow() -> dict[typ.Any, typ.Any]:
    """Return the parsed proof workflow document."""
    loaded = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    assert isinstance(loaded, dict), loaded
    return loaded


def _event_paths(workflow: dict[typ.Any, typ.Any], event: str) -> list[str]:
    """Return the path filter list for one event."""
    paths = workflow[True][event]["paths"]
    assert isinstance(paths, list), paths
    return paths


def test_workflow_pin_matches_the_prover_tools_ref() -> None:
    """CI installs the same rust-prover-tools revision the Makefile runs."""
    ref = re.search(r"ref: ([0-9a-f]{40})", REF_FILE.read_text(encoding="utf-8"))
    assert ref is not None, "tools/rust-prover-tools/REF should name a revision"
    workflow = WORKFLOW.read_text(encoding="utf-8")
    expected = (
        f"prover-tools-sha: {ref.group(1)}",
        "tools: verus",
        "make build-python",
        "make verus-check",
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


def test_workflow_triggers_match_registry_paths_both_events() -> None:
    """Both push and pull_request filters cover every registered trigger path."""
    workflow = _workflow()
    expected = list(REGISTRY.trigger_paths())
    for event in ("push", "pull_request"):
        paths = _event_paths(workflow, event)
        assert len(paths) == len(set(paths)), f"{event} has duplicate path filters"
        assert paths == expected, f"{event} path filters drifted from the registry"
        required = (
            "verus/**",
            "tools/verus/**",
            "tools/rust-prover-tools/**",
            "Makefile",
            ".github/workflows/proofs.yml",
        )
        missing = [entry for entry in required if entry not in paths]
        assert not missing, f"{event} filters miss required triggers: {missing}"


def test_production_only_change_triggers_both_events() -> None:
    """A production-source change reaches the proof lane without proof edits."""
    workflow = _workflow()
    for event in ("push", "pull_request"):
        paths = _event_paths(workflow, event)
        for root in REGISTRY.roots:
            assert root.module_entry in paths, (event, root.module_entry)
            for source in root.production_sources:
                assert source in paths, (event, source)
        for manifest in (
            "Cargo.toml",
            "Cargo.lock",
            "crates/rstest-bdd-macros/Cargo.toml",
            "crates/rstest-bdd-patterns/Cargo.toml",
            "pyproject.toml",
            "uv.lock",
        ):
            assert manifest in paths, (event, manifest)
        for helper in (
            "scripts/verus_bridge_common.py",
            "scripts/verus_proof_registry.py",
            "scripts/check_verus_proofs.py",
            "scripts/run_verus_proofs.py",
            "scripts/verus_proof_runner.py",
            "scripts/verus_proof_command.py",
            "scripts/verus_proof_linkage.py",
        ):
            assert helper in paths, (event, helper)


def test_workflow_schedule_dispatch_and_permissions_are_preserved() -> None:
    """Scheduled/manual runs remain, with read-only default permissions."""
    workflow = _workflow()
    triggers = workflow[True]
    assert "schedule" in triggers, "proofs.yml must keep its weekly schedule"
    assert triggers["schedule"] == [{"cron": "17 3 * * 1"}], triggers["schedule"]
    assert "workflow_dispatch" in triggers, "proofs.yml must stay dispatchable"
    assert workflow["permissions"] == {"contents": "read"}, workflow["permissions"]
    report = workflow["jobs"]["report-failure"]
    assert report["permissions"] == {"issues": "write"}, report["permissions"]


def test_workflow_runs_on_push_and_uploads_transcripts() -> None:
    """D23 requires a push trigger and uploaded proof transcripts and evidence."""
    workflow = WORKFLOW.read_text(encoding="utf-8")
    parsed = _workflow()
    assert "push" in parsed[True], "proofs.yml must also run on push (D23)"
    assert "actions/upload-artifact@" in workflow, (
        "proofs.yml must upload the proof transcripts (D23)"
    )
    for transcript in (
        "verus-check-transcript.log",
        "verus-transcript.log",
        "verus-negative-transcript.log",
        "verus-trust-audit-transcript.log",
        "target/verus-run/**",
    ):
        assert transcript in workflow, f"proofs.yml must capture {transcript}"
    assert "retention-days: 30" in workflow, workflow
    upload_steps = [
        step
        for step in parsed["jobs"]["verus"]["steps"]
        if str(step.get("uses", "")).startswith("actions/upload-artifact@")
    ]
    assert len(upload_steps) == 1, upload_steps
    assert upload_steps[0].get("if") == "always()", upload_steps
