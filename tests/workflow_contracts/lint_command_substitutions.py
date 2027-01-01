"""Command-substitution parsing for shell command linting.

The shell matcher treats text inside quotes and unquoted heredoc bodies as data,
but command substitutions inside those regions still execute. These helpers
extract their bodies so the scanner can search them for forbidden commands.
"""

import typing as typ

from lint_command_heredoc import HeredocOpener, heredoc_body_end, heredoc_opener
from lint_command_parens import (
    arithmetic_end,
    backtick_end,
    comment_start,
    line_end,
    paren_step,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def _heredoc_at(text: str, index: int) -> tuple[HeredocOpener | None, int]:
    """Return a heredoc opener at *index* when it starts a ``<<`` token."""
    if text[index] != "<":
        return None, index
    return heredoc_opener(text, index)


def _skip_heredoc_bodies(text: str, index: int, pending: list[HeredocOpener]) -> int:
    """Skip queued heredoc bodies and return the next index."""
    for opener in pending:
        end = heredoc_body_end(text, index, opener)
        if end is None:
            pending.clear()
            return len(text)
        index = end
    pending.clear()
    return index


def matching_paren(text: str, start: int) -> tuple[str, int] | None:
    """Match a command-substitution parenthesis starting at *start*.

    Parameters
    ----------
    text : str
        Shell text containing the substitution.
    start : int
        Index of the first body character, immediately after the opening
        ``$(``; it is not the index of the ``$`` or ``(``.

    Returns
    -------
    tuple[str, int] | None
        The body between ``$(`` and its matching ``)``, and the index of the
        character after the closing ``)``. Returns ``None`` when the closing
        parenthesis is missing.

    Notes
    -----
    Parentheses inside quotes, escapes, backtick substitutions, arithmetic
    expansions, comments, and heredoc bodies do not change the nesting depth.
    A heredoc opener queues its body, which is skipped line by line at the
    next newline so a ``)`` in heredoc data cannot close the substitution.
    """
    depth, index = 1, start
    pending: list[HeredocOpener] = []
    while index < len(text):
        if comment_start(text, index):
            index = line_end(text, index)
            continue
        if text[index] == "\n" and pending:
            index = _skip_heredoc_bodies(text, index + 1, pending)
            continue
        if text.startswith("$((", index):
            index = arithmetic_end(text, index)
            continue
        opener, end = _heredoc_at(text, index)
        if opener is not None:
            pending.append(opener)
            index = end
            continue
        step = paren_step(text, index, depth)
        if step[0] == "close":
            return text[start:index], index + 1
        _, index, depth = step
    return None


def substitution_bodies(text: str) -> list[str]:
    """Return command-substitution bodies executed in *text*.

    Parameters
    ----------
    text : str
        Shell text to scan. Quotes are not treated as data here because an
        unquoted heredoc body and an arithmetic expansion can both contain
        executable substitutions; only backslash escapes are skipped.

    Returns
    -------
    list[str]
        Each substitution body in source order, with the ``$(`` and matching
        ``)`` or the backticks removed. Nested substitutions remain inside
        their parent body and are returned when that body is scanned again.
    """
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


def dollar_substitution_end(text: str, index: int) -> int | None:
    """Return the index after a ``$(...)`` substitution opening at *index*.

    Parameters
    ----------
    text : str
        Shell text containing the substitution.
    index : int
        Index of the ``$`` that opens the candidate substitution.

    Returns
    -------
    int | None
        The index of the character immediately after the matching ``)``, or
        ``None`` when *index* does not open a ``$(`` or the ``)`` is missing.
        A ``$((`` arithmetic expansion is left for the scanner to copy, so it
        also returns ``None`` here.
    """
    if not text.startswith("$(", index) or text.startswith("$((", index):
        return None
    captured = matching_paren(text, index + 2)
    return captured[1] if captured is not None else None


def substitution_form(body: str, neutralize: cabc.Callable[[str], str]) -> str:
    """Return the executable view of one command-substitution *body*.

    Parameters
    ----------
    body : str
        Raw text between the substitution delimiters.
    neutralize : collections.abc.Callable[[str], str]
        Callable that blanks quotes and comments in the extracted body.

    Returns
    -------
    str
        A leading command separator, the neutralized body, and a trailing inert
        word. No closing parenthesis is emitted: the substitution terminator
        must not be treated as a command boundary for the containing command's
        later arguments.
    """
    return f"; {neutralize(body)} _"


def substitution_forms(text: str, neutralize: cabc.Callable[[str], str]) -> str:
    """Return executable views of every command substitution in *text*.

    Parameters
    ----------
    text : str
        Shell text to scan for substitutions.
    neutralize : collections.abc.Callable[[str], str]
        Callable that blanks quotes and comments in one extracted body.

    Returns
    -------
    str
        For each substitution, a leading separator, the neutralized body, and a
        trailing inert word. The separator puts the body at a command boundary;
        the trailing word stops the containing command's later arguments from
        becoming another command, and no closing parenthesis is emitted so the
        substitution terminator is not mistaken for a command boundary.
    """
    return "".join(
        substitution_form(body, neutralize) for body in substitution_bodies(text)
    )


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
    """Neutralize quoted spans in an already-scanned fragment.

    Parameters
    ----------
    text : str
        Scanned shell fragment whose comments and heredoc bodies are blank.
    neutralize : collections.abc.Callable[[str], str]
        Callable that blanks quotes and comments in an extracted substitution
        body.
    targets : frozenset[str]
        Exact quoted words that remain executable command words, such as
        ``make``, ``lint``, and ``typecheck``.

    Returns
    -------
    str
        *text* with each quoted span replaced by ``_``, or kept when its value
        is in *targets*. A quoted span adjacent to another word keeps its
        characters while its shell separators become ``_``, so ``make li'nt'``
        still reads as ``make lint`` while ``printf note"; make lint;"`` stays
        inside the argument word. Command substitutions inside double quotes
        are replaced by their executable forms.
    """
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
    forms = substitution_forms(span.value, span.neutralize)
    if span.quote == '"' and forms:
        return "_" + f" {forms}"
    if span.adjacent:
        return "".join("_" if char in " \t\n;&|()<>" else char for char in span.value)
    return "_"
