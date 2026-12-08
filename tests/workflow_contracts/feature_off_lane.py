"""Locate the blocking ``--no-default-features`` lane and judge its script.

``diagnostics`` is a default feature of ``rstest-bdd``. Every other test
execution in ``ci.yml`` enables it, either through ``--all-features`` (the
Linux coverage step) or by naming ``rstest-bdd/diagnostics`` in the coverage
action's ``features`` list (both Windows steps), so without this lane the
feature is never built off by a gate that can red a pull request.

The lane is located by its step name, never by the flags it is meant to
carry. The lesson of
``scripts/tests/test_d4_feature_off_leg_contract.py`` applies here too: a
filter on ``--no-default-features`` would stop finding a step that lost the
flag, and the surviving evidence would satisfy the contract. The flag is
asserted of every command the located step declares, so losing it is a
failure rather than an omission.

This module also answers the placement question that
:mod:`runner_placement_test` used to answer with a blanket prohibition. The
coverage action remains the only all-features workspace execution; the one
permitted direct runner is this crate-level leg.

See Also
--------
feature_off_probes : The feature-graph probe assertions consumed here.
feature_off_lane_test : The contracts that drive these helpers.
runner_placement_test : The placement contract that consumes the exemption.
"""

import shlex
import typing as typ

from cache_step_support import runs_workspace_tests
from feature_off_probes import probe_violations, script_lines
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
#: The package selection that actually turns ``diagnostics`` off. A
#: workspace-wide ``--no-default-features`` does not: the other members depend
#: on ``rstest-bdd`` with its defaults, so Cargo unifies the feature back on.
PACKAGE_SELECTION = "-p rstest-bdd"
#: The flags the test commands must carry, and the driver they use.
FEATURE_FLAG = "--no-default-features"
TARGETS_FLAG = "--all-targets"
TEST_DRIVER = "cargo test"
#: The preparation filter, mirrored from ``make test``'s fallback route.
PREPARATION_FILTER = "nested_fixture_preparation"
#: One preparation invocation and one full-suite invocation.
EXPECTED_TEST_COMMANDS = 2
#: Options whose value is not a positional test filter.
_VALUE_OPTIONS = ("-p", "--package")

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


