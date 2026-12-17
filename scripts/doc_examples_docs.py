#!/usr/bin/env python3
"""Recover Rust documentation text from its attribute and comment forms.

Rust gives ``///`` lines, ``/** ... */`` blocks, and ``#[doc = "..."]``
attributes the same meaning. The scanner reads masked text to find items, so
this module reads the original text back to collect the documentation each
form contributes, and the attribute helpers the scanner uses to step over an
attribute's text.
"""

import re
import string
import typing as typ

from doc_examples_masking import mask_comments

if typ.TYPE_CHECKING:
    import collections.abc as cabc

DOC_ATTRIBUTE_RE = re.compile(r"#\[\s*doc\s*=\s*(?P<value>.*)\]$", re.DOTALL)


class DocLiteral(typ.NamedTuple):
    """One string literal inside a ``#[doc = ...]`` attribute."""

    text: str
    is_raw: bool


DOC_STRING_RE = re.compile(
    r'r(?P<hashes>#{0,255})"(?P<raw>.*?)"(?P=hashes)'
    r'|"(?P<escaped>(?:[^"\\]|\\.)*)"',
    re.DOTALL,
)
HEX_RADIX = 16
HEX_ESCAPE_LEN = 2
MAX_UNICODE = 0x10FFFF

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
    """Return the text following an attribute's matching closing bracket.

    *line* is masked text, so brackets inside literals and comments are blank
    and a ``concat!(stringify!([x]))`` inner bracket cannot end the attribute
    early. The returned remainder retains the original offsets.

    Returns
    -------
    str
        The text following the last leading attribute, or empty when an
        attribute's bracket never closes.
    """
    remainder = line.lstrip()
    while remainder.startswith("#["):
        end = attribute_end(remainder)
        if end is None:
            return ""
        remainder = remainder[end + 1 :].lstrip()
    return remainder


def attribute_spans(masked: str) -> list[tuple[int, int]]:
    """Return the ``(start, end)`` spans of the leading attributes in *masked*.

    *masked* is offset-aligned with the original attribute text. Each span runs
    from its ``#[`` to the matching ``]`` inclusive, so a caller can slice the
    original text for each attribute independently.

    Returns
    -------
    list[tuple[int, int]]
        The inclusive ``(start, end)`` index spans of the leading attributes.
    """
    spans: list[tuple[int, int]] = []
    position = 0
    length = len(masked)
    while position < length:
        while position < length and masked[position] in " \t\n":
            position += 1
        if not masked.startswith("#[", position):
            break
        end = attribute_end(masked[position:])
        if end is None:
            break
        spans.append((position, position + end))
        position += end + 1
    return spans


def doc_lines_from_attribute(original: str, masked: str) -> list[str]:
    """Return the decoded documentation from every ``#[doc = ...]`` attribute.

    *masked* locates each attribute's closing bracket, whose position is the
    same in *original*; *original* supplies the text the masker blanked. Every
    attribute in the span is inspected, so an ``#[inline]`` before a
    ``#[doc = ...]`` does not hide the documentation.

    Returns
    -------
    list[str]
        One entry per documentation line across all ``doc`` attributes.
    """
    lines: list[str] = []
    for start, end in attribute_spans(masked):
        if re.match(r"#\[\s*doc\s*=", masked[start:]) is None:
            continue
        match = DOC_ATTRIBUTE_RE.match(original[start : end + 1])
        if match is None:
            continue
        value = match.group("value")
        # ``concat!`` joins its string fragments without inserting newlines, so
        # decode and join them first, then split the single result into lines.
        text = "".join(_doc_text(lit) for lit in _doc_strings(value))
        if not _is_concat(value):
            text = "\n".join(_doc_text(lit) for lit in _doc_strings(value))
        lines.extend(text.splitlines() if text else [])
    return lines


def _is_concat(value: str) -> bool:
    """Return ``True`` when the attribute value is a ``concat!(...)`` call."""
    return re.match(r"\s*concat!\s*\(", value) is not None


def split_lines(text: str) -> list[str]:
    r"""Split *text* on ``\n`` only, so indices match the masker's line count."""
    return text.replace("\r\n", "\n").split("\n")


def left_strip_lines(lines: cabc.Sequence[str]) -> str:
    """Join *lines*, stripping only the first line's indent.

    Continuation lines keep their bytes, because a multi-line string literal's
    later lines carry content, not indentation, and must not be truncated.

    Returns
    -------
    str
        The lines joined by newlines with only the first line's indent removed.
    """
    if not lines:
        return ""
    return "\n".join([lines[0].lstrip(), *lines[1:]])


