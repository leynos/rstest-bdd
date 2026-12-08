"""Read and judge the feature-graph probes of the no-default-features lane.

The lane's two ``cargo tree`` probes are what make its negative assertion
non-vacuous: one reads the root package's enabled features with the default
features on, the other with them off. ``--depth 0 --format '{f}'`` is
load-bearing. ``-e features`` reports the features requested by dependency
edges, and the root package's own default feature is not one of those edges,
so a probe written that way can find nothing on a valid default graph and fail
the lane before either test runs.

The two assertions are checked separately. A single ``grep`` line satisfies
neither requirement on its own, and a marker in a comment satisfies nothing:
the default output must contain the marker, and the feature-off output must be
rejected by an ``if`` whose branch exits non-zero. Each assertion is bound to
its own recorded output, so removing either one is a violation.

See Also
--------
feature_off_lane : The lane identity, command shape, and guard contracts.
"""

import re
import shlex

#: The root package's enabled features, read directly rather than as edges.
DEFAULT_PROBE = "cargo tree -p rstest-bdd --depth 0 --format '{f}'"
FEATURE_OFF_PROBE = (
    "cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'"
)
#: The feature whose presence and absence the two probes establish.
FEATURE_MARKER = "diagnostics"


def script_lines(step: dict[str, object]) -> list[str]:
    """Return the non-comment lines of a step's script, continuations joined.

    A shell continuation splits one command across lines, and a detector that
    read the lines separately would see the filter's argument without the
    driver that owns it. The join happens before the commands are selected,
    so the property under test is read from a whole command.

    Parameters
    ----------
    step : dict[str, object]
        The step whose ``run`` script is read.

    Returns
    -------
    list[str]
        The script's lines, stripped, with comments and blank lines removed.
    """
    script = str(step.get("run", "")).replace("\\\n", " ")
    return [
        line.strip()
        for line in script.splitlines()
        if line.strip() and not line.strip().startswith("#")
    ]


def _failing_status(command: str) -> bool | None:
    """Report whether *command* is a handler that exits non-zero.

    Parameters
    ----------
    command : str
        One shell command, stripped.

    Returns
    -------
    bool | None
        True for ``false`` or an ``exit``/``return`` with a non-zero status;
        False for ``exit 0``/``return 0`` and for a bare ``exit``/``return``,
        whose inherited status is not established here; None when the command
        is not a status handler.
    """
    words = command.split()
    if not words:
        return None
    if words[0] == "false":
        return True
    if words[0] not in {"exit", "return"}:
        return None
    if len(words) == 1:
        # A bare exit or return inherits the last command's status. In a
        # branch whose preceding command may have succeeded, that is zero,
        # so it is not evidence of a failure.
        return False
    return words[1] != "0"


def _has_failing_branch(lines: list[str], index: int) -> bool:
    """Report whether an ``if`` at *index* exits non-zero before ``fi``.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    index : int
        The position of the ``if`` line being judged.

    Returns
    -------
    bool
        True when a non-zero exit appears before the closing ``fi``; False
        when the branch is absent or exits successfully.
    """
    for following in lines[index + 1 :]:
        if following == "fi":
            return False
        failing = _failing_status(following)
        if failing is not None:
            return failing
    return False


def _block_fails(lines: list[str], index: int) -> bool:
    """Report whether a ``{`` block opened at *index* exits non-zero.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    index : int
        The position of the line that opens the block.

    Returns
    -------
    bool
        True when a non-zero exit appears before the block's closing brace.
    """
    for following in lines[index + 1 :]:
        stripped = following.strip()
        if stripped == "}":
            return False
        failing = _failing_status(stripped)
        if failing is not None:
            return failing
    return False


def _assertion_fails(lines: list[str], index: int) -> bool:
    """Report whether the assertion at *index* propagates a failure.

    A bare ``grep`` fails the script under ``set -e``. An ``&&`` list is
    rejected because ``set -e`` does not stop on a failure in the list's
    left-hand command, so a missing marker could continue to the tests. A
    ``||`` continuation must itself fail: ``|| { ... exit 1; }`` does,
    ``|| true`` and ``|| exit 0`` do not.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    index : int
        The position of the assertion being judged.

    Returns
    -------
    bool
        True when a failed assertion still fails the step.
    """
    line = lines[index]
    if "&&" in line:
        return False
    if "||" not in line:
        return True
    tail = line.split("||", 1)[1].strip()
    if tail.startswith("{"):
        return _block_fails(lines, index)
    return bool(_failing_status(tail))


