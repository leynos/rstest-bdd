"""Negative contracts for the blocking ``--no-default-features`` lane.

The repository's workflow contains one correct instance of the lane, so a
detector that matched nothing would pass the positive contracts silently.
Each test here changes one property of the synthetic fixtures in
:mod:`feature_off_fixtures` and requires the corresponding detector to
report it.

The lane is located by its step name, not by the flag it asserts, so a step
that keeps its place and loses ``--no-default-features`` is still found and
then fails. That separation is what the flag-lost, filtered, widened, and
detached-probe cases pin.

Run via ``make test-workflow-contracts``.
"""

import pytest
from feature_off_fixtures import (
    VALID_SCRIPT,
    job_steps_with,
    lane_step,
    violations_for,
)
from feature_off_lane import (
    BUILD_TEST_JOB,
    CI_WORKFLOW,
    FEATURE_OFF_STEP,
    DuplicateFeatureOffStepError,
    MissingFeatureOffStepError,
    feature_off_step,
    guard_violations,
    unexpected_direct_workspace_test_steps,
)
from workflow_queries import StepRef

SUITE = "cargo test -p rstest-bdd --all-targets --no-default-features"
POSITIVE = "grep -qF 'diagnostics' <<<\"$with_default\""


def test_a_missing_lane_is_refused() -> None:
    """A detector that found nothing must say so, not return quietly."""
    with pytest.raises(MissingFeatureOffStepError):
        feature_off_step(job_steps_with({"name": "Checkout"}))


def test_a_duplicate_lane_is_refused() -> None:
    """Two lanes would leave the exemption covering both."""
    with pytest.raises(DuplicateFeatureOffStepError):
        feature_off_step(job_steps_with(lane_step(), lane_step()))


def test_a_lane_that_lost_the_feature_flag_is_still_found_and_refused() -> None:
    """The flag is asserted, not used as the filter that finds the step.

    This is the regression the D4 Makefile contract records: filtering on
    ``--no-default-features`` makes a branch that lost it invisible, and the
    surviving branch satisfies every assertion.
    """
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd --all-targets --no-default-features",
        "cargo test -p rstest-bdd --all-targets",
    )
    located = feature_off_step(job_steps_with(lane_step(run=script)))
    assert located.get("name") == FEATURE_OFF_STEP, (
        "the step that lost the flag must still be located by name"
    )
    assert any("does not carry" in violation for violation in violations_for(script)), (
        "losing --no-default-features must be a violation"
    )


@pytest.mark.parametrize(
    ("replacement", "expected"),
    [
        ("--all-features", "carries '--all-features'"),
        ("--workspace", "carries '--workspace'"),
    ],
)
def test_a_widening_flag_is_refused(replacement: str, expected: str) -> None:
    """A widening flag must be reported.

    A later ``--all-features`` cancels the leg, and ``--workspace`` drags the
    other members' default-feature edges back in.
    """
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} {replacement}\n")
    violations = violations_for(script)
    assert any(expected in violation for violation in violations), (
        f"{replacement} must be reported as a violation, got {violations}"
    )


def test_a_workspace_selection_is_refused() -> None:
    """The package selection is load-bearing, not cosmetic.

    ``cargo tree --workspace --no-default-features`` still shows
    ``diagnostics`` because the other members depend on ``rstest-bdd`` with
    its defaults, so a lane that selected the workspace could be green while
    testing the same graph as every other lane.
    """
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd",
        "cargo test --workspace",
    )
    violations = violations_for(script)
    assert any(
        "must select exactly the package" in violation for violation in violations
    ), f"a workspace selection must be reported, got {violations}"


def test_the_preparation_must_come_before_the_suite() -> None:
    """A cold preparation inside the timed pass is the fault the target avoids."""
    lines = VALID_SCRIPT.splitlines()
    start = next(
        index
        for index, line in enumerate(lines)
        if line.startswith("cargo test") and line.endswith("\\")
    )
    preparation = lines[start : start + 2]
    del lines[start : start + 2]
    lines.extend(preparation)
    violations = violations_for("\n".join(lines))
    assert any(
        "prepare the fixtures before" in violation for violation in violations
    ), f"a preparation after the suite must be reported, got {violations}"


