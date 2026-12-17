#!/usr/bin/env python3
"""Mask Rust source text so block braces can be counted structurally.

A checker that reads Rust as text must not treat a brace inside a string, a
character literal, or a comment as opening or closing a block. This module
replaces those spans with spaces while preserving newlines, so ``{`` and ``}``
left in the masked text describe block structure. ``doc_examples_parsing`` uses
the result to collect only module-scope items, and needs to know which lines
begin inside a comment or a literal so it can ignore lookalike documentation.
"""

import re
import typing as typ

RAW_STRING_RE = re.compile(r"(?:b|c)?r(?P<hashes>#{0,255})\"")


class CommentState(typ.NamedTuple):
    """Position and nesting depth while masking a block comment."""

    index: int
    depth: int
    line: int


class OpaqueLines(typ.NamedTuple):
    """Zero-based line indices whose content begins inside an opaque span."""

    comment: set[int]
    literal: set[int]
    comment_start: set[int]


class LiteralSpan(typ.NamedTuple):
    """A literal's source range and the line set that records it."""

    chars: list[str]
    text: str
    start: int
    end: int
    lines: set[int]

    def blank_and_record(self) -> None:
        """Blank the span, keeping line breaks, and record its inner lines."""
        _blank_range(self.chars, self.text, self.start, self.end)
        first = self.text.count("\n", 0, self.start) + 1
        last = self.text.count("\n", 0, self.end)
        self.lines.update(range(first, last + 1))


def mask_source(text: str) -> str:
    """Blank comments and string or character literals in *text*.

    Returns
    -------
    str
        *text* with comments and literal contents replaced by spaces. Newlines
        are preserved so line numbers and block braces remain meaningful.
    """
    return mask_source_with_opaque_lines(text)[0]


def mask_source_with_opaque_lines(text: str) -> tuple[str, OpaqueLines]:
    """Mask *text* and report the lines that begin inside an opaque span.

    Returns
    -------
    tuple[str, OpaqueLines]
        The masked text and the line indices that begin inside an ordinary
        block comment or a string or character literal. A ``///``-looking line
        in either set is span content, not documentation for the next item.
    """
    chars = list(text)
    lines = OpaqueLines(comment=set(), literal=set(), comment_start=set())
    index = 0
    while index < len(text):
        index = _mask_token(chars, text, index, lines)
    return "".join(chars), lines


def mask_comments(text: str) -> str:
    """Blank only ``//`` and ``/* ... */`` comments in *text*.

    Literals are left intact, so a caller that must find string literals in an
    attribute can skip commented lookalikes without losing the literal bytes.
    Newlines and character offsets are preserved.

    Returns
    -------
    str
        *text* with comment content replaced by spaces.
    """
    chars = list(text)
    lines = OpaqueLines(comment=set(), literal=set(), comment_start=set())
    index = 0
    while index < len(text):
        index = _mask_comment_token(chars, text, index, lines)
    return "".join(chars)


def _mask_comment_token(
    chars: list[str], text: str, index: int, lines: OpaqueLines
) -> int:
    """Mask a comment at *index*, or step over a literal, else advance one."""
    if text.startswith("//", index):
        return _mask_line_comment(chars, text, index)
    if text.startswith("/*", index):
        return _mask_block_comment(chars, text, index, lines)
    # Step over a literal whole so a `//` or `/*` inside it is not a comment.
    if RAW_STRING_RE.match(text, index) is not None:
        return _skip_raw_string(text, index)
    if text[index] == '"':
        return _skip_quoted(text, index)
    if text[index] == "'":
        return _skip_char(text, index)
    return index + 1


def _skip_raw_string(text: str, start: int) -> int:
    """Return the index after the raw string at *start*, unmasked."""
    raw = RAW_STRING_RE.match(text, start)
    if raw is None:
        return start + 1
    end = text.find('"' + raw.group("hashes"), raw.end())
    return len(text) if end == -1 else end + len(raw.group("hashes")) + 1


def _skip_quoted(text: str, start: int) -> int:
    """Return the index after the quoted literal at *start*, unmasked."""
    index = start + 1
    while index < len(text):
        if text[index] == "\\" and index + 1 < len(text):
            index += 2
            continue
        if text[index] == '"':
            return index + 1
        index += 1
    return index


def _skip_char(text: str, start: int) -> int:
    """Return the index after a character literal or lifetime, unmasked."""
    after = start + 1
    if after < len(text) and text[after] == "\\":
        end = _closing_quote(text, after)
        return len(text) if end is None else end + 1
    if after + 1 < len(text) and text[after + 1] == "'":
        return after + 2
    return after


def _mask_token(chars: list[str], text: str, index: int, lines: OpaqueLines) -> int:
    """Mask the token at *index*, returning the index after it."""
    if text.startswith("//", index):
        return _mask_line_comment(chars, text, index)
    if text.startswith("/*", index):
        return _mask_block_comment(chars, text, index, lines)
    if RAW_STRING_RE.match(text, index) is not None:
        return _mask_raw_string(chars, text, index, lines.literal)
    if text[index] == '"':
        return _mask_quoted(chars, text, index, lines.literal)
    if text[index] == "'":
        return _mask_char(chars, text, index, lines.literal)
    return index + 1


def _mask_line_comment(chars: list[str], text: str, start: int) -> int:
    """Blank a line comment, returning the index of its newline."""
    index = start
    while index < len(text) and text[index] != "\n":
        chars[index] = " "
        index += 1
    return index


def _mask_block_comment(
    chars: list[str], text: str, start: int, lines: OpaqueLines
) -> int:
    """Blank a possibly nested block comment, returning the next index."""
    state = CommentState(index=start, depth=0, line=text.count("\n", 0, start))
    lines.comment.add(state.line)
    lines.comment_start.add(state.line)
    while state.index < len(text):
        state = _step_comment(chars, text, state, lines.comment)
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
    chars: list[str], text: str, start: int, literal_lines: set[int]
) -> int:
    """Blank a raw string, returning the index after its closing delimiter."""
    raw = RAW_STRING_RE.match(text, start)
    if raw is None:
        return start + 1
    closing = '"' + raw.group("hashes")
    end = text.find(closing, raw.end())
    end = len(text) if end == -1 else end + len(closing)
    span = LiteralSpan(chars, text, start, end - 1, literal_lines)
    span.blank_and_record()
    return end


def _mask_quoted(
    chars: list[str], text: str, start: int, literal_lines: set[int]
) -> int:
    """Blank a quoted literal with escapes, returning the next index."""
    index = start + 1
    length = len(text)
    while index < length:
        if text[index] == "\\" and index + 1 < length:
            index += 2
            continue
        if text[index] == '"':
            break
        index += 1
    end = min(index, length - 1)
    LiteralSpan(chars, text, start, end, literal_lines).blank_and_record()
    return end + 1


def _mask_char(chars: list[str], text: str, start: int, literal_lines: set[int]) -> int:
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
        LiteralSpan(chars, text, start, end, literal_lines).blank_and_record()
        return end + 1
    if after + 1 < length and text[after + 1] == "'":
        _blank_range(chars, text, start, after + 1)
        return after + 2
    # A lifetime such as `'a`; it contains no brace and needs no masking.
    return after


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


def _blank_range(chars: list[str], text: str, start: int, end: int) -> None:
    """Blank *text* from *start* through *end* inclusive, keeping line breaks."""
    for position in range(start, end + 1):
        if text[position] != "\n":
            chars[position] = " "


def brace_delta(masked_line: str) -> int:
    """Return the net block-brace change on a masked source line."""
    return masked_line.count("{") - masked_line.count("}")
