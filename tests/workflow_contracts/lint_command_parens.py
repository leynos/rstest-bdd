"""Parenthesis, quote, arithmetic, and comment helpers for shell substrings.

These helpers decide how a single character advances a parenthesis-depth scan:
quoted or escaped characters are skipped, backtick substitutions are jumped to
their close, arithmetic expansions are consumed whole, heredoc bodies are
skipped at the next newline, and a ``#`` is a comment only at a shell word
boundary. They are private to the command-substitution matcher and carry no
policy about forbidden commands.
"""

from lint_command_heredoc import HeredocOpener, heredoc_body_end, heredoc_opener


def backtick_end(text: str, start: int) -> int:
    """Return the closing backtick index for a substitution body.

    Parameters
    ----------
    text : str
        Shell text containing a backtick substitution.
    start : int
        Index of the first character after the opening backtick; it is not the
        index of the opening backtick itself.

    Returns
    -------
    int
        The index of the closing backtick, or ``-1`` when no unescaped closing
        backtick follows *start*. Backslash escapes are skipped while searching.
    """
    index = start
    while index < len(text):
        if text[index] == "\\":
            index += 2
            continue
        if text[index] == "`":
            return index
        index += 1
    return -1


def _skip_quoted(text: str, index: int, quote: str) -> int:
    """Return the index after the quote that opens at *index*."""
    index += 1
    while index < len(text):
        if text[index] == "\\" and quote == '"':
            index += 2
            continue
        if text[index] == quote:
            return index + 1
        index += 1
    return index


def paren_skip(text: str, index: int) -> int | None:
    """Return the next index when *index* starts a quoted or escaped span.

    Parameters
    ----------
    text : str
        Shell text being scanned for parenthesis depth.
    index : int
        Index of the candidate quote, backslash, or backtick.

    Returns
    -------
    int | None
        The index after the skipped span, or ``None`` when *index* is ordinary
        text. An unclosed backtick span consumes the rest of *text*.
    """
    char = text[index]
    if char == "\\":
        return index + 2
    if char in "'\"":
        return _skip_quoted(text, index, char)
    if char == "`":
        end = backtick_end(text, index + 1)
        return len(text) if end == -1 else end + 1
    return None


def _escaped_at(text: str, index: int) -> bool:
    """Report whether the character at *index* is preceded by an odd backslash."""
    backslashes = 0
    index -= 1
    while index >= 0 and text[index] == "\\":
        backslashes += 1
        index -= 1
    return backslashes % 2 == 1


def _effective_previous(text: str, index: int) -> int:
    """Return the index of the previous character after line continuation."""
    position = index - 1
    while position >= 0 and text[position] == "\n":
        backslashes = 0
        cursor = position - 1
        while cursor >= 0 and text[cursor] == "\\":
            backslashes += 1
            cursor -= 1
        if backslashes % 2 == 0:
            break
        position = cursor
    return position


def comment_start(text: str, index: int) -> bool:
    """Report whether *index* begins a shell comment.

    Parameters
    ----------
    text : str
        Shell text being scanned.
    index : int
        Index of the candidate ``#``.

    Returns
    -------
    bool
        ``True`` when *text[index]* is ``#`` at a shell word boundary, ignoring
        line continuations and escaped separators; otherwise ``False``.
    """
    if text[index] != "#":
        return False
    position = _effective_previous(text, index)
    if position < 0:
        return True
    return text[position] in " \t\r\n;&|()<>" and not _escaped_at(text, position)


def line_end(text: str, index: int) -> int:
    """Return the index of the newline ending the line at *index*.

    Parameters
    ----------
    text : str
        Shell text being scanned.
    index : int
        Index where the line scan starts.

    Returns
    -------
    int
        The newline index, or ``len(text)`` when no newline follows *index*.
    """
    newline = text.find("\n", index)
    return len(text) if newline == -1 else newline


def _skip_substitution(text: str, cursor: int) -> int | None:
    """Return the index after a substitution at *cursor*, if one opens there."""
    if text.startswith("$((", cursor):
        return arithmetic_end(text, cursor)
    if text.startswith("$(", cursor):
        end = substitution_end(text, cursor + 2)
        return len(text) if end is None else end
    return None


class _ParenScan:
    """Mutable state of one parenthesis-scanning pass."""

    def __init__(self, depth: int) -> None:
        """Create a scan starting at *depth* with no queued heredocs."""
        self.depth = depth
        self.pending: list[HeredocOpener] = []


def _skip_heredoc_bodies(text: str, index: int, pending: list[HeredocOpener]) -> int:
    """Skip queued heredoc bodies and clear *pending*."""
    for opener in pending:
        end = heredoc_body_end(text, index, opener)
        if end is None:
            pending.clear()
            return len(text)
        index = end
    pending.clear()
    return index


def _advance_nested(
    text: str, cursor: int, scan: _ParenScan, *, heredocs: bool
) -> int | None:
    """Return the next cursor when *cursor* begins a skipped construct."""
    skipped = paren_skip(text, cursor)
    if skipped is not None:
        return skipped
    nested = _skip_substitution(text, cursor)
    if nested is not None:
        return nested
    if not heredocs:
        return None
    if text.startswith("((", cursor):
        return arithmetic_command_end(text, cursor)
    if text[cursor] == "<":
        opener, end = heredoc_opener(text, cursor)
        if opener is not None:
            scan.pending.append(opener)
            return end
    return None


