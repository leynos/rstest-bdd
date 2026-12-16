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
    """Return ``True`` when *docs* contains a complete fenced code block.

    Returns
    -------
    bool
        Whether an opening fence has a matching closing fence of the same
        character and at least the same length.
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
        return _has_closing_fence(lines, index, fence)
    return False


def _has_closing_fence(lines: cabc.Sequence[str], start: int, opening: str) -> bool:
    """Return ``True`` when *opening* has a non-empty body and a matching close."""
    character = opening[0]
    length = len(opening)
    has_content = False
    for line in lines[start:]:
        closing = CLOSING_FENCE_RE.match(line)
        if closing is not None:
            candidate = closing.group("fence")
            if candidate[0] == character and len(candidate) >= length:
                # An empty block shows neither usage nor outcome; reject it.
                return has_content
            continue
        if line.strip():
            has_content = True
    return False
