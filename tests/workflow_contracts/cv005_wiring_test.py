"""Contract for the wiring of the shared CV-005 contract check.

The CV-005 clauses live in ``leynos/shared-actions`` (``cv005-contracts``) and
the library's own suite proves them. What the library cannot prove is that this
repository calls it: that the Makefile names a full commit, runs
``check --repository .`` under the Python the library needs, that
``.github/cv005.toml`` names this repository, that ``make all`` includes the
target, and that CI runs it. Each of those is read here by running ``make -n``
and parsing the workflow, so removing or misspelling any of them fails a test.

Run via ``make test-workflow-contracts``.
"""

import re
import subprocess  # ruff: ignore[suspicious-subprocess-import]  # The wiring is read from make -n.
import tomllib
import typing as typ
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
REPOSITORY = "leynos/rstest-bdd"
TARGET = "test-workflow-contracts"
TOOLS_CELL = "${{ matrix.tools }}"
SOURCE = (
    "git+https://github.com/leynos/shared-actions@{ref}"
    "#subdirectory=packages/cv005-contracts"
)
FULL_COMMIT = re.compile(r"[0-9a-f]{40}")
PIN = re.compile(r"^CV005_CONTRACTS_REF \?= (\S+)$", re.MULTILINE)


def _make_n(target: str) -> str:
    """Return the commands ``make -n TARGET`` would run.

    Returns
    -------
    str
        The dry-run output, one command per line.

    Examples
    --------
    ``_make_n("test-workflow-contracts")`` returns the ``uv tool run`` line that
    runs ``cv005-contracts check --repository .``, followed by the remaining
    pytest contracts.
    """
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true]  # Fixed argument list, no shell.
        ["make", "-n", target],  # ruff: ignore[start-process-with-partial-path]  # make comes from PATH, as in the gate.
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout


def _pinned_commit() -> str:
    """Return the commit ``CV005_CONTRACTS_REF`` names in the Makefile.

    Returns
    -------
    str
        The value assigned to ``CV005_CONTRACTS_REF``.

    Examples
    --------
    With ``CV005_CONTRACTS_REF ?= 8897779...`` in the Makefile, this returns the
    forty-character hash, which the tests then compare with the checker's
    source.
    """
    match = PIN.search((ROOT / "Makefile").read_text("utf-8"))
    assert match is not None, "the Makefile must set CV005_CONTRACTS_REF"
    return match[1]


def test_the_pin_is_a_full_commit() -> None:
    """Refuse a branch, tag or abbreviated commit as the checker's source."""
    pin = _pinned_commit()
    assert FULL_COMMIT.fullmatch(pin), f"{pin!r} is not a full commit hash"


def test_the_target_runs_the_pinned_checker_on_this_repository() -> None:
    """Run ``check --repository .`` from the pinned source under Python 3.14."""
    commands = _make_n(TARGET)
    source = SOURCE.format(ref=_pinned_commit())
    runs = [line for line in commands.splitlines() if "cv005-contracts" in line]
    assert len(runs) == 1, f"expected one checker invocation, got {runs!r}"
    run = runs[0]
    assert "uv tool run" in run, run
    assert "--python 3.14" in run, run
    assert f"--from '{source}'" in run, run
    assert run.rstrip().endswith("cv005-contracts check --repository ."), run


def test_the_repository_parameter_names_this_repository() -> None:
    """Hold ``.github/cv005.toml`` to this repository's name."""
    config = tomllib.loads((ROOT / ".github" / "cv005.toml").read_text("utf-8"))
    assert config.get("repository") == REPOSITORY, config


def test_make_all_includes_the_target() -> None:
    """Run the checker from the comprehensive gate as well as on its own."""
    source = SOURCE.format(ref=_pinned_commit())
    commands = _make_n("all")
    assert f"--from '{source}'" in commands, commands
    assert "cv005-contracts check --repository ." in commands, commands


def _ci_holders() -> list[tuple[dict[str, typ.Any], dict[str, typ.Any]]]:
    """Return each (job, step) pair of ``ci.yml`` that runs the target."""
    workflow = yaml.safe_load(
        (ROOT / ".github" / "workflows" / "ci.yml").read_text("utf-8")
    )
    return [
        (job, step)
        for job in workflow["jobs"].values()
        for step in job.get("steps", [])
        if f"make {TARGET}" in str(step.get("run", ""))
    ]


def test_ci_runs_the_exact_target_with_no_ignored_failure() -> None:
    """Require the step's command to be the target, and its failure to count."""
    holders = _ci_holders()
    assert holders, f"ci.yml must run `make {TARGET}` in a step"
    for job, step in holders:
        assert str(step.get("run", "")).strip() == f"make {TARGET}", step
        assert "continue-on-error" not in step, step
        assert "continue-on-error" not in job, job


def _only_the_classifier_condition(job: dict[str, typ.Any]) -> bool:
    """Return whether a job carries no condition but the config-only classifier."""
    condition = job.get("if")
    return condition is None or "config-only" in str(condition)


def test_ci_gates_the_target_only_on_the_tools_cell() -> None:
    """Require the step to carry exactly ``matrix.tools`` and the cell to exist.

    The merge gate installs its tools on one matrix cell, so no condition on
    the job may skip it except the config-only classifier, whose opposite case
    :func:`test_the_target_runs_on_both_classifier_outcomes` holds to the same
    target.
    """
    for job, step in _ci_holders():
        assert step.get("if") == TOOLS_CELL, step
        assert _only_the_classifier_condition(job), job
        include = job["strategy"]["matrix"]["include"]
        assert any(cell.get("tools") is True for cell in include), include


def test_the_target_runs_on_both_classifier_outcomes() -> None:
    """Run the merge gate whether or not the pull request is config-only.

    The lane that runs when the classifier says no and the shim that runs when
    it says yes must both hold the target, so a config-only pull request is
    never merged without it.
    """
    holders = [job for job, _ in _ci_holders()]
    skipped_when_config_only = [
        job for job in holders if "!=" in str(job.get("if", ""))
    ]
    run_only_when_config_only = [
        job for job in holders if "==" in str(job.get("if", ""))
    ]
    unconditional = [job for job in holders if job.get("if") is None]
    assert unconditional or (skipped_when_config_only and run_only_when_config_only), (
        "the target must run on every pull request: either unconditionally, or "
        "in both a lane and a shim that cover the two classifier outcomes"
    )
