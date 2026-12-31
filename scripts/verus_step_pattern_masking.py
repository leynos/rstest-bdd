"""Blank Rust literal contents before step-pattern kernel brace matching.

The bridge check finds function bodies in the shipped kernel and its Verus twin
by matching braces. A brace byte inside a character, byte, or string literal
(`b'}'`, `"{"`) is not a delimiter, so literal interiors are blanked while
keeping every position intact. This lets structure discovery work on the
masked copy and slice the original text for statement comparison.
"""


def _raw_string_span(text: str, quote_index: int) -> tuple[int, int] | None:
    """Return the blanking end and resume index of a raw string, if any.

    A raw string is `r"..."` or `r#"..."#`; the quote is only a raw-string
    opener when its prefix is `r` and any preceding character is not part of an
    identifier.

    Returns
    -------
    tuple[int, int] | None
        The index of the closing quote and the index just past the closing
        hashes, or `None` when no raw string opens at `quote_index`.
    """
    prefix = quote_index - 1
    if prefix < 0 or text[prefix] != "r":
        return None
    hashes = 0
    probe = quote_index - 2
    while probe >= 0 and text[probe] == "#":
        hashes += 1
        probe -= 1
    if probe >= 0 and text[probe].isalnum():
        return None
    close = text.find('"' + "#" * hashes, quote_index + 1)
    if close < 0:
        return None
    return close, close + 1 + hashes


def _blank_range(out: list[str], start: int, end: int) -> None:
    """Replace `out[start:end]` with spaces, keeping the text's positions."""
    for blank in range(start, end):
        out[blank] = " "


def _literal_end(text: str, start: int) -> int:
    """Return the index of the closing quote for the literal at `start`."""
    quote = text[start]
    index = start + 1
    length = len(text)
    while index < length:
        if text[index] == "\\":
            index += 2
            continue
        if text[index] == quote:
            return index
        index += 1
    return -1


def scan_code(text: str) -> str:
    """Return `text` with Rust literal contents blanked out.

    Brace matching and function discovery only need delimiters and keywords,
    but a brace inside a character or string literal (`b'}'`, `"{"`) is not
    a delimiter. Blanking literal interiors, while keeping their positions,
    stops such a byte from closing a function body early.

    Returns
    -------
    str
        A copy of `text` of the same length whose literal interiors are spaces.
    """
    out = list(text)
    index = 0
    length = len(text)
    while index < length:
        char = text[index]
        if char in "\"'":
            raw = _raw_string_span(text, index)
            if raw is not None:
                close, next_index = raw
                _blank_range(out, index + 1, close)
                index = next_index
                continue
            end = _literal_end(text, index)
            if end >= 0:
                _blank_range(out, index + 1, end)
                index = end + 1
                continue
        index += 1
    return "".join(out)