def test_a_missing_feature_graph_probe_is_refused() -> None:
    """The lane must prove the marker is visible before it asserts absence."""
    lines = VALID_SCRIPT.splitlines()
    start = next(
        index for index, line in enumerate(lines) if line.startswith("with_default=")
    )
    end = next(index for index in range(start, len(lines)) if lines[index] == ')"')
    del lines[start : end + 1]
    violations = violations_for("\n".join(lines))
    assert any(
        "must probe the feature graph" in violation for violation in violations
    ), f"a missing positive probe must be reported, got {violations}"


def test_a_probe_without_the_marker_assertion_is_refused() -> None:
    """A probe that never greps the marker proves nothing either."""
    script = "\n".join(
        line for line in VALID_SCRIPT.splitlines() if "grep -qF" not in line
    )
    violations = violations_for(script)
    assert any("must assert" in violation for violation in violations), (
        f"a probe without the marker assertion must be reported, got {violations}"
    )


def test_a_missing_negative_graph_assertion_is_refused() -> None:
    """The positive grep must not stand in for the rejecting branch."""
    lines = VALID_SCRIPT.splitlines()
    start = next(
        index for index, line in enumerate(lines) if line.startswith("if grep")
    )
    end = next(index for index in range(start, len(lines)) if lines[index] == "fi")
    del lines[start : end + 1]
    violations = violations_for("\n".join(lines))
    assert any("must reject" in violation for violation in violations), (
        f"a missing negative assertion must be reported, got {violations}"
    )


def test_a_suite_test_filter_is_refused() -> None:
    """A positional filter would run a subset while looking like the suite."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} runner_cancel\n")
    violations = violations_for(script)
    assert any(
        "must not pass a test filter" in violation for violation in violations
    ), f"a suite filter must be reported, got {violations}"


@pytest.mark.parametrize("flag", ["--features diagnostics", "-Fdiagnostics"])
def test_explicit_feature_selection_is_refused(flag: str) -> None:
    """A feature list would re-enable the feature the lane varies."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} {flag}\n")
    violations = violations_for(script)
    assert any("carries" in violation for violation in violations), (
        f"explicit feature selection must be reported, got {violations}"
    )


def test_a_sibling_package_selection_is_refused() -> None:
    """A package whose name contains the runtime's is not the runtime."""
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd",
        "cargo test -p rstest-bdd-macros",
    )
    violations = violations_for(script)
    assert any(
        "must select exactly the package" in violation for violation in violations
    ), f"a sibling package must be reported, got {violations}"


def test_a_no_run_command_is_refused() -> None:
    """Compiling without running would make the leg prove nothing."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} --no-run\n")
    violations = violations_for(script)
    assert any("carries '--no-run'" in violation for violation in violations), (
        f"--no-run must be reported, got {violations}"
    )


@pytest.mark.parametrize(
    "handler",
    [
        "|| true",
        "|| exit 0",
        "|| {\n  exit 0\n}",
    ],
    ids=["true", "direct-exit-zero", "block-exit-zero"],
)
def test_a_positive_assertion_that_cannot_fail_is_refused(handler: str) -> None:
    """A handler that succeeds turns a missing marker into success."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    violations = violations_for(script)
    assert any("fail the step" in violation for violation in violations), (
        f"an assertion that cannot fail must be reported, got {violations}"
    )


def test_a_positive_assertion_with_an_and_list_is_refused() -> None:
    """``set -e`` does not stop on the left-hand side of an ``&&`` list."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} && echo marker-present")
    violations = violations_for(script)
    assert any("fail the step" in violation for violation in violations), (
        f"an AND-list assertion must be reported, got {violations}"
    )


def test_a_bare_exit_in_the_negative_branch_is_refused() -> None:
    """A bare exit inherits grep's success when the marker is present."""
    script = VALID_SCRIPT.replace("  exit 1", "  exit")
    violations = violations_for(script)
    assert any("must reject" in violation for violation in violations), (
        f"a bare exit must be reported, got {violations}"
    )


