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

import dataclasses
import re
import shlex
import typing as typ

from feature_off_shell import (
    assertion_fails,
    has_failing_branch,
    script_lines,
)

#: The root package's enabled features, read directly rather than as edges.
DEFAULT_PROBE = "cargo tree -p rstest-bdd --depth 0 --format '{f}'"
FEATURE_OFF_PROBE = (
    "cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'"
)
#: The feature whose presence and absence the two probes establish.
FEATURE_MARKER = "diagnostics"
_POSITIVE_MESSAGE = (
    f"must assert the {FEATURE_MARKER!r} marker against the default probe's "
    "output and fail the step when it is missing"
)
_NEGATIVE_MESSAGE = (
    f"must reject the {FEATURE_MARKER!r} marker in the feature-off probe's output"
)


def _is_single_bound_probe(matches: list[str], probe: str, writes: int) -> bool:
    """Report whether one substitution binds *probe* exactly and once."""
    if len(matches) != 1:
        return False
    return matches[0] == probe and writes == 1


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


def _positive_line(line: str) -> bool:
    """Report whether a line is the unconditional default-graph assertion.

    A negated or conditional ``grep`` cannot fail the step under ``set -e``,
    so only a line that starts with the command itself is the assertion.

    Returns
    -------
    bool
        True when the line is an unconditional ``grep`` assertion.
    """
    return (
        line.startswith("grep ") and FEATURE_MARKER in line and "$with_default" in line
    )


def _negative_line(line: str) -> bool:
    """Report whether a line is the canonical feature-off-graph assertion."""
    return (
        line.startswith("if grep ")
        and line.endswith("; then")
        and "&&" not in line
        and "||" not in line
        and "!" not in line
        and FEATURE_MARKER in line
        and "$without_default" in line
    )


def _is_inverting_option(word: str) -> bool:
    """Report whether one grep argument selects inverted matching."""
    if not word.startswith("-") or word.startswith("--"):
        return False
    return "v" in word[1:]


def grep_inverting(line: str) -> bool:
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


class _Locator(typ.Protocol):
    """A predicate that recognizes one assertion line."""

    def __call__(self, line: str) -> bool:
        """Report whether *line* is the assertion."""


class _Judge(typ.Protocol):
    """A predicate that judges the located assertion."""

    def __call__(self, lines: list[str], index: int) -> bool:
        """Report whether the assertion at *index* fails the step."""


@dataclasses.dataclass(frozen=True, slots=True)
class _Assertion:
    """One feature-graph assertion and the messages it can produce."""

    matches: _Locator
    fails: _Judge
    message: str
    inversion_message: str


def _assertion_violations(lines: list[str], assertion: _Assertion) -> list[str]:
    """Return the violations of one assertion.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    assertion : _Assertion
        How to locate, judge, and describe the assertion.

    Returns
    -------
    list[str]
        One message when the assertion is absent or wrong; empty otherwise.
    """
    index = next(
        (position for position, line in enumerate(lines) if assertion.matches(line)),
        None,
    )
    if index is None:
        return [assertion.message]
    if grep_inverting(lines[index]):
        return [assertion.inversion_message]
    if not assertion.fails(lines, index):
        return [assertion.message]
    return []


_POSITIVE_ASSERTION = _Assertion(
    _positive_line,
    assertion_fails,
    _POSITIVE_MESSAGE,
    f"must not invert the {FEATURE_MARKER!r} match in the default probe",
)
_NEGATIVE_ASSERTION = _Assertion(
    _negative_line,
    has_failing_branch,
    _NEGATIVE_MESSAGE,
    f"must not invert the {FEATURE_MARKER!r} match in the feature-off probe",
)


def _positive_violations(lines: list[str]) -> list[str]:
    """Return the violations of the default-graph assertion."""
    return _assertion_violations(lines, _POSITIVE_ASSERTION)


def _negative_violations(lines: list[str]) -> list[str]:
    """Return the violations of the feature-off-graph assertion."""
    return _assertion_violations(lines, _NEGATIVE_ASSERTION)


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
    return [
        *_assignment_violations(step, "with_default", DEFAULT_PROBE),
        *_assignment_violations(step, "without_default", FEATURE_OFF_PROBE),
        *_positive_violations(lines),
        *_negative_violations(lines),
    ]
