"""Contract tests for the command-local variant-admission activation marker.

The ``nested_fixture_preparation`` hook in the variant-admission binary must
run its fixture builds only in dedicated preparation invocations. It is gated
on the exact command-local value ``RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1``:
every real preparation site sets it as a command-local assignment, and no
ordinary test route sets it. These tests read the Makefile and workflow text
so a later edit that moves the marker into a persistent environment, drops it
from one preparation branch, or adds it to a timed run is rejected before a
host pays for a cold build inside a timed test.
"""

import typing as typ
from pathlib import Path

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPO_ROOT / "Makefile"
CI_WORKFLOW = REPO_ROOT / ".github" / "workflows" / "ci.yml"
COVERAGE_WORKFLOW = REPO_ROOT / ".github" / "workflows" / "coverage-main.yml"

MARKER = "RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1"


def _steps(workflow: Path) -> list[dict[str, object]]:
    """Return every step in the workflow's jobs, in document order."""
    data = yaml.safe_load(workflow.read_text(encoding="utf-8"))
    steps: list[dict[str, object]] = []
    for job in data["jobs"].values():
        steps.extend(job.get("steps", []))
    return steps


def _prepare_command_steps(workflow: Path) -> list[dict[str, object]]:
    """Return the steps carrying a ``prepare-command`` input."""
    steps: list[dict[str, object]] = []
    for step in _steps(workflow):
        with_block = step.get("with")
        if isinstance(with_block, dict) and "prepare-command" in with_block:
            steps.append(step)
    return steps


def _warm_step(workflow: Path) -> dict[str, object]:
    """Return the trunk step that warms the nested fixture builds."""
    matches = [
        step
        for step in _steps(workflow)
        if step.get("name") == "Warm the nested fixture builds"
    ]
    assert len(matches) == 1, f"expected one warm step, got {matches!r}"
    return matches[0]


def test_the_makefile_marks_every_preparation_branch_command_locally() -> None:
    """Both branches must carry the marker as an assignment on the command line."""
    recipe = (
        MAKEFILE
        .read_text(encoding="utf-8")
        .split("prepare-nested-fixtures:", 1)[1]
        .split("\n\n", 1)[0]
    )
    nextest_branch, fallback_branch = recipe.split("else", 1)

    assert recipe.count(MARKER) == 2, (
        "both the nextest and plain Cargo preparation branches must set the "
        f"command-local marker, got {recipe!r}"
    )
    assert MARKER in nextest_branch.split("nextest run", 1)[0], (
        "the nextest branch must set the marker on its command"
    )
    assert MARKER in fallback_branch.split("$(CARGO) test", 1)[0], (
        "the plain Cargo branch must set the marker on its command"
    )
    assert "--run-ignored" not in recipe, (
        "the marker replaces ignored-test selection; the recipe must not also "
        "select ignored tests"
    )
    assert "include-ignored" not in recipe, (
        "the marker replaces ignored-test selection; the fallback must not "
        "select ignored tests"
    )


def test_no_timed_makefile_target_sets_the_marker() -> None:
    """The timed nextest passes must never activate the preparation hook."""
    text = MAKEFILE.read_text(encoding="utf-8")
    prepare_block = text.split("prepare-nested-fixtures:", 1)[1].split("\n\n", 1)[0]
    remainder = text.replace(prepare_block, "")
    non_comment_lines = [
        line for line in remainder.splitlines() if not line.lstrip().startswith("#")
    ]

    assert MARKER not in "\n".join(non_comment_lines), (
        "only make prepare-nested-fixtures may set the activation marker; an "
        "ordinary test target that set it would run fixture builds inside a "
        "timed test"
    )


def test_every_prepare_command_marks_its_preparation_command_locally() -> None:
    """Both Linux coverage prepare commands must set the marker on the command."""
    for workflow in (CI_WORKFLOW, COVERAGE_WORKFLOW):
        steps = _prepare_command_steps(workflow)
        assert steps, f"{workflow.name} must keep its prepare-command steps"
        for step in steps:
            with_block = typ.cast("dict[str, object]", step["with"])
            command = with_block["prepare-command"]
            assert isinstance(command, str), (
                f"{workflow.name} prepare-command must be a string, got {command!r}"
            )
            assert MARKER in command, (
                f"{workflow.name} prepare-command must set the command-local "
                f"marker, got {command!r}"
            )


def test_the_trunk_warm_step_marks_its_preparation_command_locally() -> None:
    """The trunk fixture warm-up must set the marker on its own command line."""
    warm = _warm_step(COVERAGE_WORKFLOW)
    run = warm.get("run")
    assert isinstance(run, str), f"the warm step must run shell commands, got {run!r}"
    assert MARKER in run, (
        f"the trunk warm step must set the command-local marker, got {run!r}"
    )
    assert "nested_fixture_preparation" in run, (
        f"the trunk warm step must select the preparation tests, got {run!r}"
    )


@pytest.mark.parametrize(
    "workflow", [CI_WORKFLOW, COVERAGE_WORKFLOW], ids=["ci", "coverage-main"]
)
def test_no_workflow_step_exports_the_marker(workflow: Path) -> None:
    """The marker must stay a command-local assignment, never a step env."""
    text = workflow.read_text(encoding="utf-8")

    assert "RSTEST_BDD_VARIANT_ADMISSION_PREPARE:" not in text, (
        f"{workflow.name} must not export the marker through a step env block"
    )
    assert "export RSTEST_BDD_VARIANT_ADMISSION_PREPARE" not in text, (
        f"{workflow.name} must not export the marker into an ambient environment"
    )
    assert "RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1" in text, (
        f"{workflow.name} must set the marker on its preparation command"
    )
