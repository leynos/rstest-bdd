#!/usr/bin/env python3
"""Mask Rust source text so block braces can be counted structurally.

A checker that reads Rust as text must not treat a brace inside a string, a
character literal, or a comment as opening or closing a block. This module
replaces those spans with spaces while preserving newlines, so ``{`` and ``}``
left in the masked text describe block structure. ``doc_examples_parsing`` uses
the result to collect only module-scope items.
"""

import re
import typing as typ

RAW_STRING_RE = re.compile(r"(?:b|c)?r(?P<hashes>#{0,255})\"")


class CommentState(typ.NamedTuple):
    """Position and nesting depth while masking a block comment."""

    index: int
    depth: int
    line: int


def mask_source(text: str) -> str:
    """Blank comments and string or character literals in *text*.

    Returns
    -------
    str
        *text* with comments and literal contents replaced by spaces. Newlines
        are preserved so line numbers and block braces remain meaningful.
    """
    return mask_source_with_block_lines(text)[0]


def mask_source_with_block_lines(text: str) -> tuple[str, set[int]]:
    """Mask *text* and report the lines that begin inside a block comment.

    Returns
    -------
    tuple[str, set[int]]
        The masked text and the zero-based line indices whose content lies
        inside an ordinary block comment. A ``///``-looking line in that set is
        comment content, not documentation attached to the next item.
    """
    chars = list(text)
    block_lines: set[int] = set()
    index = 0
    while index < len(text):
        index = _mask_token(chars, text, index, block_lines)
    return "".join(chars), block_lines


def _mask_token(chars: list[str], text: str, index: int, block_lines: set[int]) -> int:
    """Mask the token at *index*, returning the index after it."""
    if text.startswith("//", index):
        return _mask_line_comment(chars, text, index)
    if text.startswith("/*", index):
        return _mask_block_comment(chars, text, index, block_lines)
    if (raw := RAW_STRING_RE.match(text, index)) is not None:
        return _mask_raw_string(chars, text, index, raw)
    if text[index] == '"':
        return _mask_quoted(chars, text, index, '"')
    if text[index] == "'":
        return _mask_char(chars, text, index)
    return index + 1


def _mask_line_comment(chars: list[str], text: str, start: int) -> int:
    """Blank a line comment, returning the index of its newline."""
    index = start
    while index < len(text) and text[index] != "\n":
        chars[index] = " "
        index += 1
    return index


def _mask_block_comment(
    chars: list[str], text: str, start: int, block_lines: set[int]
) -> int:
    """Blank a possibly nested block comment, returning the next index."""
    state = CommentState(index=start, depth=0, line=text.count("\n", 0, start))
    block_lines.add(state.line)
    while state.index < len(text):
        state = _step_comment(chars, text, state, block_lines)
        if state.depth == 0:
            break
    return state.index


def _step_comment(
    chars: list[str], text: str, state: CommentState, block_lines: set[int]
) -> CommentState:
    """Consume one token of a block comment, returning the updated state."""
    index = state.index
    if text.startswith("/*", index):
        chars[index] = chars[index + 1] = " "
        return CommentState(index + 2, state.depth + 1, state.line)
    if text.startswith("*/", index):
        chars[index] = chars[index + 1] = " "
        return CommentState(index + 2, state.depth - 1, state.line)
    if text[index] == "\n":
        state = CommentState(index + 1, state.depth, state.line + 1)
        if state.depth:
            block_lines.add(state.line)
        return state
    chars[index] = " "
    return CommentState(index + 1, state.depth, state.line)


def _mask_raw_string(
    chars: list[str], text: str, start: int, raw: re.Match[str]
) -> int:
    """Blank a raw string, returning the index after its closing delimiter."""
    closing = '"' + raw.group("hashes")
    end = text.find(closing, raw.end())
    end = len(text) if end == -1 else end + len(closing)
    for position in range(start, end):
        if text[position] != "\n":
            chars[position] = " "
    return end


def _mask_quoted(chars: list[str], text: str, start: int, quote: str) -> int:
    """Blank a quoted literal with escapes, returning the next index."""
    chars[start] = " "
    index = start + 1
    length = len(text)
    while index < length:
        if text[index] == "\\" and index + 1 < length:
            index = _mask_escape(chars, text, index)
            continue
        if text[index] == quote:
            chars[index] = " "
            return index + 1
        if text[index] != "\n":
            chars[index] = " "
        index += 1
    return index


def _mask_escape(chars: list[str], text: str, index: int) -> int:
    """Blank an escape pair, preserving a line feed in a continuation."""
    chars[index] = " "
    if text[index + 1] != "\n":
        chars[index + 1] = " "
    return index + 2


def _mask_char(chars: list[str], text: str, start: int) -> int:
    r"""Blank a character literal, leaving a lifetime untouched.

    A malformed literal can span a newline, for example ``'\`` followed by a
    line break and a closing quote. Blanking must not swallow that break: the
    masked text keeps every line so block depth and item ownership stay aligned
    with the original source.

    Returns
    -------
    int
        The index after the literal, or after the lifetime's character.
    """
    length = len(text)
    after = start + 1
    if after >= length:
        return length
    if text[after] == "\\":
        end = _closing_quote(text, after)
        if end is None:
            return length
        _blank_range(chars, text, start, end)
        return end + 1
    if after + 1 < length and text[after + 1] == "'":
        _blank_range(chars, text, start, after + 1)
        return after + 2
    # A lifetime such as `'a`; it contains no brace and needs no masking.
    return after


def _blank_range(chars: list[str], text: str, start: int, end: int) -> None:
    """Blank *text* from *start* through *end* inclusive, keeping line breaks."""
    for position in range(start, end + 1):
        if text[position] != "\n":
            chars[position] = " "


def _closing_quote(text: str, start: int) -> int | None:
    """Return the index of the quote closing an escaped character literal."""
    index = start
    length = len(text)
    while index < length:
        if text[index] == "\\":
            index += 2
            continue
        if text[index] == "'":
            return index
        index += 1
    return None


def brace_delta(masked_line: str) -> int:
    """Return the net block-brace change on a masked source line."""
    return masked_line.count("{") - masked_line.count("}")
