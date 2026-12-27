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
    assert_reported,
    job_steps_with,
    lane_step,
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
    assert_reported(script, "does not carry")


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
    assert_reported(script, expected)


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
    assert_reported(script, "must select exactly the package")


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
    assert_reported("\n".join(lines), "prepare the fixtures before")


def test_a_missing_errexit_declaration_is_refused() -> None:
    """Without errexit a failed probe does not stop the step."""
    script = VALID_SCRIPT.replace("set -euo pipefail\n", "")
    assert_reported(script, "must declare 'set -euo pipefail'")


@pytest.mark.parametrize(
    "disabler",
    ["set +e", "set +eu", "set +o errexit", "set +o pipefail"],
)
def test_disabling_shell_options_is_refused(disabler: str) -> None:
    """A later ``set +e`` or ``set +o`` would make the probes advisory."""
    script = VALID_SCRIPT.replace(
        "set -euo pipefail\n",
        f"set -euo pipefail\n{disabler}\n",
    )
    assert_reported(script, "must not disable")


def test_a_suite_test_filter_is_refused() -> None:
    """A positional filter would run a subset while looking like the suite."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} runner_cancel\n")
    assert_reported(script, "must not pass a test filter")


@pytest.mark.parametrize("flag", ["--features diagnostics", "-Fdiagnostics"])
def test_explicit_feature_selection_is_refused(flag: str) -> None:
    """A feature list would re-enable the feature the lane varies."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} {flag}\n")
    assert_reported(script, "carries")


def test_a_sibling_package_selection_is_refused() -> None:
    """A package whose name contains the runtime's is not the runtime."""
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd",
        "cargo test -p rstest-bdd-macros",
    )
    assert_reported(script, "must select exactly the package")


def test_a_no_run_command_is_refused() -> None:
    """Compiling without running would make the leg prove nothing."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} --no-run\n")
    assert_reported(script, "carries '--no-run'")


@pytest.mark.parametrize("flag", ["--help", "-h"])
def test_a_help_option_is_refused(flag: str) -> None:
    """Help output would replace the test run the leg exists to perform."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} {flag}\n")
    assert_reported(script, "cancels the leg")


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


@pytest.mark.parametrize(
    ("workflow", "job", "name"),
    [
        (CI_WORKFLOW, BUILD_TEST_JOB, FEATURE_OFF_STEP),
        (
            "prepared-fixture-workflow.yml",
            "stable-cases",
            "Test the stable-only cases",
        ),
    ],
    ids=["feature-off", "stable-cases"],
)
def test_the_runner_exemption_covers_only_the_named_lane(
    workflow: str, job: str, name: str
) -> None:
    """A direct runner is permitted in its own job and nowhere else.

    Each exemption is matched by workflow, job, and name. The same name in
    another job, another workflow, or with a longer name must not inherit it,
    or the placement contract would stop seeing a genuine duplicate.
    """
    references = [
        StepRef(workflow, job, lane_step(name=name)),
        StepRef(workflow, "msrv", lane_step(name=name)),
        StepRef("coverage-main.yml", job, lane_step(name=name)),
        StepRef(workflow, job, lane_step(name=f"{name} rerun")),
        StepRef(workflow, job, {"name": "Lint", "run": "make lint"}),
    ]
    unexpected = unexpected_direct_workspace_test_steps(references)
    assert len(unexpected) == 3, (
        "only the named step in its own job may be exempt; expected "
        f"three offenders, got {unexpected}"
    )
    assert str(references[0]) not in unexpected, (
        "the named step in its own job must be permitted"
    )