def test_an_inverted_negative_assertion_is_refused() -> None:
    """``-v`` swaps the meaning while every expected substring remains."""
    script = VALID_SCRIPT.replace("if grep -qF", "if grep -vqF")
    violations = violations_for(script)
    assert any("must not invert" in violation for violation in violations), (
        f"an inverted negative assertion must be reported, got {violations}"
    )


def test_an_inverted_positive_assertion_is_refused() -> None:
    """The positive probe must not invert its match either."""
    script = VALID_SCRIPT.replace(
        POSITIVE, "grep -vqF 'diagnostics' <<<\"$with_default\""
    )
    violations = violations_for(script)
    assert any("must not invert" in violation for violation in violations), (
        f"an inverted positive assertion must be reported, got {violations}"
    )


def test_a_reassigned_probe_output_is_refused() -> None:
    """A later empty assignment would make the assertion read nothing."""
    script = VALID_SCRIPT.replace(
        "if grep -qF",
        'without_default=""\nif grep -qF',
    )
    violations = violations_for(script)
    assert any(
        "must probe the feature graph" in violation for violation in violations
    ), f"a reassigned probe output must be reported, got {violations}"


def test_a_detached_probe_is_refused() -> None:
    """The probe must be inside the substitution that binds the variable."""
    script = VALID_SCRIPT.replace(
        """without_default="$(
  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
)"
""",
        """without_default=""
cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
""",
    )
    violations = violations_for(script)
    assert any(
        "must probe the feature graph" in violation for violation in violations
    ), f"a detached probe must be reported, got {violations}"


def test_a_commented_out_probe_is_refused() -> None:
    """A commented command leaves the substitution empty, not populated."""
    script = VALID_SCRIPT.replace(
        "  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
        "  # cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
    )
    violations = violations_for(script)
    assert any(
        "must probe the feature graph" in violation for violation in violations
    ), f"a commented-out probe must be reported, got {violations}"


@pytest.mark.parametrize(
    "guard",
    [
        "github.event_name == 'push'",
        "runner.os == 'Windows' && github.event_name == 'pull_request'",
        "runner.os == 'Linux'",
        "",
    ],
    ids=["push-only", "windows", "no-event-clause", "no-guard"],
)
def test_a_guard_that_does_not_select_the_lane_is_refused(guard: str) -> None:
    """The guard is judged by what it admits, not by containing a substring."""
    violations = guard_violations(lane_step(guard))
    assert violations, f"the guard {guard!r} must be reported, got no violations"


def test_the_guard_is_order_insensitive() -> None:
    """The behavioural reader accepts the same conjunction in another order."""
    reordered = "${{ github.event_name == 'pull_request' && runner.os == 'Linux' }}"
    assert not guard_violations(lane_step(reordered)), (
        "a reordered but equivalent guard must still be accepted"
    )


def test_the_runner_exemption_covers_only_the_named_lane() -> None:
    """A direct runner is permitted in one job and nowhere else.

    The exemption is matched by workflow, job, and name. The same name in
    another job, another workflow, or with a longer name must not inherit it,
    or the placement contract would stop seeing a genuine duplicate.
    """
    references = [
        StepRef(CI_WORKFLOW, BUILD_TEST_JOB, lane_step()),
        StepRef(CI_WORKFLOW, "msrv", lane_step()),
        StepRef("coverage-main.yml", BUILD_TEST_JOB, lane_step()),
        StepRef(
            CI_WORKFLOW,
            BUILD_TEST_JOB,
            lane_step(name=f"{FEATURE_OFF_STEP} rerun"),
        ),
        StepRef(
            CI_WORKFLOW,
            BUILD_TEST_JOB,
            {"name": "Lint", "run": "make lint"},
        ),
    ]
    unexpected = unexpected_direct_workspace_test_steps(references)
    assert len(unexpected) == 3, (
        "only the named lane in the build-test job may be exempt; expected "
        f"three offenders, got {unexpected}"
    )
    assert str(references[0]) not in unexpected, (
        "the named lane in its own job must be permitted"
    )
