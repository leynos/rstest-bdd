"""Blank comments and literals before reading Rust source textually.

The example checker matches textual paths, so it must not read a prelude
import, a step attribute or a crate path that appears only in a comment or a
string. This module replaces those spans with spaces while preserving line
structure; the path analysis then runs over the result.
"""

import re
import typing as typ
import unicodedata

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# Combining marks, which ``\w`` omits even though Rust identifiers continue
# with XID_Continue, which includes them.
COMBINING_MARKS = r"[\u0300-\u036f\u1ab0-\u1aff\u1dc0-\u1dff\u20d0-\u20ff\ufe20-\ufe2f]"
# A Rust identifier, approximated with Python's Unicode word characters and the
# combining-mark blocks so a non-ASCII name is matched in full.
IDENTIFIER = rf"(?:[^\W\d]|_)(?:\w|{COMBINING_MARKS})*"
# Where an identifier must end. ``\b`` is a Python word boundary, which treats a
# trailing combining mark as a boundary and backtracks the identifier before
# it; Rust continues the identifier with that mark. This asserts the next
# character is neither a word character nor a combining mark.
IDENTIFIER_END = rf"(?!(?:\w|{COMBINING_MARKS}))"

_CHAR_LITERAL = re.compile(r"(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^'\\])'")


def code_only(source: str) -> str:
    """
    Return *source* with comments and string or character literals blanked.

    Parameters
    ----------
    source : str
        The text of one Rust source file.

    Returns
    -------
    str
        *source* with the contents of line comments, block comments, string
        literals, raw string literals and character literals replaced by
        spaces. Newlines are preserved so reports keep their line structure.
    """
    chars = list(source)
    index = 0
    while index < len(source):
        index = _blank_next(chars, source, index)
    return "".join(chars)


def _blank(chars: list[str], start: int, end: int) -> None:
    """Blank ``chars[start:end]`` without removing newlines."""
    for index in range(start, end):
        if chars[index] != "\n":
            chars[index] = " "


def _blank_line_comment(chars: list[str], source: str, start: int) -> int:
    """Blank a line comment beginning at *start* and return the next index."""
    end = source.find("\n", start)
    if end == -1:
        end = len(source)
    _blank(chars, start, end)
    return end


def _blank_block_comment(chars: list[str], source: str, start: int) -> int:
    """Blank a possibly nested block comment and return the next index."""
    depth = 1
    index = start + 2
    while index < len(source) and depth:
        if source.startswith("/*", index):
            depth += 1
            index += 2
        elif source.startswith("*/", index):
            depth -= 1
            index += 2
        else:
            index += 1
    _blank(chars, start, index)
    return index


def _blank_quoted(chars: list[str], source: str, start: int, quote: str) -> int:
    """Blank a quoted literal beginning at *start* and return the next index."""
    _blank(chars, start, start + 1)
    index = start + 1
    while index < len(source):
        if source[index] == "\\":
            _blank(chars, index, min(index + 2, len(source)))
            index += 2
        elif source[index] == quote:
            _blank(chars, index, index + 1)
            return index + 1
        else:
            _blank(chars, index, index + 1)
            index += 1
    return index


def _is_char_literal(source: str, index: int) -> bool:
    """Return whether the quote at *index* opens a character literal."""
    return _CHAR_LITERAL.match(source, index + 1) is not None


def is_identifier_char(char: str) -> bool:
    """Return whether *char* may appear in a Rust identifier."""
    return char.isalnum() or char == "_" or unicodedata.category(char).startswith("M")


def _raw_prefix_length(source: str, index: int) -> int:
    """Return the length of the raw-string prefix at *index*, or zero."""
    if source.startswith(("br", "cr"), index):
        return 2
    if source.startswith("r", index):
        return 1
    return 0


def _is_raw_string_start(source: str, index: int) -> bool:
    """Return whether a raw string literal begins at *index*."""
    prefix_length = _raw_prefix_length(source, index)
    if not prefix_length:
        return False
    if index and is_identifier_char(source[index - 1]):
        return False
    cursor = index + prefix_length
    while cursor < len(source) and source[cursor] == "#":
        cursor += 1
    return cursor < len(source) and source[cursor] == '"'


def _blank_raw_string(chars: list[str], source: str, start: int) -> int:
    """Blank a raw string literal and return the index after its closing hash."""
    prefix_length = _raw_prefix_length(source, start)
    cursor = start + prefix_length
    hashes = 0
    while cursor < len(source) and source[cursor] == "#":
        hashes += 1
        cursor += 1
    cursor += 1  # opening quote
    closer = '"' + "#" * hashes
    end = source.find(closer, cursor)
    end = len(source) if end == -1 else end + len(closer)
    _blank(chars, start, end)
    return end


def _blank_double_quoted(chars: list[str], source: str, index: int) -> int:
    """Blank a double-quoted literal and return the next index."""
    return _blank_quoted(chars, source, index, '"')


def _blank_char_literal(chars: list[str], source: str, index: int) -> int:
    """Blank a character literal and return the next index."""
    return _blank_quoted(chars, source, index, "'")


_BLANKERS: tuple[
    tuple[cabc.Callable[[str, int], bool], cabc.Callable[[list[str], str, int], int]],
    ...,
] = (
    (lambda source, index: source.startswith("//", index), _blank_line_comment),
    (lambda source, index: source.startswith("/*", index), _blank_block_comment),
    (_is_raw_string_start, _blank_raw_string),
    (lambda source, index: source[index] == '"', _blank_double_quoted),
    (
        lambda source, index: source[index] == "'" and _is_char_literal(source, index),
        _blank_char_literal,
    ),
)


def _blank_next(chars: list[str], source: str, index: int) -> int:
    """Blank the construct at *index* and return the next position."""
    for matches, blanker in _BLANKERS:
        if matches(source, index):
            return blanker(chars, source, index)
    return index + 1
