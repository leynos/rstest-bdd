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


def _normalized_script(step: dict[str, object]) -> str:
    """Return the script with continuations joined into one run of spaces."""
    return " ".join(str(step.get("run", "")).replace("\\\n", " ").split())


def _has_failing_branch(lines: list[str], index: int) -> bool:
    """Report whether an ``if`` at *index* carries an ``exit 1`` before ``fi``.

    Parameters
    ----------
    lines : list[str]
        The script's non-comment lines.
    index : int
        The position of the ``if`` line being judged.

    Returns
    -------
    bool
        True when a line starting with ``exit 1`` appears before the closing
        ``fi``; False when the branch is absent or cannot fail.
    """
    for following in lines[index + 1 :]:
        if following == "fi":
            return False
        if following.startswith("exit 1"):
            return True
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
        True when an exit or return of a failure appears before the block's
        closing brace.
    """
    for following in lines[index + 1 :]:
        stripped = following.strip()
        if stripped == "}":
            return False
        if stripped.startswith(("exit ", "return ", "false")):
            return True
    return False


def _assertion_fails(lines: list[str], index: int) -> bool:
    """Report whether the assertion at *index* propagates a failure.

    A bare ``grep`` fails the script under ``set -e``. A ``||`` continuation
    must itself fail: ``|| { ... exit 1; }`` does, ``|| true`` does not.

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
    if "||" not in line:
        return True
    tail = line.split("||", 1)[1].strip()
    if tail.startswith("{"):
        return _block_fails(lines, index)
    return tail.startswith(("exit ", "return ", "false"))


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
    script = _normalized_script(step)
    lines = script_lines(step)
    violations = [
        f"must probe the feature graph with {probe!r}"
        for probe in (DEFAULT_PROBE, FEATURE_OFF_PROBE)
        if probe not in script
    ]
    if "with_default=" not in script:
        violations.append("must bind the default probe's output to with_default")
    if "without_default=" not in script:
        violations.append("must bind the feature-off probe's output to without_default")

    positive = next(
        (
            index
            for index, line in enumerate(lines)
            if "grep" in line and FEATURE_MARKER in line and "$with_default" in line
        ),
        None,
    )
    if positive is None or not _assertion_fails(lines, positive):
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
    if negative is None or not _has_failing_branch(lines, negative):
        violations.append(
            f"must reject the {FEATURE_MARKER!r} marker in the feature-off "
            "probe's output"
        )
    return violations
