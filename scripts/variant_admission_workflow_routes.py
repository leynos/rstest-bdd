"""The variant-admission reader routes and the judgements each must satisfy.

The driver in ``check_variant_admission_workflow`` owns the runner and the
sequence; this module owns what each route must do before and after the
focused preparation. Split out so the driver stays inside the module line
budget and the route table reads as one policy: the assertion-only selections
and the whole-binary selections without the activation marker.
"""

import typing as typ

from variant_admission_workflow_judgements import (
    StepFailureError,
    expect_assertion_pass_without_commands,
    expect_preparation_commands,
    expect_refusal,
)
from variant_admission_workflow_records import find_record, record_files
from variant_admission_workflow_step import (
    ASSERTION_CASES,
    PREPARATION_CASE,
    default_nextest_argv,
    nextest_run_argv,
    pinned_build_env,
    plain_cargo_argv,
    preparation_argv,
    unfiltered_nextest_argv,
    unfiltered_plain_cargo_argv,
)

if typ.TYPE_CHECKING:
    import check_variant_admission_workflow as driver


class AssertionRoute(typ.NamedTuple):
    """One way a test run selects its cases.

    Attributes
    ----------
    note : str
        The progress line naming the step.
    argv : list[str]
        The command selecting the cases.
    uses_pinned_env : bool
        Whether the route bypasses the Makefile and needs the Makefile's
        effective build flags passed explicitly.
    """

    note: str
    argv: list[str]
    uses_pinned_env: bool


ASSERTION_ROUTES = (
    AssertionRoute(
        "step 6/14: nextest assertion-only must pass with zero commands",
        nextest_run_argv(),
        uses_pinned_env=False,
    ),
    AssertionRoute(
        "step 7/14: default nextest assertion-only must pass with zero commands",
        default_nextest_argv(),
        uses_pinned_env=True,
    ),
    AssertionRoute(
        "step 8/14: plain cargo assertion-only must pass with zero commands",
        plain_cargo_argv(),
        uses_pinned_env=True,
    ),
)

UNFILTERED_COLD_ROUTES = (
    AssertionRoute(
        "step 3/14: default nextest whole binary must refuse an empty tree",
        unfiltered_nextest_argv(),
        uses_pinned_env=True,
    ),
    AssertionRoute(
        "step 4/14: plain cargo whole binary must refuse an empty tree",
        unfiltered_plain_cargo_argv(),
        uses_pinned_env=True,
    ),
)

UNFILTERED_WARM_ROUTES = (
    AssertionRoute(
        "step 9/14: default nextest whole binary must pass warm",
        unfiltered_nextest_argv(),
        uses_pinned_env=True,
    ),
    AssertionRoute(
        "step 10/14: plain cargo whole binary must pass warm",
        unfiltered_plain_cargo_argv(),
        uses_pinned_env=True,
    ),
)


def _assert_no_reports(runner: driver.Runner, message: str) -> None:
    """Fail with *message* when the command boundary recorded any command."""
    if runner.reports():
        raise StepFailureError(message)


def require_empty_tree_refusals(runner: driver.Runner) -> None:
    """Require both assertion routes to refuse before any preparation."""
    runner.note("step 1/14: nextest assertion-only must refuse an empty tree")
    expect_refusal(runner.step(nextest_run_argv()))
    _assert_no_reports(
        runner,
        "an assertion-only nextest run must record zero fixture commands",
    )
    runner.note("step 2/14: plain cargo assertion-only must refuse an empty tree")
    expect_refusal(runner.step(plain_cargo_argv(), env_overrides=pinned_build_env()))
    _assert_no_reports(
        runner,
        "an assertion-only plain Cargo run must record zero fixture commands",
    )


def require_unfiltered_refusals(runner: driver.Runner) -> None:
    """Require whole-binary routes without the marker to refuse cold."""
    pinned = pinned_build_env()
    for route in UNFILTERED_COLD_ROUTES:
        runner.note(route.note)
        before = len(runner.reports())
        expect_refusal(runner.step(route.argv, env_overrides=pinned))
        if record_files(runner.target_dir):
            msg = (
                "an unfiltered cold run must not publish a variant-admission "
                "record; the preparation hook must be an inactive no-op"
            )
            raise StepFailureError(msg)
        if len(runner.reports()) != before:
            msg = (
                "an unfiltered cold run must record zero fixture commands; "
                "the preparation hook must be an inactive no-op"
            )
            raise StepFailureError(msg)


def require_preparation_runs_commands(runner: driver.Runner) -> int:
    """Run the focused preparation and return the report count it left."""
    runner.note("step 5/14: focused preparation must run the real fixture commands")
    before = len(runner.reports())
    return expect_preparation_commands(
        runner.step(preparation_argv()),
        target_dir=runner.target_dir,
        reports_before=before,
    )


def require_assertion_routes_pass(runner: driver.Runner, reports_before: int) -> None:
    """Require every assertion route to pass without fixture commands."""
    pinned = pinned_build_env()
    for route in ASSERTION_ROUTES:
        runner.note(route.note)
        env_overrides = pinned if route.uses_pinned_env else None
        expect_assertion_pass_without_commands(
            runner.step(route.argv, env_overrides=env_overrides),
            target_dir=runner.target_dir,
            reports_before=reports_before,
            expected_passes=ASSERTION_CASES,
        )


def require_unfiltered_warm_routes_pass(
    runner: driver.Runner, reports_before: int
) -> None:
    """Require whole-binary routes to pass warm without commands or rewrites."""
    record_bytes = find_record(runner.target_dir).read_bytes()
    pinned = pinned_build_env()
    for route in UNFILTERED_WARM_ROUTES:
        runner.note(route.note)
        expect_assertion_pass_without_commands(
            runner.step(route.argv, env_overrides=pinned),
            target_dir=runner.target_dir,
            reports_before=reports_before,
            expected_passes=(*ASSERTION_CASES, PREPARATION_CASE),
        )
        if find_record(runner.target_dir).read_bytes() != record_bytes:
            msg = (
                "an unfiltered warm run must leave the published record bytes "
                "unchanged; the preparation hook must be an inactive no-op"
            )
            raise StepFailureError(msg)


def require_second_preparation_reuses(runner: driver.Runner) -> None:
    """Require a repeat preparation to reuse the record without commands."""
    runner.note("step 11/14: a second preparation must reuse the record")
    before = len(runner.reports())
    expect_assertion_pass_without_commands(
        runner.step(preparation_argv()),
        target_dir=runner.target_dir,
        reports_before=before,
    )
