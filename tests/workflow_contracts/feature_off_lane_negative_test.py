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
from feature_off_probes import probe_violations
from workflow_queries import StepRef

SUITE = "cargo test -p rstest-bdd --all-targets --no-default-features"
POSITIVE = "grep -qF 'diagnostics' <<<\"$with_default\""
PROBE_MISSING = "must probe the feature graph"


def _without_block(script: str, start_prefix: str, end_marker: str) -> str:
    """Return *script* with the block from *start_prefix* through *end_marker*.

    Parameters
    ----------
    script : str
        The lane's ``run`` script.
    start_prefix : str
        The prefix of the block's first line.
    end_marker : str
        The block's closing line.

    Returns
    -------
    str
        The script with that block removed.
    """
    lines = script.splitlines()
    start = next(
        index for index, line in enumerate(lines) if line.startswith(start_prefix)
    )
    end = next(
        index for index in range(start, len(lines)) if lines[index] == end_marker
    )
    del lines[start : end + 1]
    return "\n".join(lines)


def _assert_reported(script: str, marker: str) -> None:
    """Assert that the command contract reports *marker* for *script*.

    Parameters
    ----------
    script : str
        The lane's ``run`` script.
    marker : str
        The substring the expected violation must contain.
    """
    violations = violations_for(script)
    assert any(marker in violation for violation in violations), (
        f"{marker!r} must be reported, got {violations}"
    )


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
    _assert_reported(script, "does not carry")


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
    _assert_reported(script, expected)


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
    _assert_reported(script, "must select exactly the package")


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
    _assert_reported("\n".join(lines), "prepare the fixtures before")


def test_a_missing_feature_graph_probe_is_refused() -> None:
    """The lane must prove the marker is visible before it asserts absence."""
    script = _without_block(VALID_SCRIPT, "with_default=", ')"')
    _assert_reported(script, PROBE_MISSING)


def test_a_probe_without_the_marker_assertion_is_refused() -> None:
    """A probe that never greps the marker proves nothing either."""
    script = "\n".join(
        line for line in VALID_SCRIPT.splitlines() if "grep -qF" not in line
    )
    _assert_reported(script, "must assert")


def test_a_missing_negative_graph_assertion_is_refused() -> None:
    """The positive grep must not stand in for the rejecting branch."""
    script = _without_block(VALID_SCRIPT, "if grep", "fi")
    _assert_reported(script, "must reject")


def test_a_suite_test_filter_is_refused() -> None:
    """A positional filter would run a subset while looking like the suite."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} runner_cancel\n")
    _assert_reported(script, "must not pass a test filter")


@pytest.mark.parametrize("flag", ["--features diagnostics", "-Fdiagnostics"])
def test_explicit_feature_selection_is_refused(flag: str) -> None:
    """A feature list would re-enable the feature the lane varies."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} {flag}\n")
    _assert_reported(script, "carries")


def test_a_sibling_package_selection_is_refused() -> None:
    """A package whose name contains the runtime's is not the runtime."""
    script = VALID_SCRIPT.replace(
        "cargo test -p rstest-bdd",
        "cargo test -p rstest-bdd-macros",
    )
    _assert_reported(script, "must select exactly the package")


def test_a_no_run_command_is_refused() -> None:
    """Compiling without running would make the leg prove nothing."""
    script = VALID_SCRIPT.replace(f"{SUITE}\n", f"{SUITE} --no-run\n")
    _assert_reported(script, "carries '--no-run'")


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
    _assert_reported(script, "fail the step")


def test_a_positive_assertion_with_an_and_list_is_refused() -> None:
    """``set -e`` does not stop on the left-hand side of an ``&&`` list."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} && echo marker-present")
    _assert_reported(script, "fail the step")


@pytest.mark.parametrize(
    "handler",
    ["|| false || true", "|| { false || true; }"],
    ids=["direct", "block"],
)
def test_a_compound_probe_handler_is_refused(handler: str) -> None:
    """A compound handler can succeed even when it names a failing command."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    _assert_reported(script, "fail the step")


def test_a_nested_positive_handler_is_refused() -> None:
    """A nested condition can make the apparent exit unreachable."""
    handler = """|| {
  if false; then
    exit 1
  fi
}"""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    _assert_reported(script, "fail the step")


def test_a_nested_negative_assertion_is_refused() -> None:
    """The rejecting branch must not hide its exit behind a nested condition."""
    script = VALID_SCRIPT.replace(
        "  exit 1\nfi",
        "  if false; then\n    exit 1\n  fi\nfi",
    )
    _assert_reported(script, "must reject")


def test_an_exit_status_that_reduces_to_zero_is_refused() -> None:
    """Bash reduces exit 256 modulo 256, so the handler succeeds."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} || exit 256")
    _assert_reported(script, "fail the step")


def test_a_quoted_diagnostic_does_not_count_as_control_flow() -> None:
    """A quoted ``for`` is message text, not shell control flow."""
    handler = """|| {
  echo 'checking for diagnostics' >&2
  exit 1
}"""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    violations = probe_violations(lane_step(run=script))
    assert not any("fail the step" in violation for violation in violations), (
        f"a quoted diagnostic must not reject the handler, got {violations}"
    )


def test_a_quoted_semicolon_is_not_a_command() -> None:
    """A semicolon inside a message must not expose a fake exit command."""
    handler = "|| { echo 'missing diagnostics; exit 1;'; }"
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    _assert_reported(script, "fail the step")


def test_a_bare_exit_in_the_negative_branch_is_refused() -> None:
    """A bare exit inherits grep's success when the marker is present."""
    script = VALID_SCRIPT.replace("  exit 1", "  exit")
    _assert_reported(script, "must reject")


def test_an_inverted_negative_assertion_is_refused() -> None:
    """``-v`` swaps the meaning while every expected substring remains."""
    script = VALID_SCRIPT.replace("if grep -qF", "if grep -vqF")
    _assert_reported(script, "must not invert")


def test_an_inverted_positive_assertion_is_refused() -> None:
    """The positive probe must not invert its match either."""
    script = VALID_SCRIPT.replace(
        POSITIVE, "grep -vqF 'diagnostics' <<<\"$with_default\""
    )
    _assert_reported(script, "must not invert")


def test_a_reassigned_probe_output_is_refused() -> None:
    """A later empty assignment would make the assertion read nothing."""
    script = VALID_SCRIPT.replace(
        "if grep -qF",
        'without_default=""\nif grep -qF',
    )
    _assert_reported(script, PROBE_MISSING)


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
    _assert_reported(script, PROBE_MISSING)


def test_a_commented_out_probe_is_refused() -> None:
    """A commented command leaves the substitution empty, not populated."""
    script = VALID_SCRIPT.replace(
        "  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
        "  # cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
    )
    _assert_reported(script, PROBE_MISSING)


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
