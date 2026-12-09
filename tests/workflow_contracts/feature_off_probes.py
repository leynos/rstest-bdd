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
    words = command.strip().rstrip(";").split()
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
    return words[1].rstrip(";") != "0"


def _has_compound_operator(text: str) -> bool:
    """Report whether *text* contains a shell boolean operator.

    A compound handler such as ``false || true`` succeeds even though it names
    ``false``; this validator rejects the whole form rather than evaluate it.

    Returns
    -------
    bool
        True when the text contains ``&&`` or ``||``.
    """
    return "&&" in text or "||" in text


def _lines_fail(lines: list[str], index: int, stop: str) -> bool:
    """Report whether commands after *index* fail before the *stop* line.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    index : int
        The position of the block's opening line.
    stop : str
        The line that closes the block, such as ``fi`` or ``}``.

    Returns
    -------
    bool
        True when a non-zero exit appears before *stop*; False when the block
        is absent, exits successfully, or uses a compound handler.
    """
    for following in lines[index + 1 :]:
        stripped = following.strip()
        if stripped == stop:
            return False
        if _has_compound_operator(stripped):
            return False
        failing = _failing_status(stripped)
        if failing is not None:
            return failing
    return False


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
        True when a non-zero exit appears before the closing ``fi``.
    """
    return _lines_fail(lines, index, "fi")


def _block_text_fails(block: str) -> bool:
    """Report whether a one-line ``{ ... }`` block exits non-zero.

    Parameters
    ----------
    block : str
        The brace block, including its braces.

    Returns
    -------
    bool
        True when a command inside the block exits non-zero.
    """
    inner = block.strip().removeprefix("{").removesuffix("}").strip()
    if _has_compound_operator(inner):
        return False
    for command in inner.split(";"):
        failing = _failing_status(command)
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
    if _has_compound_operator(tail):
        return False
    if tail.startswith("{"):
        closing = tail.find("}")
        if closing != -1:
            return _block_text_fails(tail[: closing + 1])
        return _lines_fail(lines, index, "}")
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


def _positive_line(line: str) -> bool:
    """Report whether a line is the default-graph assertion."""
    return "grep" in line and FEATURE_MARKER in line and "$with_default" in line


def _negative_line(line: str) -> bool:
    """Report whether a line is the feature-off-graph assertion."""
    return (
        line.startswith("if grep")
        and FEATURE_MARKER in line
        and "$without_default" in line
    )


@dataclasses.dataclass(frozen=True, slots=True)
class _Assertion:
    """One feature-graph assertion and the messages it can produce."""

    matches: typ.Any
    fails: typ.Any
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
    if _grep_inverting(lines[index]):
        return [assertion.inversion_message]
    if not assertion.fails(lines, index):
        return [assertion.message]
    return []


_POSITIVE_ASSERTION = _Assertion(
    _positive_line,
    _assertion_fails,
    _POSITIVE_MESSAGE,
    f"must not invert the {FEATURE_MARKER!r} match in the default probe",
)
_NEGATIVE_ASSERTION = _Assertion(
    _negative_line,
    _has_failing_branch,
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