def substitution_end(text: str, start: int) -> int | None:
    """Return the index after the ``)`` closing a substitution at *start*.

    Parameters
    ----------
    text : str
        Shell text containing a ``$(...)`` command substitution.
    start : int
        Index of the first body character, immediately after the opening
        ``$(``.

    Returns
    -------
    int | None
        The index of the character after the matching ``)``, or ``None`` when
        the substitution is unterminated. Heredoc bodies queued inside the
        substitution are skipped at the next newline, and arithmetic commands
        and expansions are consumed with their own rules.
    """
    scan = _ParenScan(1)
    cursor = start
    while cursor < len(text):
        if comment_start(text, cursor):
            cursor = line_end(text, cursor)
            continue
        if text[cursor] == "\n" and scan.pending:
            cursor = _skip_heredoc_bodies(text, cursor + 1, scan.pending)
            continue
        advanced = _advance_nested(text, cursor, scan, heredocs=True)
        if advanced is not None:
            cursor = advanced
            continue
        match text[cursor]:
            case "(":
                scan.depth += 1
            case ")":
                scan.depth -= 1
                if scan.depth == 0:
                    return cursor + 1
            case _:
                pass
        cursor += 1
    return None


def _scan_arithmetic(text: str, cursor: int) -> int:
    """Return the index after the ``))`` closing an arithmetic body."""
    scan = _ParenScan(2)
    while cursor < len(text):
        if comment_start(text, cursor):
            cursor = line_end(text, cursor)
            continue
        advanced = _advance_nested(text, cursor, scan, heredocs=False)
        if advanced is not None:
            cursor = advanced
            continue
        match text[cursor]:
            case "(":
                scan.depth += 1
            case ")":
                scan.depth -= 1
                if scan.depth == 0:
                    return cursor + 1
            case _:
                pass
        cursor += 1
    return len(text)


def arithmetic_end(text: str, index: int) -> int:
    """Return the index after an arithmetic expansion at *index*.

    Parameters
    ----------
    text : str
        Shell text containing a ``$((...))`` expansion.
    index : int
        Index of the ``$`` that opens the expansion.

    Returns
    -------
    int
        The index immediately after the closing ``))``, or ``len(text)`` when
        the expansion is unterminated. Parentheses inside quotes, comments, and
        substitutions do not change the expansion's nesting depth; a nested
        command substitution is consumed through its own closing parenthesis
        before the arithmetic scanner resumes.
    """
    return _scan_arithmetic(text, index + 3)


def arithmetic_command_end(text: str, index: int) -> int:
    """Return the index after an arithmetic command at *index*.

    Parameters
    ----------
    text : str
        Shell text containing a ``((...))`` arithmetic command.
    index : int
        Index of the first ``(`` of the opening ``((``.

    Returns
    -------
    int
        The index immediately after the closing ``))``, or ``len(text)`` when
        the command is unterminated. ``<<`` inside an arithmetic command is a
        shift, not a heredoc opener, so no heredoc body is queued here.
    """
    return _scan_arithmetic(text, index + 2)


_ARITHMETIC_WORD_STOP = " \t\r\n;&|()<>"


def blank_arithmetic_comments(chunk: str) -> str:
    """Blank shell comments inside an arithmetic expansion."""
    cleaned: list[str] = []
    word_start, quote, index = False, "", 0
    while index < len(chunk):
        quote, word_start, index = _arithmetic_step(
            (quote, word_start, index), chunk, cleaned
        )
    return "".join(cleaned)


def _arithmetic_step(
    state: tuple[str, bool, int], chunk: str, cleaned: list[str]
) -> tuple[str, bool, int]:
    """Apply one arithmetic scan step and return the new state."""
    quote, word_start, index = state
    char = chunk[index]
    if quote:
        index = _copy_arithmetic_quoted(chunk, index, cleaned, quote)
        return ("" if char == quote else quote), False, index
    if char == "\\" and index + 1 < len(chunk):
        word_start = _copy_arithmetic_escape(
            chunk, index, cleaned, word_start=word_start
        )
        return quote, word_start, index + 2
    if char in "'\"":
        cleaned.append(char)
        return char, False, index + 1
    if char == "#" and word_start:
        newline = chunk.find("\n", index)
        return quote, True, (len(chunk) if newline == -1 else newline)
    cleaned.append(char)
    return quote, char in _ARITHMETIC_WORD_STOP, index + 1


def _copy_arithmetic_quoted(
    chunk: str, index: int, cleaned: list[str], quote: str
) -> int:
    """Copy one quoted arithmetic character and return the next index."""
    char = chunk[index]
    cleaned.append(char)
    index += 1
    if char == "\\" and quote == '"':
        return _copy_escaped(chunk, index, cleaned)
    return index


def _copy_arithmetic_escape(
    chunk: str, index: int, cleaned: list[str], *, word_start: bool
) -> bool:
    """Copy an escaped arithmetic character and return the new word-start state."""
    cleaned.append(chunk[index : index + 2])
    return chunk[index + 1] == "\n" and word_start


def _copy_escaped(chunk: str, index: int, cleaned: list[str]) -> int:
    """Copy one escaped character when present and return the next index."""
    if index < len(chunk):
        cleaned.append(chunk[index])
        return index + 1
    return index
