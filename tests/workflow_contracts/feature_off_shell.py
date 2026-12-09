"""Parse and judge the shell assertions used by the feature-off lane.

The lane's two ``grep`` probes depend on shell control flow: a bare ``grep``
fails under ``set -e``, a ``||`` handler must itself fail, and an ``if`` branch
must reject the marker. These helpers answer those questions from the script
text without executing it. They are deliberately conservative. A compound
handler such as ``false || true``, a nested ``if false; then exit 1; fi``, or
any other construct whose failure path cannot be established statically is
rejected rather than trusted.

``script_lines`` also serves :mod:`feature_off_commands`, which needs the same
continuation-joined view of a step's script.

See Also
--------
feature_off_probes : The probe assertions that consume these readings.
feature_off_commands : The command-shape contract that shares ``script_lines``.
"""

import re
import shlex

#: A quoted shell span or a backslash-escaped character. A double-quoted
#: span may contain escaped quotes and backslashes; a single-quoted span may
#: not, as in the shell.
_SHELL_LITERAL = r"'[^']*'|\"(?:\\.|[^\"\\])*\"|\\."
_QUOTED_OR_ESCAPED = re.compile(_SHELL_LITERAL)
_SHELL_SEGMENT = re.compile(rf"(?:{_SHELL_LITERAL})|;")
#: Shell keywords that make a handler's failure path conditional.
_CONTROL_FLOW_KEYWORDS = frozenset({
    "if",
    "then",
    "else",
    "elif",
    "fi",
    "for",
    "while",
    "until",
    "case",
    "select",
    "function",
    "do",
    "done",
})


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
    try:
        status = int(words[1].rstrip(";"), 10)
    except ValueError:
        # An unknown status is not evidence of a failure.
        return False
    # Bash reduces the requested status modulo 256, so `exit 256` succeeds.
    return status % 256 != 0


def _unquoted(text: str) -> str:
    """Return *text* with quoted spans and escaped characters removed."""
    return _QUOTED_OR_ESCAPED.sub(" ", text)


def _has_compound_operator(text: str) -> bool:
    """Report whether *text* contains a shell boolean operator.

    A compound handler such as ``false || true`` succeeds even though it names
    ``false``; this validator rejects the whole form rather than evaluate it.
    Operators inside quoted arguments are data, not shell syntax.

    Returns
    -------
    bool
        True when the unquoted text contains ``&&`` or ``||``.
    """
    syntax = _unquoted(text)
    return "&&" in syntax or "||" in syntax


def _has_control_flow(text: str) -> bool:
    """Report whether *text* contains a shell control-flow keyword.

    A nested ``if false; then exit 1; fi`` names a failure that is
    unreachable. The validator does not evaluate shell control flow, so it
    rejects the form rather than trust a path it cannot establish. Keywords
    inside quoted arguments are data, not shell syntax.

    Returns
    -------
    bool
        True when the unquoted text contains a control-flow keyword.
    """
    words = set(re.findall(r"[A-Za-z_][A-Za-z0-9_]*", _unquoted(text)))
    return bool(_CONTROL_FLOW_KEYWORDS & words)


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
        is absent, exits successfully, or uses a compound or control-flow
        construct.
    """
    for following in lines[index + 1 :]:
        stripped = following.strip()
        if stripped == stop:
            return False
        if _has_compound_operator(stripped) or _has_control_flow(stripped):
            return False
        failing = _failing_status(stripped)
        if failing is not None:
            return failing
    return False


def _split_shell_commands(text: str) -> list[str]:
    """Split *text* on semicolons outside single or double quotes.

    Parameters
    ----------
    text : str
        Shell text inside a brace block.

    Returns
    -------
    list[str]
        The commands, in order, with quoted semicolons preserved.
    """
    commands: list[str] = []
    start = 0
    for match in _SHELL_SEGMENT.finditer(text):
        if match.group() == ";":
            commands.append(text[start : match.start()])
            start = match.end()
    commands.append(text[start:])
    return commands


def block_text_fails(block: str) -> bool:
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
    if _has_compound_operator(inner) or _has_control_flow(inner):
        return False
    for command in _split_shell_commands(inner):
        failing = _failing_status(command)
        if failing is not None:
            return failing
    return False


def assertion_fails(lines: list[str], index: int) -> bool:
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
    if _has_compound_operator(tail) or _has_control_flow(tail):
        return False
    if tail.startswith("{"):
        closing = tail.find("}")
        if closing != -1:
            return block_text_fails(tail[: closing + 1])
        return _lines_fail(lines, index, "}")
    return bool(_failing_status(tail))


def has_failing_branch(lines: list[str], index: int) -> bool:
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
