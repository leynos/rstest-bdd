"""Blank Rust literal contents before step-pattern kernel brace matching.

The bridge check finds function bodies in the shipped kernel and its Verus twin
by matching braces. A brace byte inside a character, byte, or string literal
(`b'}'`, `"{"`) is not a delimiter, so literal interiors are blanked while
keeping every position intact. This lets structure discovery work on the
masked copy and slice the original text for statement comparison.
"""


def _hash_run_before(text: str, index: int) -> tuple[int, int]:
    """Return the count of `#` characters before `index` and the index before them.

    Returns
    -------
    tuple[int, int]
        The number of hashes immediately before `index` and the index of the
        first character preceding that hash run.
    """
    hashes = 0
    while index >= 0 and text[index] == "#":
        hashes += 1
        index -= 1
    return hashes, index


def _raw_prefix_ok(text: str, prefix: int) -> bool:
    """Return whether `prefix` ends a raw-string prefix not inside a word."""
    if prefix < 0 or text[prefix] != "r":
        return False
    start = prefix
    if start > 0 and text[start - 1] in "bc":
        start -= 1
    if start <= 0:
        return True
    return not (text[start - 1].isalnum() or text[start - 1] == "_")


def _raw_string_span(text: str, quote_index: int) -> tuple[int, int] | None:
    """Return the blanking end and resume index of a raw string, if any.

    A raw string is `r"..."`, `r#"..."#`, or a byte or C raw string such as
    `br#"..."#`; the quote only opens a raw string when the text before it is
    zero or more `#` characters, then `r`, optionally preceded by `b` or `c`,
    and that prefix does not continue an identifier.

    Returns
    -------
    tuple[int, int] | None
        The index of the closing quote delimiter and the index just past the
        closing hashes, or `None` when no raw string opens at `quote_index`.
    """
    hashes, prefix = _hash_run_before(text, quote_index - 1)
    if not _raw_prefix_ok(text, prefix):
        return None
    close = text.find('"' + "#" * hashes, quote_index + 1)
    if close < 0:
        return None
    return close, close + 1 + hashes


def _blank_range(out: list[str], start: int, end: int) -> None:
    """Replace `out[start:end]` with spaces, keeping the text's positions."""
    for blank in range(start, end):
        out[blank] = " "


def _quoted_span(text: str, start: int) -> tuple[int, int] | None:
    """Return the closing quote and resume index for a quoted string.

    Returns
    -------
    tuple[int, int] | None
        The closing quote index and the index to resume from, or `None` when
        the string is unterminated.
    """
    index = start + 1
    length = len(text)
    while index < length:
        if text[index] == "\\":
            index += 2
            continue
        if text[index] == '"':
            return index, index + 1
        index += 1
    return None


def _escape_end(text: str, start: int) -> int:
    """Return the index just past the escape sequence starting at `start`."""
    marker = start + 1
    if marker >= len(text):
        return -1
    if text[marker] == "u" and text[marker + 1 : marker + 2] == "{":
        closing = text.find("}", marker + 2)
        return -1 if closing < 0 else closing + 1
    if text[marker] == "x":
        return marker + 3
    return marker + 1


def _char_literal_end(text: str, start: int) -> int:
    """Return the index of the closing quote for a char literal at `start`.

    A single quote only opens a character or byte literal when it is followed
    by one character or one escape sequence and then a closing quote; a
    lifetime such as `'a` or `'_` has no closing quote and returns `-1`.

    Returns
    -------
    int
        The index of the closing quote, or `-1` when `start` begins a lifetime
        or an unterminated literal.
    """
    index = start + 1
    if index >= len(text):
        return -1
    content_end = _escape_end(text, index) if text[index] == "\\" else index + 1
    if 0 <= content_end < len(text) and text[content_end] == "'":
        return content_end
    return -1


def _literal_span(text: str, start: int) -> tuple[int, int] | None:
    """Return the closing quote and resume index of a literal at `start`."""
    char = text[start]
    if char == '"':
        return _raw_string_span(text, start) or _quoted_span(text, start)
    if char == "'":
        close = _char_literal_end(text, start)
        return None if close < 0 else (close, close + 1)
    return None


def scan_code(text: str) -> str:
    """Return `text` with Rust literal contents blanked out.

    Brace matching and function discovery only need delimiters and keywords,
    but a brace inside a character or string literal (`b'}'`, `"{"`) is not
    a delimiter. Blanking literal interiors, while keeping their positions,
    stops such a byte from closing a function body early. Lifetimes are not
    literals and stay intact.

    Returns
    -------
    str
        A copy of `text` of the same length whose literal interiors are spaces.
    """
    out = list(text)
    index = 0
    length = len(text)
    while index < length:
        span = _literal_span(text, index)
        if span is None:
            index += 1
            continue
        close, next_index = span
        _blank_range(out, index + 1, close)
        index = next_index
    return "".join(out)
