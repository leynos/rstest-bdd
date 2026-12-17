#!/usr/bin/env python3
"""Flatten Rust ``use`` trees into module paths and item names.

The documentation checker must know which names a ``pub use`` statement
exports, including aliases and nested braces. This module owns that text-level
parsing; resolution of the resulting paths to source files lives in
``doc_examples_parsing``.
"""

import re
import typing as typ

ALIAS_RE = re.compile(r"\s+as\s+")
ALIAS_PART_COUNT = 2


class UseTarget(typ.NamedTuple):
    """One item named by a ``use`` tree."""

    module: tuple[str, ...]
    name: str
    alias: str | None


def split_top_level(text: str) -> list[str]:
    """Split *text* on commas that are not inside braces."""
    parts: list[str] = []
    current: list[str] = []
    depth = 0
    for character in text:
        match character:
            case "{":
                depth += 1
                current.append(character)
            case "}":
                depth -= 1
                current.append(character)
            case "," if depth == 0:
                parts.append("".join(current))
                current = []
            case _:
                current.append(character)
    parts.append("".join(current))
    return parts


def parse_use_leaf(element: str, prefix: tuple[str, ...]) -> UseTarget | None:
    """Parse one leaf of a ``use`` tree, returning ``None`` when it is empty."""
    body = element.strip()
    if not body:
        return None
    parts = ALIAS_RE.split(body, maxsplit=1)
    segments = tuple(part.strip() for part in parts[0].split("::") if part.strip())
    if not segments:
        return None
    alias = parts[1].strip() if len(parts) == ALIAS_PART_COUNT else None
    return UseTarget(module=prefix + segments[:-1], name=segments[-1], alias=alias)


def parse_use_tree(text: str, prefix: tuple[str, ...] = ()) -> list[UseTarget]:
    """Parse a braced or plain ``use`` tree into its item targets."""
    targets: list[UseTarget] = []
    body = text.strip().rstrip(";").strip()
    if "{" not in body:
        leaf = parse_use_leaf(body, prefix)
        return [] if leaf is None else [leaf]
    head, _, rest = body.partition("{")
    braced = rest.rsplit("}", 1)[0]
    head_segments = tuple(
        segment.strip()
        for segment in head.strip().rstrip(":").split("::")
        if segment.strip()
    )
    for element in split_top_level(braced):
        targets.extend(parse_use_tree(element, prefix + head_segments))
    return targets
