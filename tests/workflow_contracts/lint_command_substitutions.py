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


def matching_paren(text: str, start: int) -> tuple[str, int] | None:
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
        out.append(_neutralize_span(text[index + 1 : end], char, neutralize, targets))
        index = min(end + 1, len(text))
    return "".join(out)


def _quote_end(text: str, index: int) -> int:
    """Return the closing quote index for the quote at *index*."""
    if text[index] == '"':
        return _dquote_end(text, index + 1)
    end = text.find("'", index + 1)
    return len(text) if end == -1 else end


def _neutralize_span(
    value: str,
    quote: str,
    neutralize: cabc.Callable[[str], str],
    targets: frozenset[str],
) -> str:
    """Keep executable command words while blanking quoted data."""
    if value in targets:
        return value
    if quote == '"':
        forms = substitution_forms(value, neutralize)
        return "_" + (f" {forms}" if forms else "")
    return "_"
