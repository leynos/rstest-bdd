"""Command-substitution parsing for shell command linting.

The shell matcher treats text inside quotes and unquoted heredoc bodies as data,
but command substitutions inside those regions still execute. These helpers
extract their bodies so the scanner can search them for forbidden commands.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

QUOTED = re.compile(r"""(?s)'(?:[^']*)'|"(?:\\.|[^"\\])*" """.strip())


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


def _paren_step(text: str, index: int, depth: int) -> tuple[str, int, int] | None:
    """Advance across one token while matching parentheses."""
    char = text[index]
    if char == "\\":
        return "skip", index + 2, depth
    if char in "'\"":
        return "skip", _skip_quoted(text, index, char), depth
    if char == "`":
        end = backtick_end(text, index + 1)
        return "skip", len(text) if end == -1 else end + 1, depth
    depth += char == "("
    depth -= char == ")"
    if depth == 0:
        return "close", index, 0
    return "skip", index + 1, depth


def _matching_paren(text: str, start: int) -> tuple[str, int] | None:
    """Return a parenthesized command-substitution body and next index."""
    depth, index = 1, start
    while index < len(text):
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
        captured = _matching_paren(text, index + 2)
        return captured if captured is not None else (None, index + 1)
    if text[index] == "`":
        end = backtick_end(text, index + 1)
        if end != -1:
            return text[index + 1 : end], end + 1
    return None


def substitution_forms(text: str, neutralize: cabc.Callable[[str], str]) -> str:
    """Return executable views of every command substitution in *text*."""
    return "".join(f"({neutralize(body)})" for body in substitution_bodies(text))


def neutralize_quotes(
    match: re.Match[str],
    neutralize: cabc.Callable[[str], str],
    targets: frozenset[str],
) -> str:
    """Keep quoted command words, blanking quoted text but not substitutions."""
    token = match.group(0)
    if token[0] == "'":
        return "_"
    value = token[1:-1]
    if value in targets:
        return value
    forms = substitution_forms(value, neutralize)
    return "_" + forms if forms else "_"
