#!/usr/bin/env python3
"""Mask Rust source text so block braces can be counted structurally.

A checker that reads Rust as text must not treat a brace inside a string, a
character literal, or a comment as opening or closing a block. This module
replaces those spans with spaces while preserving newlines, so ``{`` and ``}``
left in the masked text describe block structure. ``doc_examples_parsing`` uses
the result to collect only module-scope items.
"""

import re

RAW_STRING_RE = re.compile(r"(?:b|c)?r(?P<hashes>#{0,255})\"")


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
    length = len(text)
    while index < length:
        if text.startswith("//", index):
            while index < length and text[index] != "\n":
                chars[index] = " "
                index += 1
            continue
        if text.startswith("/*", index):
            index = _mask_block_comment(chars, text, index, block_lines)
            continue
        if (raw := RAW_STRING_RE.match(text, index)) is not None:
            index = _mask_raw_string(chars, text, index, raw)
            continue
        if text[index] == '"':
            index = _mask_quoted(chars, text, index, '"')
            continue
        if text[index] == "'":
            index = _mask_char(chars, text, index)
            continue
        index += 1
    return "".join(chars), block_lines


def _mask_block_comment(
    chars: list[str], text: str, start: int, block_lines: set[int]
) -> int:
    """Blank a possibly nested block comment, returning the next index."""
    index = start
    depth = 0
    length = len(text)
    line = text.count("\n", 0, start)
    block_lines.add(line)
    while index < length:
        if text.startswith("/*", index):
            depth += 1
            chars[index] = chars[index + 1] = " "
            index += 2
        elif text.startswith("*/", index):
            depth -= 1
            chars[index] = chars[index + 1] = " "
            index += 2
        else:
            if text[index] == "\n":
                line += 1
                if depth:
                    block_lines.add(line)
            else:
                chars[index] = " "
            index += 1
        if depth == 0:
            break
    return index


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
            chars[index] = " "
            # Preserve a line feed in a string continuation, so masked text
            # keeps the source's line count.
            if text[index + 1] != "\n":
                chars[index + 1] = " "
            index += 2
        elif text[index] == quote:
            chars[index] = " "
            return index + 1
        else:
            if text[index] != "\n":
                chars[index] = " "
            index += 1
    return index


def _mask_char(chars: list[str], text: str, start: int) -> int:
    """Blank a character literal, leaving a lifetime untouched."""
    length = len(text)
    after = start + 1
    if after >= length:
        return length
    if text[after] == "\\":
        index = after
        while index < length:
            if text[index] == "\\":
                index += 2
                continue
            if text[index] == "'":
                for position in range(start, index + 1):
                    chars[position] = " "
                return index + 1
            index += 1
        return length
    if after + 1 < length and text[after + 1] == "'":
        chars[start] = chars[after] = chars[after + 1] = " "
        return after + 2
    # A lifetime such as `'a`; it contains no brace and needs no masking.
    return after


def brace_delta(masked_line: str) -> int:
    """Return the net block-brace change on a masked source line."""
    return masked_line.count("{") - masked_line.count("}")
