"""Command-substitution parsing for shell command linting.

The shell matcher treats text inside quotes and unquoted heredoc bodies as data,
but command substitutions inside those regions still execute. These helpers
extract their bodies so the scanner can search them for forbidden commands.
"""

import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc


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


def backtick_end(text: str, start: int) -> int:
    """Return the closing backtick index, or -1 when unclosed."""
    index = start
    while index < len(text):
        if text[index] == "\\":
            index += 2
            continue
        if text[index] == "`":
            return index
        index += 1
    return -1


def _paren_skip(text: str, index: int) -> int | None:
    """Return the next index when *index* starts a quoted or escaped span."""
    char = text[index]
    if char == "\\":
        return index + 2
    if char in "'\"":
        return _skip_quoted(text, index, char)
    if char == "`":
        end = backtick_end(text, index + 1)
        return len(text) if end == -1 else end + 1
    return None


def _paren_step(text: str, index: int, depth: int) -> tuple[str, int, int] | None:
    """Advance across one token while matching parentheses."""
    skipped = _paren_skip(text, index)
    if skipped is not None:
        return "skip", skipped, depth
    depth += text[index] == "("
    depth -= text[index] == ")"
    if depth == 0:
        return "close", index, 0
    return "skip", index + 1, depth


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


def _comment_start(text: str, index: int) -> bool:
    """Report whether *index* begins a shell comment."""
    if text[index] != "#":
        return False
    position = _effective_previous(text, index)
    if position < 0:
        return True
    return text[position] in " \t\r\n;&|()<>" and not _escaped_at(text, position)


def matching_paren(text: str, start: int) -> tuple[str, int] | None:
    """Return a parenthesized command-substitution body and next index."""
    depth, index = 1, start
    while index < len(text):
        if _comment_start(text, index):
            newline = text.find("\n", index)
            index = len(text) if newline == -1 else newline
            continue
        step = _paren_step(text, index, depth)
        if step is None:
            return None
        if step[0] == "close":
            return text[start:index], index + 1
        _, index, depth = step
    return None


def substitution_bodies(text: str) -> list[str]:
    """Return command-substitution bodies executed in *text*."""
    bodies: list[str] = []
    index = 0
    while index < len(text):
        if text[index] == "\\":
            index += 2
            continue
        captured = _capture_substitution(text, index)
        if captured is None:
            index += 1
            continue
        body, index = captured
        if body is not None:
            bodies.append(body)
    return bodies


def _capture_substitution(text: str, index: int) -> tuple[str | None, int] | None:
    """Capture a substitution at *index*, or return None for ordinary text."""
    if text.startswith("$(", index):
        captured = matching_paren(text, index + 2)
        return captured if captured is not None else (None, index + 1)
    if text[index] == "`":
        end = backtick_end(text, index + 1)
        if end != -1:
            return text[index + 1 : end], end + 1
    return None


def substitution_forms(text: str, neutralize: cabc.Callable[[str], str]) -> str:
    """Return executable views of every command substitution in *text*."""
    return "".join(f"({neutralize(body)})" for body in substitution_bodies(text))


def _dquote_step(text: str, index: int) -> int:
    """Advance one double-quoted token and return the next index."""
    char = text[index]
    if char == "\\":
        return index + 2
    if char == "$" and text.startswith("$(", index):
        captured = matching_paren(text, index + 2)
        if captured is not None:
            return captured[1]
    if char == "`":
        end = backtick_end(text, index + 1)
        return len(text) if end == -1 else end + 1
    return index + 1


def _dquote_end(text: str, start: int) -> int:
    """Return the closing double quote index, skipping substitutions."""
    index = start
    while index < len(text) and text[index] != '"':
        index = _dquote_step(text, index)
    return index


def neutralize_text(
    text: str,
    neutralize: cabc.Callable[[str], str],
    targets: frozenset[str],
) -> str:
    """Neutralize quoted spans in an already-scanned fragment."""
    out: list[str] = []
    index = 0
    while index < len(text):
        char = text[index]
        if char not in "'\"":
            out.append(char)
            index += 1
            continue
        end = _quote_end(text, index)
        adjacent = _is_adjacent(text, index, end)
        span = _QuoteSpan(
            value=text[index + 1 : end],
            quote=char,
            neutralize=neutralize,
            targets=targets,
            adjacent=adjacent,
        )
        out.append(_neutralize_span(span))
        index = min(end + 1, len(text))
    return "".join(out)


def _is_adjacent(text: str, start: int, end: int) -> bool:
    """Report whether the quote at *start* forms part of a shell word."""
    before = text[start - 1] if start > 0 else ""
    after = text[end + 1] if end + 1 < len(text) else ""
    return _word_char(before) or _word_char(after)


def _word_char(char: str) -> bool:
    """Report whether *char* can continue a shell word next to a quote."""
    return bool(char) and char not in " \t\n;&|()<>="


def _quote_end(text: str, index: int) -> int:
    """Return the closing quote index for the quote at *index*."""
    if text[index] == '"':
        return _dquote_end(text, index + 1)
    end = text.find("'", index + 1)
    return len(text) if end == -1 else end


class _QuoteSpan(typ.NamedTuple):
    """Parameters describing one quoted shell span."""

    value: str
    quote: str
    neutralize: cabc.Callable[[str], str]
    targets: frozenset[str]
    adjacent: bool


def _neutralize_span(span: _QuoteSpan) -> str:
    """Keep executable command words while blanking quoted data."""
    if span.value in span.targets:
        return span.value
    if span.quote == '"':
        forms = substitution_forms(span.value, span.neutralize)
        if forms:
            return "_" + f" {forms}"
    if span.adjacent:
        return "".join("_" if char in " \t\n;&|()<>" else char for char in span.value)
    return "_"
