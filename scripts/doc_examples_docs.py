#!/usr/bin/env python3
"""Recover Rust documentation text from its attribute and comment forms.

Rust gives ``///`` lines, ``/** ... */`` blocks, and ``#[doc = "..."]``
attributes the same meaning. The scanner reads masked text to find items, so
this module reads the original text back to collect the documentation each
form contributes, and the attribute helpers the scanner uses to step over an
attribute's text.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

DOC_ATTRIBUTE_RE = re.compile(r"#\[\s*doc\s*=\s*(?P<value>.*)\]$", re.DOTALL)
DOC_STRING_RE = re.compile(
    r'r(?P<hashes>#{0,255})"(?P<raw>.*?)"(?P=hashes)'
    r'|"(?P<escaped>(?:[^"\\]|\\.)*)"',
    re.DOTALL,
)
ESCAPES = {
    "n": "\n",
    "t": "\t",
    "r": "\r",
    "0": "\0",
    "\\": "\\",
    '"': '"',
    "'": "'",
}


def attribute_end(text: str) -> int | None:
    """Return the index of the bracket closing the attribute at *text*."""
    depth = 0
    for index, character in enumerate(text):
        match character:
            case "[":
                depth += 1
            case "]":
                depth -= 1
                if depth == 0:
                    return index
    return None


def after_attribute(line: str) -> str:
    """Return the text following an attribute's matching closing bracket."""
    remainder = line.lstrip()
    while remainder.startswith("#["):
        end = attribute_end(remainder)
        if end is None:
            return ""
        remainder = remainder[end + 1 :].lstrip()
    return remainder


def doc_lines_from_attribute(original: str, masked: str) -> list[str]:
    """Return the decoded documentation of a ``#[doc = ...]`` attribute.

    *masked* locates the attribute's closing bracket, whose position is the
    same in *original*; *original* supplies the text the masker blanked.

    Returns
    -------
    list[str]
        One entry per documentation line, or an empty list for another form.
    """
    if re.match(r"#\[\s*doc\s*=", masked) is None:
        return []
    end = attribute_end(masked)
    if end is None:
        return []
    match = DOC_ATTRIBUTE_RE.match(original[: end + 1])
    if match is None:
        return []
    return [
        line
        for value in _doc_strings(match.group("value"))
        for line in _decode(value).splitlines()
    ]


def is_outer_block_doc(line: str) -> bool:
    """Return ``True`` when *line* starts an outer block doc comment."""
    body = line.lstrip()
    return body.startswith("/**") and not body.startswith("/**/")


def outer_block_doc(lines: cabc.Sequence[str], start: int) -> tuple[list[str], int]:
    """Collect the outer block doc comment at *start*.

    Returns
    -------
    tuple[list[str], int]
        The documentation lines and the index of the line holding ``*/``.
    """
    collected: list[str] = []
    index = start
    body = lines[index].lstrip()[3:]
    while True:
        close = body.find("*/")
        if close != -1:
            collected.append(body[:close])
            break
        collected.append(body)
        index += 1
        if index >= len(lines):
            index = len(lines) - 1
            break
        body = lines[index].strip()
    return _trim_block(collected), index


def _doc_strings(value: str) -> list[str]:
    """Return the contents of the string literals in *value*, in order."""
    contents: list[str] = []
    for match in DOC_STRING_RE.finditer(value):
        raw = match.group("raw")
        contents.append(raw if raw is not None else match.group("escaped"))
    return contents


def _decode(text: str) -> str:
    """Resolve the escape sequences Rust allows in a string literal."""
    result: list[str] = []
    index = 0
    while index < len(text):
        chunk, index = _decode_step(text, index)
        result.append(chunk)
    return "".join(result)


def _decode_step(text: str, index: int) -> tuple[str, int]:
    """Decode the character or escape at *index*, returning text and next index."""
    if text[index] != "\\" or index + 1 >= len(text):
        return text[index], index + 1
    following = text[index + 1]
    if following == "\n":
        # A line continuation drops the break and the next line's indent.
        return "", _skip_indentation(text, index + 2)
    return ESCAPES.get(following, following), index + 2


def _skip_indentation(text: str, index: int) -> int:
    """Skip the indentation that follows a string line continuation."""
    while index < len(text) and text[index] in " \t":
        index += 1
    return index


def _trim_block(collected: list[str]) -> list[str]:
    """Strip the conventional ``*`` margin from a block comment's lines."""
    body = collected[1:] if collected and not collected[0].strip() else collected
    trimmed = [_strip_margin(line) for line in body]
    if trimmed and not trimmed[-1].strip():
        trimmed.pop()
    return trimmed


def _strip_margin(line: str) -> str:
    """Remove one leading ``*`` and its optional space from *line*."""
    body = line.strip()
    if not body.startswith("*"):
        return body
    body = body[1:]
    return body.removeprefix(" ")
