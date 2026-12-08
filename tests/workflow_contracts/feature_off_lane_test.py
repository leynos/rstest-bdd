"""Contracts for the blocking ``--no-default-features`` lane.

``diagnostics`` is a default feature of ``rstest-bdd``, and every other test
execution in ``ci.yml`` enables it: the Linux coverage step passes
``--all-features``, and both Windows steps name ``rstest-bdd/diagnostics`` in
the action's feature list. Without a leg that selects the crate with no default
features, the feature is default-on in name only: no required check would
notice if the crate stopped building or testing without it.

The lane is located by its step name, not by the flag it asserts, so a step
that keeps its place and loses ``--no-default-features`` is still found and
then fails. The negative tests below drive that boundary over synthetic steps,
because the repository's own workflow contains only the correct shape and a
detector that matched nothing would otherwise pass silently.

Run via ``make test-workflow-contracts``.
"""

import typing as typ

import pytest
from feature_off_commands import feature_off_command_violations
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
from workflow_support import steps

#: The lane's script, in the shape the contracts require. Each negative test
#: changes one part of it, so a failure names the property rather than a
#: coincidence of the whole text.
VALID_SCRIPT = """\
set -euo pipefail
with_default="$(
  cargo tree -p rstest-bdd --depth 0 --format '{f}'
)"
grep -qF 'diagnostics' <<<"$with_default"
without_default="$(
  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
)"
if grep -qF 'diagnostics' <<<"$without_default"; then
  exit 1
fi
cargo test -p rstest-bdd --all-targets --no-default-features \\
  nested_fixture_preparation
cargo test -p rstest-bdd --all-targets --no-default-features
"""
VALID_GUARD = "${{ runner.os == 'Linux' && github.event_name == 'pull_request' }}"


def _lane_step(guard: str = VALID_GUARD, **overrides: object) -> dict[str, object]:
    """Return a synthetic feature-off step with *overrides* applied."""
    return {
        "name": FEATURE_OFF_STEP,
        "if": guard,
        "run": VALID_SCRIPT,
        "timeout-minutes": 90,
        **overrides,
    }


def _job_steps_with(
    *steps_: dict[str, object],
) -> list[dict[str, object]]:
    """Return a synthetic job step list with a leading unrelated step."""
    return [{"name": "Checkout", "uses": "actions/checkout@abc"}, *steps_]


def _violations_for(script: str) -> list[str]:
    """Return the script violations for a synthetic step carrying *script*."""
    return feature_off_command_violations(
        feature_off_step(_job_steps_with(_lane_step(run=script)))
    )


