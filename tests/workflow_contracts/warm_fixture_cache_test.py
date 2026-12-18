"""Contracts for the main-branch fixture compiler-cache warm-up step.

The Linux fixture cache is filled only by ``coverage-warmup`` on pushes to
``main``. These tests hold the step's position relative to sccache setup, the
outer instrumented compile, statistics reporting and cache saving, and evaluate
its guard against pull-request, dispatch, Windows and main-push contexts. They
also assert that no pull-request workflow or Makefile path can trigger the
warm-up, and that the Make target invokes the repository-owned driver.

Run via ``make test-workflow-contracts``.
"""

import re

from guard_conditions import admits
from workflow_queries import iter_steps
from workflow_support import job, repository_file, steps

WARMUP_WORKFLOW = "coverage-main.yml"
WARMUP_JOB = "coverage-warmup"
PREFETCH_STEP = "Prefetch fixture dependencies"
COMPILE_STEP = "Compile the instrumented tests"
WARM_STEP = "Warm the fixture compiler cache"
REPORT_STEP = "Report compiler cache statistics"
SAVE_STEP = "Save compiler cache"
CONFIGURE_SCCACHE_STEP = "Configure sccache"
PREFETCH_RUN = "make prefetch-fixture-deps"
WARM_RUN = "make warm-fixture-cache"


def _named_steps() -> dict[str, dict[str, object]]:
    """Index coverage-warmup steps by name, failing on duplicate names."""
    indexed: dict[str, dict[str, object]] = {}
    for step in steps(job(WARMUP_WORKFLOW, WARMUP_JOB)):
        name = str(step.get("name", ""))
        if name:
            assert name not in indexed, f"duplicate step name {name!r} in {WARMUP_JOB}"
            indexed[name] = step
    return indexed


def _position(names: list[str], wanted: str) -> int:
    """Return the declaration position of *wanted*, requiring one occurrence."""
    matches = [index for index, name in enumerate(names) if name == wanted]
    assert len(matches) == 1, f"{WARMUP_JOB} must declare exactly one {wanted!r}"
    return matches[0]


def test_warmup_orders_prefetch_compile_warm_report_and_save() -> None:
    """The warm-up follows the outer compile and precedes report and save."""
    names = [
        str(step.get("name", "")) for step in steps(job(WARMUP_WORKFLOW, WARMUP_JOB))
    ]
    configure = _position(names, CONFIGURE_SCCACHE_STEP)
    prefetch = _position(names, PREFETCH_STEP)
    compile_index = _position(names, COMPILE_STEP)
    warm = _position(names, WARM_STEP)
    report = _position(names, REPORT_STEP)
    save = _position(names, SAVE_STEP)
    assert configure < prefetch < compile_index < warm < report < save, (
        "the warm-up must run after sccache setup and the outer compile, and "
        "before cache reporting and saving"
    )
    indexed = _named_steps()
    assert str(indexed[PREFETCH_STEP].get("run", "")).strip() == PREFETCH_RUN, (
        "the prefetch step must keep its locked dependency command"
    )
    assert str(indexed[WARM_STEP].get("run", "")).strip() == WARM_RUN, (
        "the warm-up step must invoke the repository Make target directly"
    )
    assert str(indexed[COMPILE_STEP].get("uses", "")).startswith(
        "leynos/shared-actions/.github/actions/generate-coverage@"
    ), "the outer compile remains the shared build-only coverage action"
    compile_inputs = indexed[COMPILE_STEP].get("with")
    assert isinstance(compile_inputs, dict), "the compile step must declare inputs"
    build_only = str(compile_inputs.get("build-only", "")).lower()
    assert build_only == "true", (
        "the warm-up job continues to compile without running tests"
    )


def test_warmup_guard_admits_only_main_pushes_on_linux() -> None:
    """The guard admits main push on Linux and rejects every other context."""
    step = _named_steps()[WARM_STEP]
    guard = str(step.get("if", ""))
    assert guard.strip(), "the warm-up step must carry an explicit guard"
    cases = [
        (("push", "refs/heads/main", "Linux"), True),
        (("pull_request", "refs/pull/1107/merge", "Linux"), False),
        (("push", "refs/heads/feature", "Linux"), False),
        (("workflow_dispatch", "refs/heads/main", "Linux"), False),
        (("push", "refs/heads/main", "Windows"), False),
        (("push", "refs/heads/main", "macOS"), False),
    ]
    for (event_name, ref, runner_os), expected in cases:
        context = {
            "github.event_name": event_name,
            "github.ref": ref,
            "runner.os": runner_os,
        }
        assert admits(guard, context) is expected, (
            f"warm-up guard {guard!r} must evaluate to {expected} for {context}"
        )


def test_only_coverage_warmup_can_invoke_warm_fixture_cache() -> None:
    """No pull-request, Windows or other job invokes the warm-up command."""
    callers = [
        (ref.workflow, ref.job, ref.name)
        for ref in iter_steps()
        if WARM_RUN in str(ref.step.get("run", ""))
        or "warm_fixture_cache.py" in str(ref.step.get("run", ""))
    ]
    assert callers == [(WARMUP_WORKFLOW, WARMUP_JOB, WARM_STEP)], (
        "only the guarded coverage-warmup step may invoke the fixture warm-up"
    )
    for ref in iter_steps():
        if ref.workflow == "ci.yml":
            run = str(ref.step.get("run", ""))
            assert WARM_RUN not in run, (
                f"pull-request workflow {ref} must not warm the cache"
            )
            assert "warm_fixture_cache.py" not in run, (
                f"pull-request workflow {ref} must not invoke the driver"
            )


def test_makefile_warm_target_invokes_repository_driver() -> None:
    """The Make target is phony and invokes the driver with an explicit root."""
    makefile = repository_file("Makefile")
    phony = [
        token
        for line in makefile.splitlines()
        if line.startswith(".PHONY:")
        for token in line.split(":", 1)[1].split()
    ]
    assert "warm-fixture-cache" in phony, "warm-fixture-cache must be declared phony"
    match = re.search(
        r"^warm-fixture-cache:[^\n]*\n(?:\t[^\n]*\n)+",
        makefile,
        flags=re.MULTILINE,
    )
    assert match is not None, "the Makefile must declare a warm-fixture-cache recipe"
    recipe = match.group(0)
    assert "$(PROJECT_PYTHON) scripts/warm_fixture_cache.py" in recipe, (
        "the target must run the repository Python driver"
    )
    assert '--repository-root "$(CURDIR)"' in recipe, (
        "the driver must receive the checkout root explicitly"
    )