def unexpected_direct_workspace_test_steps(
    references: cabc.Iterable[StepRef] | None = None,
) -> list[str]:
    """Return direct test steps other than the permitted feature-off lane.

    Parameters
    ----------
    references : cabc.Iterable[StepRef] | None, optional
        Steps to judge. ``None`` walks the repository's workflows.

    Returns
    -------
    list[str]
        One location string per offending step. The feature-off lane is
        exempt only in its own workflow and job; the same name elsewhere, or
        any other direct driver, is reported.
    """
    candidates = iter_steps() if references is None else references
    return [
        str(ref)
        for ref in candidates
        if runs_workspace_tests(ref.step) and not is_feature_off_ref(ref)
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


def _is_test_command(line: str) -> bool:
    """Report whether a script line invokes cargo's test driver."""
    return line == TEST_DRIVER or line.startswith(f"{TEST_DRIVER} ")


def _command_violations(line: str) -> list[str]:
    """Return every way one test command fails the feature-off selection."""
    violations = []
    if PACKAGE_SELECTION not in line:
        violations.append(f"does not select the package with {PACKAGE_SELECTION!r}")
    if FEATURE_FLAG not in line:
        violations.append(f"does not carry {FEATURE_FLAG!r}")
    if TARGETS_FLAG not in line:
        violations.append(f"does not build every target with {TARGETS_FLAG!r}")
    violations.extend(
        f"carries {forbidden!r}, which widens or cancels the leg"
        for forbidden in (
            "--all-features",
            "--workspace",
            "--features",
            "-F",
            "$(CARGO_FLAGS)",
        )
        if forbidden in line
    )
    return violations


def _selection_violations(commands: list[str]) -> list[str]:
    """Return the command-count and flag violations."""
    violations = []
    if len(commands) != EXPECTED_TEST_COMMANDS:
        violations.append(
            f"must carry exactly {EXPECTED_TEST_COMMANDS} {TEST_DRIVER!r} "
            f"commands, got {commands!r}"
        )
    violations.extend(
        f"{command!r} {detail}"
        for command in commands
        for detail in _command_violations(command)
    )
    return violations


def _positional_arguments(line: str) -> list[str]:
    """Return the test filter, if any, a ``cargo test`` command passes.

    Cargo accepts a positional test-name filter after its options. A suite
    invocation that carries one runs a subset while looking like the full
    suite, so the filter is read rather than inferred from the absence of the
    preparation name. Options that take a separate value are consumed with it;
    ``--`` hands every following token to the test binary and is treated the
    same way.

    Parameters
    ----------
    line : str
        One ``cargo test`` command line.

    Returns
    -------
    list[str]
        The positional tokens after ``cargo test``, in command order.
    """
    tokens = shlex.split(line)
    tokens = tokens[2:] if tokens[:2] == ["cargo", "test"] else tokens
    positionals: list[str] = []
    index = 0
    while index < len(tokens):
        word = tokens[index]
        if word == "--":
            positionals.extend(tokens[index + 1 :])
            break
        if word in _VALUE_OPTIONS:
            index += 2
            continue
        if not word.startswith("-"):
            positionals.append(word)
        index += 1
    return positionals


def _is_out_of_order(
    commands: list[str], preparation: list[str], suite: list[str]
) -> bool:
    """Report whether the preparation command follows the suite."""
    if not preparation or not suite:
        return False
    return commands.index(preparation[0]) > commands.index(suite[0])


def _filter_violations(preparation: list[str], suite: list[str]) -> list[str]:
    """Return the violations of each command's positional filter."""
    violations = []
    for line in suite:
        filters = _positional_arguments(line)
        if filters:
            violations.append(
                f"{line!r} must not pass a test filter, which would run only "
                f"matching tests; got {filters!r}"
            )
    for line in preparation:
        filters = _positional_arguments(line)
        if filters != [PREPARATION_FILTER]:
            violations.append(
                f"{line!r} must pass only the {PREPARATION_FILTER!r} filter; "
                f"got {filters!r}"
            )
    return violations


def _preparation_violations(commands: list[str]) -> list[str]:
    """Return the violations of the preparation-then-suite structure."""
    preparation = [line for line in commands if PREPARATION_FILTER in line]
    suite = [line for line in commands if PREPARATION_FILTER not in line]
    violations = []
    if len(preparation) != 1:
        violations.append(
            f"must run {PREPARATION_FILTER!r} exactly once before the suite, "
            f"got {preparation!r}"
        )
    if len(suite) != 1:
        violations.append(f"must run the unfiltered suite exactly once, got {suite!r}")
    violations.extend(_filter_violations(preparation, suite))
    if _is_out_of_order(commands, preparation, suite):
        violations.append("must prepare the fixtures before running the suite")
    return violations


def feature_off_command_violations(step: dict[str, object]) -> list[str]:
    """Return every way the lane's script fails to select the intended graph.

    The script must carry two test invocations: the preparation filter first,
    then the full suite. Both must select ``rstest-bdd``, every target, and no
    default features. The two ``cargo tree`` probes must be present, one with
    defaults and one without, so the lane proves the marker is visible when
    the feature is on before asserting it is absent otherwise.

    Parameters
    ----------
    step : dict[str, object]
        The located feature-off step.

    Returns
    -------
    list[str]
        One message per violation; empty means the script has the intended
        shape. The messages name the offending command so a failure points at
        the text rather than only at the contract.
    """
    commands = [line for line in script_lines(step) if _is_test_command(line)]
    return [
        *_selection_violations(commands),
        *_preparation_violations(commands),
        *probe_violations(step),
    ]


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
