"""Keep every required context reporting when a pull request is config-only.

A job-level ``if:`` that skips a matrix job reports its unexpanded name, so the
expanded contexts that branch protection requires would never arrive on a
config-only pull request. ``ci.yml`` therefore pairs each matrix job that the
``changes`` job can skip with a shim that runs only in the opposite case and
publishes the same names. The contract is the property that matters: for every
such pair, the rendered check names are identical, so exactly one job publishes
each required context whichever way the classifier decides.

Run with:

    pytest tests/workflow_contracts/config_scope_shim_test.py
"""

import typing as typ

import pytest
from job_name_support import JobRef, matrix_jobs, matrix_rows, render_job_name
from workflow_support import jobs

#: The classifier output whose value decides between a lane and its shim.
_OUTPUT = "config-only"


def _condition(job: JobRef) -> str:
    """Return a job's ``if`` expression as text, empty when it has none.

    Parameters
    ----------
    job : JobRef
        The job to read.

    Returns
    -------
    str
        The condition, or an empty string.
    """
    return str(job.document.get("if", ""))


def _rendered_names(job: JobRef) -> list[str]:
    """Render a matrix job's check name for each row.

    Parameters
    ----------
    job : JobRef
        A matrix job with a declared ``name``.

    Returns
    -------
    list[str]
        One check name per matrix row, in row order.
    """
    declared = str(job.document["name"])
    return [render_job_name(declared, row) for row in matrix_rows(job.document)]


def _gated_jobs() -> tuple[list[JobRef], list[JobRef]]:
    """Split the matrix jobs that read the classifier into lanes and shims.

    Returns
    -------
    tuple[list[JobRef], list[JobRef]]
        The jobs that run when the pull request is not config-only, and the
        jobs that run when it is.
    """
    gated = [job for job in matrix_jobs() if _OUTPUT in _condition(job)]
    shims = [job for job in gated if f"{_OUTPUT} == " in _condition(job)]
    lanes = [job for job in gated if job not in shims]
    return lanes, shims


def test_the_classifier_gates_at_least_one_matrix_lane() -> None:
    """Refuse a vacuous pass when no lane is gated.

    Every contract below ranges over the gated jobs, so a traversal that found
    none would report success while asserting nothing.
    """
    lanes, shims = _gated_jobs()
    assert lanes, "ci.yml:build-test should read the config-only classifier"
    assert shims, "the gated lane needs a shim that runs in the opposite case"


def test_the_shims_publish_exactly_the_contexts_the_lanes_do() -> None:
    """Expand both matrices and compare the check names they publish.

    A drift in either direction strands a required context on a config-only
    pull request or publishes a stray one, so the two sets of names must be
    equal.
    """
    lanes, shims = _gated_jobs()
    lane_names = sorted(name for job in lanes for name in _rendered_names(job))
    shim_names = sorted(name for job in shims for name in _rendered_names(job))
    assert shim_names == lane_names, (
        "the shim and the lane must publish the same required contexts: "
        f"lane {lane_names}, shim {shim_names}"
    )


def test_no_shim_name_collides_with_another_shim_row() -> None:
    """Keep each shim row on its own context.

    Two shim rows that rendered the same name would collapse two required
    contexts into one, exactly as the lanes' own name shape forbids.
    """
    _, shims = _gated_jobs()
    names = [name for job in shims for name in _rendered_names(job)]
    assert len(set(names)) == len(names), f"duplicate shim contexts: {names}"


def _needs_changes(document: object) -> bool:
    """Return whether a job mapping lists ``changes`` among its ``needs``."""
    needs = document.get("needs") if isinstance(document, dict) else None
    if isinstance(needs, str):
        return needs == "changes"
    return isinstance(needs, list) and "changes" in needs


@pytest.mark.parametrize("side", [0, 1], ids=["lane", "shim"])
def test_both_sides_wait_for_the_classifier(side: int) -> None:
    """Make both sides depend on ``changes``, so the output they read exists.

    Parameters
    ----------
    side : int
        ``0`` for the lanes, ``1`` for the shims.
    """
    missing = [
        job.where for job in _gated_jobs()[side] if not _needs_changes(job.document)
    ]
    assert not missing, f"these jobs read the classifier without needing it: {missing}"


def test_the_classifier_never_skips_markdown_the_lane_lints() -> None:
    """Keep Markdown out of the classifier's config-only list.

    ``make markdownlint`` runs inside the skipped lane, so a pull request that
    changes a Markdown file, an issue or pull request template included, has
    to run it. The classifier's own default list holds those templates, so the
    workflow must pass an explicit list without them.
    """
    steps = [
        step
        for job in jobs("ci.yml").values()
        for step in typ.cast("list[dict[str, object]]", job.get("steps") or [])
        if step.get("id") == "classify"
    ]
    assert steps, "ci.yml should classify the pull request in a step"
    inputs = steps[0].get("with")
    listed = (
        str(inputs.get("config-only-paths", "")) if isinstance(inputs, dict) else ""
    )
    assert listed.strip(), "ci.yml must pass an explicit config-only-paths list"
    markdown = [
        line
        for line in listed.split()
        if line.endswith((".md", "/**")) or "TEMPLATE" in line
    ]
    assert not markdown, f"these config-only paths hold Markdown: {markdown}"
