#!/usr/bin/env python3
"""Detect a complete fenced code block in a function's documentation lines.

A public API function documents its example in a fenced block. This module
answers only that question, so the Rust source scanner in
``doc_examples_parsing`` can stay focused on item and re-export structure.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

FENCE_RE = re.compile(r"^ {0,3}(?P<fence>`{3,}|~{3,})(?P<info>.*)$")
CLOSING_FENCE_RE = re.compile(r"^ {0,3}(?P<fence>`{3,}|~{3,})\s*$")


def has_fenced_example(docs: cabc.Sequence[str]) -> bool:
    """Return ``True`` when *docs* contains a complete, non-empty fenced block.

    Returns
    -------
    bool
        Whether some opening fence has a matching closing fence, with at least
        one body line between them.
    """
    lines = list(docs)
    index = 0
    while index < len(lines):
        opening = FENCE_RE.match(lines[index])
        index += 1
        if opening is None:
            continue
        fence = opening.group("fence")
        if fence.startswith("`") and "`" in opening.group("info"):
            # A backtick fence's info string cannot contain backticks. A line
            # such as ```value``` is an inline span, not an opening fence.
            continue
        end, has_content = _scan_block(lines, index, fence)
        if has_content:
            return True
        if end is None:
            return False
        # The block was empty; resume after it in case a later one is complete.
        index = end
    return False


def _scan_block(
    lines: cabc.Sequence[str], start: int, opening: str
) -> tuple[int | None, bool]:
    """Scan one fenced block, returning its close index and whether it has body.

    A fence line that does not match the opening character and minimum length
    is literal body content, not a close, so it counts towards ``has_content``.

    Returns
    -------
    tuple[int | None, bool]
        The index of the line after the closing fence (or ``None`` if the block
        never closes) and whether any body content appeared before it.
    """
    character = opening[0]
    length = len(opening)
    has_content = False
    for offset, line in enumerate(lines[start:], start):
        closing = CLOSING_FENCE_RE.match(line)
        if closing is not None:
            candidate = closing.group("fence")
            if candidate[0] == character and len(candidate) >= length:
                return offset + 1, has_content
            # A shorter or different fence is literal body text.
            has_content = True
            continue
        if line.strip():
            has_content = True
    return None, False