def _is_inverting_option(word: str) -> bool:
    """Report whether one grep argument selects inverted matching."""
    if not word.startswith("-") or word.startswith("--"):
        return False
    return "v" in word[1:]


def _grep_inverting(line: str) -> bool:
    """Report whether a ``grep`` command inverts its match.

    A positive assertion must fire when the marker is present, and the
    negative assertion must fire when it is absent. ``-v``/``--invert-match``
    swaps those meanings while leaving every substring the caller looks for in
    place.

    Parameters
    ----------
    line : str
        The assertion line.

    Returns
    -------
    bool
        True when the grep is inverted.
    """
    for word in shlex.split(line):
        if word == "--invert-match" or _is_inverting_option(word):
            return True
    return False


def _is_single_bound_probe(matches: list[str], probe: str, writes: int) -> bool:
    """Report whether one substitution binds *probe* and nothing rewrites it."""
    if len(matches) != 1:
        return False
    return probe in matches[0] and writes == 1


def _assignment_violations(
    step: dict[str, object], variable: str, probe: str
) -> list[str]:
    """Return a violation unless *probe* is assigned to *variable*.

    The probe must be inside the command substitution that binds the variable,
    not merely somewhere in the script. A detached probe, or a substitution
    whose command was commented out, leaves the assertion reading an empty
    value while every substring check would still pass.

    Parameters
    ----------
    step : dict[str, object]
        The located feature-off step.
    variable : str
        The shell variable the probe's output is bound to.
    probe : str
        The ``cargo tree`` command the lane must run.

    Returns
    -------
    list[str]
        One message when the assignment is absent, duplicated, or does not
        contain the probe.
    """
    text = "\n".join(script_lines(step))
    pattern = re.compile(rf'{re.escape(variable)}="\$\((.*?)\)"', re.DOTALL)
    matches = [" ".join(match.split()) for match in pattern.findall(text)]
    writes = len(re.findall(rf"\b{re.escape(variable)}=", text))
    if _is_single_bound_probe(matches, probe, writes):
        return []
    return [
        (
            f"must probe the feature graph with {probe!r} inside "
            f"{variable}'s command substitution, and assign it exactly once"
        )
    ]


def probe_violations(step: dict[str, object]) -> list[str]:
    """Return the violations of the feature-graph probes.

    Parameters
    ----------
    step : dict[str, object]
        The located feature-off step.

    Returns
    -------
    list[str]
        One message per missing probe, missing binding, or missing assertion.
    """
    lines = script_lines(step)
    violations = [
        *_assignment_violations(step, "with_default", DEFAULT_PROBE),
        *_assignment_violations(step, "without_default", FEATURE_OFF_PROBE),
    ]

    positive = next(
        (
            index
            for index, line in enumerate(lines)
            if "grep" in line and FEATURE_MARKER in line and "$with_default" in line
        ),
        None,
    )
    if positive is None:
        violations.append(
            f"must assert the {FEATURE_MARKER!r} marker against the default "
            "probe's output and fail the step when it is missing"
        )
    elif _grep_inverting(lines[positive]):
        violations.append(
            f"must not invert the {FEATURE_MARKER!r} match in the default probe"
        )
    elif not _assertion_fails(lines, positive):
        violations.append(
            f"must assert the {FEATURE_MARKER!r} marker against the default "
            "probe's output and fail the step when it is missing"
        )

    negative = next(
        (
            index
            for index, line in enumerate(lines)
            if line.startswith("if grep")
            and FEATURE_MARKER in line
            and "$without_default" in line
        ),
        None,
    )
    if negative is None:
        violations.append(
            f"must reject the {FEATURE_MARKER!r} marker in the feature-off "
            "probe's output"
        )
    elif _grep_inverting(lines[negative]):
        violations.append(
            f"must not invert the {FEATURE_MARKER!r} match in the feature-off probe"
        )
    elif not _has_failing_branch(lines, negative):
        violations.append(
            f"must reject the {FEATURE_MARKER!r} marker in the feature-off "
            "probe's output"
        )
    return violations
