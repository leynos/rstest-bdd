"""Locate the blocking ``--no-default-features`` lane and judge its guard.

``diagnostics`` is a default feature of ``rstest-bdd``. Every other test
execution in ``ci.yml`` enables it, either through ``--all-features`` (the
Linux coverage step) or by naming ``rstest-bdd/diagnostics`` in the coverage
action's ``features`` list (both Windows steps), so without this lane the
feature is never built off by a gate that can red a pull request.

The lane is located by its step name, never by the flags it is meant to
carry. The lesson of
``scripts/tests/test_d4_feature_off_leg_contract.py`` applies here too: a
filter on ``--no-default-features`` would stop finding a step that lost the
flag, and the surviving evidence would satisfy the contract. The command
contract in :mod:`feature_off_commands` then asserts the flag of every
command the located step declares, so losing it is a failure rather than an
omission.

This module also answers the placement question that
:mod:`runner_placement_test` used to answer with a blanket prohibition. The
coverage action remains the only all-features workspace execution; the one
permitted direct runner is this crate-level leg.

See Also
--------
feature_off_commands : The command-shape contracts consumed alongside this lane.
feature_off_probes : The feature-graph probe assertions used by the commands.
feature_off_lane_test : The contracts that drive these helpers.
runner_placement_test : The placement contract that consumes the exemption.
"""

import typing as typ

from cache_step_support import runs_workspace_tests
from guard_conditions import (
    UnknownContextError,
    UnsupportedGuardError,
    admits,
)
from workflow_queries import StepRef, iter_steps

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: The workflow and job that must carry the lane.
CI_WORKFLOW = "ci.yml"
BUILD_TEST_JOB = "build-test"
#: The step name is the identity of the lane. Every assertion about its
#: script starts from this name, so a renamed step fails the contract instead
#: of quietly moving outside it.
FEATURE_OFF_STEP = "Test without default features (Linux)"

#: Guards that would silently weaken the lane if the condition were wrong.
_LINUX_PULL_REQUEST = {"runner.os": "Linux", "github.event_name": "pull_request"}
_WINDOWS_PULL_REQUEST = {"runner.os": "Windows", "github.event_name": "pull_request"}
_LINUX_PUSH = {"runner.os": "Linux", "github.event_name": "push"}


class MissingFeatureOffStepError(AssertionError):
    """The job declares no step with the feature-off lane's name.

    Parameters
    ----------
    job : str
        The job searched.
    declared : list[object]
        The names the job does declare.
    """

    def __init__(self, job: str, declared: list[object]) -> None:
        """Build the message from the parameters documented on the class."""
        super().__init__(
            f"the {job} job must declare a {FEATURE_OFF_STEP!r} step; "
            f"it declares {declared!r}"
        )


class DuplicateFeatureOffStepError(AssertionError):
    """The job declares the feature-off lane more than once.

    Parameters
    ----------
    count : int
        How many steps carry the name.
    """

    def __init__(self, count: int) -> None:
        """Build the message from the parameters documented on the class."""
        super().__init__(
            f"the {BUILD_TEST_JOB} job declares {FEATURE_OFF_STEP!r} "
            f"{count} times; exactly one lane may carry the exemption"
        )


def is_feature_off_ref(ref: StepRef) -> bool:
    """Report whether a step is the one permitted direct runner.

    Parameters
    ----------
    ref : StepRef
        One workflow step, with its workflow and job attached.

    Returns
    -------
    bool
        True for the named step in the job that must declare it. The name is
        the only input: a step that keeps the name and loses its flags is
        still this lane, and the script contract is what rejects it.

    Examples
    --------
    >>> is_feature_off_ref(StepRef("ci.yml", "build-test", {"name": FEATURE_OFF_STEP}))
    True
    """
    return (
        ref.workflow,
        ref.job,
        ref.step.get("name"),
    ) == (CI_WORKFLOW, BUILD_TEST_JOB, FEATURE_OFF_STEP)


def is_stable_cases_ref(ref: StepRef) -> bool:
    """Report whether a step is the scheduled stable-toolchain runner.

    It duplicates no pull-request execution: it runs on current stable, which
    no other lane does, to reach code compiled out on the pinned nightly.

    Parameters
    ----------
    ref : StepRef
        One workflow step, with its workflow and job attached.

    Returns
    -------
    bool
        True for the named step of that job in the scheduled workflow.
    """
    return (ref.workflow, ref.job, ref.step.get("name")) == (
        "prepared-fixture-workflow.yml",
        "stable-cases",
        "Test the stable-only cases",
    )


def unexpected_direct_workspace_test_steps(
    references: cabc.Iterable[StepRef] | None = None,
) -> list[str]:
    """Return direct test steps other than the two permitted runners.

    Parameters
    ----------
    references : cabc.Iterable[StepRef] | None, optional
        Steps to judge. ``None`` walks the repository's workflows.

    Returns
    -------
    list[str]
        One location string per offending step. The feature-off lane and the
        stable-toolchain job are exempt only in their own workflow and job; the
        same name elsewhere, or any other direct driver, is reported.
    """
    candidates = iter_steps() if references is None else references
    return [
        str(ref)
        for ref in candidates
        if runs_workspace_tests(ref.step)
        and not (is_feature_off_ref(ref) or is_stable_cases_ref(ref))
    ]


def feature_off_step(job_steps: list[dict[str, object]]) -> dict[str, object]:
    """Return the uniquely named feature-off step.

    Parameters
    ----------
    job_steps : list[dict[str, object]]
        Every step of the ``build-test`` job.

    Returns
    -------
    dict[str, object]
        The located step.

    Raises
    ------
    MissingFeatureOffStepError
        If the name matches no step.
    DuplicateFeatureOffStepError
        If the name matches more than one.
    """
    matches = [step for step in job_steps if step.get("name") == FEATURE_OFF_STEP]
    if not matches:
        raise MissingFeatureOffStepError(
            BUILD_TEST_JOB, [step.get("name") for step in job_steps]
        )
    if len(matches) > 1:
        raise DuplicateFeatureOffStepError(len(matches))
    return matches[0]


def guard_violations(step: dict[str, object]) -> list[str]:
    """Return every way the lane's guard fails to reach a Linux pull request.

    Evaluated through :mod:`guard_conditions` rather than by matching the
    condition's text, so an additional conjunct or a reordered expression is
    judged by what GitHub would do. The lane must admit a Linux pull request,
    reject a Windows pull request, and reject a push: it belongs to the merge
    gate, and the job's Windows cells cannot run its commands.

    Parameters
    ----------
    step : dict[str, object]
        The located feature-off step.

    Returns
    -------
    list[str]
        One message per violation; empty when the guard is correct.
    """
    condition = str(step.get("if", ""))
    try:
        linux_pr = admits(condition, _LINUX_PULL_REQUEST)
        windows_pr = admits(condition, _WINDOWS_PULL_REQUEST)
        linux_push = admits(condition, _LINUX_PUSH)
    except (UnsupportedGuardError, UnknownContextError) as error:
        return [str(error)]

    violations = []
    if not linux_pr:
        violations.append("does not run on a Linux pull request")
    if windows_pr:
        violations.append("runs on a Windows pull request, which has no such lane")
    if linux_push:
        violations.append("runs on a push, outside the pull-request merge gate")
    return violations