def is_outer_block_doc(line: str) -> bool:
    """Return ``True`` when *line* starts an outer block doc comment.

    ``/***`` begins an ordinary comment (the first ``*`` after ``/*`` is
    content), and ``/**/`` is an empty one; neither documents its item.

    Returns
    -------
    bool
        Whether *line* opens documentation for the following item.
    """
    body = line.lstrip()
    if not body.startswith("/**"):
        return False
    return not body.startswith("/**/") and not body.startswith("/***")


class BlockDoc(typ.NamedTuple):
    """The documentation a block comment contributes and what follows it."""

    lines: list[str]
    end: int
    remainder: str


def outer_block_doc(lines: cabc.Sequence[str], start: int) -> BlockDoc:
    """Collect the outer block doc comment at *start*.

    Returns
    -------
    BlockDoc
        The documentation lines, the index of the line holding the closing
        ``*/``, and any text on that line after the delimiter.
    """
    collected: list[str] = []
    depth = 1
    index = start
    body = lines[index].lstrip()[3:]
    remainder = ""
    while True:
        body, depth = _scan_block_body(body, depth, collected)
        if depth == 0:
            remainder = body
            break
        index += 1
        if index >= len(lines):
            index = len(lines) - 1
            break
        body = lines[index].strip()
    return BlockDoc(_trim_block(collected), index, remainder)


def _scan_block_body(body: str, depth: int, collected: list[str]) -> tuple[str, int]:
    """Scan one line of a block comment, honouring nested delimiters.

    Returns
    -------
    tuple[str, int]
        The text that carries past this line and the remaining nesting depth.
        Text before the outer close is appended to *collected*.
    """
    position = 0
    while position < len(body):
        delta = _delimiter_at(body, position)
        if delta is None:
            position += 1
            continue
        depth += delta
        if depth == 0:
            collected.append(body[:position])
            return body[position + 2 :], 0
        position += 2
    collected.append(body)
    return "", depth


def _delimiter_at(body: str, position: int) -> int | None:
    """Return the depth change of the comment delimiter at *position*."""
    if body.startswith("/*", position):
        return 1
    if body.startswith("*/", position):
        return -1
    return None


def _doc_strings(value: str) -> list[DocLiteral]:
    """Return the string literals in *value*, in order, keeping their kind.

    Comment content is blanked first, so a quoted run inside a ``/* ... */``
    comment is not mistaken for a documentation string, while literal bodies
    keep their bytes for decoding and fence detection.

    Returns
    -------
    list[DocLiteral]
        The string literals in source order, each tagged raw or escaped.
    """
    scan = mask_comments(value)
    literals: list[DocLiteral] = []
    for match in DOC_STRING_RE.finditer(scan):
        raw = match.group("raw")
        start, end = match.span("raw" if raw is not None else "escaped")
        literals.append(DocLiteral(text=value[start:end], is_raw=raw is not None))
    return literals


def _doc_text(literal: DocLiteral) -> str:
    """Decode a literal's text; a raw string keeps its backslashes verbatim."""
    return literal.text if literal.is_raw else _decode(literal.text)


def _decode(text: str) -> str:
    """Resolve the escape sequences Rust allows in an ordinary string literal."""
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
    if following == "x":
        return _decode_hex(text, index + 2)
    if following == "u":
        return _decode_unicode(text, index + 2)
    return ESCAPES.get(following, following), index + 2


def _decode_hex(text: str, start: int) -> tuple[str, int]:
    r"""Decode a ``\xHH`` escape beginning at *start*."""
    digits = text[start : start + HEX_ESCAPE_LEN]
    if len(digits) != HEX_ESCAPE_LEN or not all(_is_hex(char) for char in digits):
        return "x", start
    return chr(int(digits, HEX_RADIX)), start + HEX_ESCAPE_LEN


def _decode_unicode(text: str, start: int) -> tuple[str, int]:
    r"""Decode a ``\u{...}`` escape beginning at *start*.

    An out-of-range code point is left undecoded rather than raising, so a
    source that Rust rejects at compile time cannot crash the checker.

    Returns
    -------
    tuple[str, int]
        The decoded character (or a literal ``u`` when malformed) and the
        index after the escape.
    """
    if start >= len(text) or text[start] != "{":
        return "u", start
    close = text.find("}", start)
    raw = text[start + 1 : close] if close != -1 else ""
    # Rust allows `_` separators in a unicode escape, e.g. `\u{0_060}`.
    digits = raw.replace("_", "")
    if not digits or not all(_is_hex(char) for char in digits):
        return "u", start
    code = int(digits, HEX_RADIX)
    if code > MAX_UNICODE:
        return "u", start
    return chr(code), close + 1


def _is_hex(character: str) -> bool:
    """Return whether *character* is an ASCII hex digit."""
    return character in string.hexdigits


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
