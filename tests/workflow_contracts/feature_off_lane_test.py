"""Contracts over the real blocking ``--no-default-features`` lane.

``diagnostics`` is a default feature of ``rstest-bdd``, and every other test
execution in ``ci.yml`` enables it: the Linux coverage step passes
``--all-features``, and both Windows steps name ``rstest-bdd/diagnostics`` in
the action's feature list. Without a leg that selects the crate with no default
features, the feature is default-on in name only: no required check would
notice if the crate stopped building or testing without it.

These contracts read the repository's own workflow. The synthetic negative
cases that prove the detectors can fail live in
``feature_off_lane_negative_test``, so the workflow's single correct instance
cannot make a broken detector look green.

Run via ``make test-workflow-contracts``.
"""

import typing as typ

from feature_off_commands import feature_off_command_violations
from feature_off_lane import (
    BUILD_TEST_JOB,
    FEATURE_OFF_STEP,
    feature_off_step,
    guard_violations,
)
from workflow_support import steps


def _lane(build_test_job: dict[str, typ.Any]) -> dict[str, object]:
    """Return the step the workflow must declare exactly once."""
    return feature_off_step(steps(build_test_job))


def test_the_job_declares_exactly_one_feature_off_step(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The required Linux check must carry the lane exactly once.

    ``feature_off_step`` raises for a missing or duplicated name, so this test
    also pins that the detector's positive case is reachable.
    """
    located = _lane(build_test_job)
    assert located.get("name") == FEATURE_OFF_STEP, (
        f"the located step is {located.get('name')!r}, not {FEATURE_OFF_STEP!r}"
    )


def test_the_lane_builds_and_tests_the_crate_without_default_features(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The script must select the one package and graph the lane exists for."""
    violations = feature_off_command_violations(_lane(build_test_job))
    assert not violations, (
        "the feature-off lane's script does not test the intended feature "
        f"graph: {violations}"
    )


def test_the_lane_runs_on_linux_pull_requests_only(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The lane belongs to the required merge-gate check and no other lane."""
    violations = guard_violations(_lane(build_test_job))
    assert not violations, (
        f"the feature-off lane's guard does not reach the right context: {violations}"
    )


def test_the_lane_can_fail_the_pull_request(
    build_test_job: dict[str, typ.Any],
) -> None:
    """A step that cannot fail the job gates nothing.

    ``continue-on-error`` turns a failing run into a warning. A ``uses`` step
    would also put the assertion in an action nobody in this repository can
    read, so the lane is required to be a script.
    """
    lane = _lane(build_test_job)
    assert not lane.get("continue-on-error"), (
        "the feature-off lane must fail the build; continue-on-error makes it "
        "a warning nobody reads"
    )
    assert "uses" not in lane, (
        f"the lane must run its own script, not delegate to {lane.get('uses')!r}"
    )


def test_the_lane_is_bounded_inside_the_job_ceiling(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The lane's budget must be explicit and sit inside the job's.

    The guide's timeout arithmetic treats the job ceiling as the outermost
    tier. A step with no budget of its own would inherit the whole ceiling,
    and a step budget at or above it would make the job timer fire first and
    discard the log that explains the overrun.
    """
    lane = _lane(build_test_job)
    step_minutes = lane.get("timeout-minutes")
    job_minutes = build_test_job.get("timeout-minutes")
    assert isinstance(step_minutes, int), (
        f"the feature-off lane must declare timeout-minutes, got {step_minutes!r}"
    )
    assert isinstance(job_minutes, int), (
        f"the {BUILD_TEST_JOB} job must declare timeout-minutes, got {job_minutes!r}"
    )
    assert step_minutes < job_minutes, (
        f"the lane's {step_minutes} minute budget is not inside the job's "
        f"{job_minutes} minute ceiling"
    )
