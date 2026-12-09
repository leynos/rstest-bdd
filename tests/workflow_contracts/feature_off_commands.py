"""Validate the command shape of the no-default-features lane.

The lane's correctness rests on the exact ``cargo test`` invocations it
declares, not on the step's name or the presence of a flag somewhere in the
script. Both commands must select exactly ``rstest-bdd``, build every target,
and disable default features. The first must run only the
``nested_fixture_preparation`` filter; the second must carry no positional
filter at all, because a filter would run a subset while looking like the full
suite. Flags that widen the selection (``--all-features``, ``--workspace``,
explicit ``--features``/``-F``) or stop execution (``--no-run``, ``--help``,
``-h``) are rejected.

The feature-graph assertions live in :mod:`feature_off_probes`; this module
composes them with the command checks. It reads a step the caller has already
located, so it imports no lane identity of its own.

See Also
--------
feature_off_probes : The feature-graph probe assertions composed here.
feature_off_lane : The step identity, guard, and placement contracts.
"""

import shlex

from feature_off_probes import probe_violations
from feature_off_shell import script_lines

#: The package that actually turns ``diagnostics`` off. A workspace-wide
#: ``--no-default-features`` does not: the other members depend on
#: ``rstest-bdd`` with its defaults, so Cargo unifies the feature back on.
PACKAGE_NAME = "rstest-bdd"
PACKAGE_SELECTION = f"-p {PACKAGE_NAME}"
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
#: Options that print cargo's help instead of running the suite.
HELP_OPTIONS = frozenset({"-h", "--help"})
#: The errexit and pipefail options the probe assertions rely on.
REQUIRED_SHELL_OPTIONS = "set -euo pipefail"


def _is_test_command(line: str) -> bool:
    """Report whether a script line invokes cargo's test driver."""
    return line == TEST_DRIVER or line.startswith(f"{TEST_DRIVER} ")


def _package_values(line: str) -> list[str]:
    """Return the package values a ``cargo test`` command selects.

    Parameters
    ----------
    line : str
        One ``cargo test`` command line.

    Returns
    -------
    list[str]
        The values of ``-p``/``--package``, in command order.
    """
    tokens = shlex.split(line)
    tokens = tokens[2:] if tokens[:2] == ["cargo", "test"] else tokens
    values: list[str] = []
    index = 0
    while index < len(tokens):
        word = tokens[index]
        if word in _VALUE_OPTIONS:
            if index + 1 < len(tokens):
                values.append(tokens[index + 1])
            index += 2
            continue
        if word.startswith("--package="):
            values.append(word.split("=", 1)[1])
        elif word.startswith("-p") and word != "-p":
            values.append(word[2:])
        index += 1
    return values


def _package_violations(line: str) -> list[str]:
    """Return a violation unless exactly the runtime package is selected.

    Parameters
    ----------
    line : str
        One ``cargo test`` command line.

    Returns
    -------
    list[str]
        One message when the selection is anything but ``rstest-bdd``.
    """
    packages = _package_values(line)
    if packages == [PACKAGE_NAME]:
        return []
    return [f"must select exactly the package {PACKAGE_NAME!r}; got {packages!r}"]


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


def _is_help_option(word: str) -> bool:
    """Report whether one token asks cargo for help."""
    if word in HELP_OPTIONS:
        return True
    if not word.startswith("-") or word.startswith("--"):
        return False
    return "h" in word[1:]


def _carries_help(line: str) -> bool:
    """Report whether a token asks cargo for help instead of running tests."""
    return any(_is_help_option(word) for word in shlex.split(line))


def _command_violations(line: str) -> list[str]:
    """Return every way one test command fails the feature-off selection."""
    violations = _package_violations(line)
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
            "--no-run",
            "$(CARGO_FLAGS)",
        )
        if forbidden in line
    )
    if _carries_help(line):
        violations.append("carries a help option, which cancels the leg")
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


def _is_out_of_order(
    commands: list[str], preparation: list[str], suite: list[str]
) -> bool:
    """Report whether the preparation command follows the suite."""
    if not preparation or not suite:
        return False
    return commands.index(preparation[0]) > commands.index(suite[0])


def _suite_filter_violations(suite: list[str]) -> list[str]:
    """Return the violations of the suite commands' positional filters."""
    violations = []
    for line in suite:
        filters = _positional_arguments(line)
        if filters:
            violations.append(
                f"{line!r} must not pass a test filter, which would run only "
                f"matching tests; got {filters!r}"
            )
    return violations


def _preparation_filter_violations(preparation: list[str]) -> list[str]:
    """Return the violations of the preparation command's positional filter."""
    violations = []
    for line in preparation:
        filters = _positional_arguments(line)
        if filters != [PREPARATION_FILTER]:
            violations.append(
                f"{line!r} must pass only the {PREPARATION_FILTER!r} filter; "
                f"got {filters!r}"
            )
    return violations


def _filter_violations(preparation: list[str], suite: list[str]) -> list[str]:
    """Return the violations of each command's positional filter."""
    return [
        *_suite_filter_violations(suite),
        *_preparation_filter_violations(preparation),
    ]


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


def _is_disabling_set_option(word: str) -> bool:
    """Report whether one ``set`` argument disables errexit or pipefail."""
    return word == "+o" or (word.startswith("+") and "e" in word[1:])


def _shell_option_violations(step: dict[str, object]) -> list[str]:
    """Return a violation unless errexit and pipefail protect the script."""
    lines = script_lines(step)
    disabling = any(
        line.startswith("set ")
        and any(_is_disabling_set_option(word) for word in line.split())
        for line in lines
    )
    if disabling:
        return [
            "must not disable errexit or pipefail; the probe assertions rely on them"
        ]
    if REQUIRED_SHELL_OPTIONS not in lines:
        return [
            f"must declare {REQUIRED_SHELL_OPTIONS!r} so a failed probe stops the step"
        ]
    return []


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
        *_shell_option_violations(step),
        *_selection_violations(commands),
        *_preparation_violations(commands),
        *probe_violations(step),
    ]