def test_the_job_declares_exactly_one_feature_off_step(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The required Linux check must carry the lane exactly once.

    ``feature_off_step`` raises for a missing or duplicated name, so this test
    also pins that the detector's positive case is reachable.
    """
    located = feature_off_step(steps(build_test_job))
    assert located.get("name") == FEATURE_OFF_STEP, (
        f"the located step is {located.get('name')!r}, not {FEATURE_OFF_STEP!r}"
    )


def test_the_lane_builds_and_tests_the_crate_without_default_features(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The script must select the one package and graph the lane exists for."""
    violations = feature_off_command_violations(feature_off_step(steps(build_test_job)))
    assert not violations, (
        "the feature-off lane's script does not test the intended feature "
        f"graph: {violations}"
    )


def test_the_lane_runs_on_linux_pull_requests_only(
    build_test_job: dict[str, typ.Any],
) -> None:
    """The lane belongs to the required merge-gate check and no other lane."""
    violations = guard_violations(feature_off_step(steps(build_test_job)))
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
    lane = feature_off_step(steps(build_test_job))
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
    lane = feature_off_step(steps(build_test_job))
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


def test_a_missing_lane_is_refused() -> None:
    """A detector that found nothing must say so, not return quietly."""
    with pytest.raises(MissingFeatureOffStepError):
        feature_off_step(_job_steps_with({"name": "Checkout"}))


def test_a_duplicate_lane_is_refused() -> None:
    """Two lanes would leave the exemption covering both."""
    with pytest.raises(DuplicateFeatureOffStepError):
        feature_off_step(_job_steps_with(_lane_step(), _lane_step()))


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
    located = feature_off_step(_job_steps_with(_lane_step(run=script)))
    assert located.get("name") == FEATURE_OFF_STEP, (
        "the step that lost the flag must still be located by name"
    )
    violations = feature_off_command_violations(located)
    assert any("does not carry" in violation for violation in violations), (
        f"losing --no-default-features must be a violation, got {violations}"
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
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd --all-targets --no-default-features",
        f"cargo test -p rstest-bdd --all-targets --no-default-features {replacement}",
    )
    violations = _violations_for(script)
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
    violations = _violations_for(script)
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
    violations = _violations_for("\n".join(lines))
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
    violations = _violations_for("\n".join(lines))
    assert any(
        "must probe the feature graph" in violation for violation in violations
    ), f"a missing positive probe must be reported, got {violations}"


def test_a_probe_without_the_marker_assertion_is_refused() -> None:
    """A probe that never greps the marker proves nothing either."""
    script = "\n".join(
        line for line in VALID_SCRIPT.splitlines() if "grep -qF" not in line
    )
    violations = _violations_for(script)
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
    violations = _violations_for("\n".join(lines))
    assert any("must reject" in violation for violation in violations), (
        f"a missing negative assertion must be reported, got {violations}"
    )


def test_a_suite_test_filter_is_refused() -> None:
    """A positional filter would run a subset while looking like the suite."""
    suite = "cargo test -p rstest-bdd --all-targets --no-default-features"
    script = VALID_SCRIPT.replace(f"{suite}\n", f"{suite} runner_cancel\n")
    violations = _violations_for(script)
    assert any(
        "must not pass a test filter" in violation for violation in violations
    ), f"a suite filter must be reported, got {violations}"


@pytest.mark.parametrize("flag", ["--features diagnostics", "-Fdiagnostics"])
def test_explicit_feature_selection_is_refused(flag: str) -> None:
    """A feature list would re-enable the feature the lane varies."""
    suite = "cargo test -p rstest-bdd --all-targets --no-default-features"
    script = VALID_SCRIPT.replace(f"{suite}\n", f"{suite} {flag}\n")
    violations = _violations_for(script)
    assert any("carries" in violation for violation in violations), (
        f"explicit feature selection must be reported, got {violations}"
    )


def test_a_sibling_package_selection_is_refused() -> None:
    """A package whose name contains the runtime's is not the runtime."""
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd",
        "cargo test -p rstest-bdd-macros",
    )
    violations = _violations_for(script)
    assert any(
        "must select exactly the package" in violation for violation in violations
    ), f"a sibling package must be reported, got {violations}"


def test_a_no_run_command_is_refused() -> None:
    """Compiling without running would make the leg prove nothing."""
    suite = "cargo test -p rstest-bdd --all-targets --no-default-features"
    script = VALID_SCRIPT.replace(f"{suite}\n", f"{suite} --no-run\n")
    violations = _violations_for(script)
    assert any("carries '--no-run'" in violation for violation in violations), (
        f"--no-run must be reported, got {violations}"
    )


def test_a_positive_assertion_that_cannot_fail_is_refused() -> None:
    """``|| true`` suppresses the failure the positive probe depends on."""
    script = VALID_SCRIPT.replace(
        "grep -qF 'diagnostics' <<<\"$with_default\"",
        "grep -qF 'diagnostics' <<<\"$with_default\" || true",
    )
    violations = _violations_for(script)
    assert any("fail the step" in violation for violation in violations), (
        f"an assertion that cannot fail must be reported, got {violations}"
    )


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
    violations = guard_violations(_lane_step(guard))
    assert violations, f"the guard {guard!r} must be reported, got no violations"


def test_the_guard_is_order_insensitive() -> None:
    """The behavioural reader accepts the same conjunction in another order."""
    reordered = "${{ github.event_name == 'pull_request' && runner.os == 'Linux' }}"
    assert not guard_violations(_lane_step(reordered)), (
        "a reordered but equivalent guard must still be accepted"
    )


def test_the_runner_exemption_covers_only_the_named_lane() -> None:
    """A direct runner is permitted in one job and nowhere else.

    The exemption is matched by workflow, job, and name. The same name in
    another job, another workflow, or with a longer name must not inherit it,
    or the placement contract would stop seeing a genuine duplicate.
    """
    references = [
        StepRef(CI_WORKFLOW, BUILD_TEST_JOB, _lane_step()),
        StepRef(CI_WORKFLOW, "msrv", _lane_step()),
        StepRef("coverage-main.yml", BUILD_TEST_JOB, _lane_step()),
        StepRef(
            CI_WORKFLOW,
            BUILD_TEST_JOB,
            _lane_step(name=f"{FEATURE_OFF_STEP} rerun"),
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
