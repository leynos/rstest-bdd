"""Comment- and literal-aware source views for the kernel bridge checkers.

Both bridge checkers search Rust source textually, so a `mod kernel;`
declaration, a function signature or a brace must be matched only where it is
real code: never inside a comment or a string literal. `strip_comments`
removes comments while keeping literals for extracting attribute values and
declaration bodies; `comment_free_code` additionally blanks literals in place
so declaration searches cannot match text inside a literal.
"""

import re


def _skip_line_comment(text: str, index: int) -> int:
    """Return the offset of the newline ending the line comment at `index`."""
    newline = text.find("\n", index)
    return len(text) if newline < 0 else newline


def _comment_step(text: str, index: int, depth: int) -> tuple[int, int, bool]:
    """
    Classify one step of a comment-aware scan.

    Returns
    -------
    tuple[int, int, bool]
        Characters consumed, the new block depth, and whether the character is
        source text to keep.
    """
    pair = text[index : index + 2]
    if depth == 0 and pair == "//":
        return _skip_line_comment(text, index) - index, 0, False
    if pair == "/*":
        return 2, depth + 1, False
    if pair == "*/" and depth > 0:
        return 2, depth - 1, False
    if depth == 0:
        return 1, depth, True
    return 1, depth, False


#: Raw-string openers, with their `b`/`c` prefixes and hash count.
_RAW_STRING = re.compile(r'(?:br|cr|r)(?P<hashes>#*)"')
#: A character literal with an optional escape. Lifetimes such as `'a` have
#: no closing quote directly after one character and so do not match.
_CHAR_LITERAL = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'")
_IDENT_CHAR = re.compile(r"[A-Za-z0-9_]")


def _quoted_end(text: str, index: int) -> int:
    """Return the index after the double-quoted string opening at `index`."""
    cursor = index + 1
    while cursor < len(text):
        match text[cursor]:
            case "\\":
                cursor += 2
            case '"':
                return cursor + 1
            case _:
                cursor += 1
    return len(text)


def _raw_string_end(text: str, index: int) -> int | None:
    """Return the index after a raw string at `index`, if one starts there."""
    raw = _RAW_STRING.match(text, index)
    if raw is None or _IDENT_CHAR.match(text[index - 1 : index]) is not None:
        return None
    closer = '"' + raw.group("hashes")
    end = text.find(closer, raw.end())
    return len(text) if end < 0 else end + len(closer)


def _literal_end(text: str, index: int) -> int | None:
    """
    Return the index just past a string or character literal at `index`.

    Parameters
    ----------
    text : str
        Rust source text.
    index : int
        Offset of a possible literal opener.

    Returns
    -------
    int | None
        The offset after the literal, or `None` when no literal starts here.
    """
    if text.startswith('"', index):
        return _quoted_end(text, index)
    raw_end = _raw_string_end(text, index)
    if raw_end is not None:
        return raw_end
    char = _CHAR_LITERAL.match(text, index)
    return None if char is None else char.end()


def _blank_literal(text: str) -> str:
    """Replace every non-newline character of `text` with a space."""
    return "".join("\n" if char == "\n" else " " for char in text)


def _strip_comments(text: str, *, blank_literals: bool) -> str:
    """
    Remove line and nested block comments from Rust source.

    Comments inside string or character literals are left alone, so a `//`
    in a URL is never mistaken for code. When `blank_literals` is set, each
    literal is replaced with spaces of the same length so a declaration-shaped
    substring inside a literal cannot match a declaration search while offsets
    stay aligned with the literal-preserving view.

    Returns
    -------
    str
        The source with comments removed; literals kept or blanked.
    """
    result: list[str] = []
    depth = 0
    index = 0
    while index < len(text):
        if depth == 0 and (step := _literal_end(text, index)) is not None:
            literal = text[index:step]
            result.append(_blank_literal(literal) if blank_literals else literal)
            index = step
            continue
        consumed, depth, keep = _comment_step(text, index, depth)
        if keep:
            result.append(text[index])
        index += consumed
    return "".join(result)


def strip_comments(text: str) -> str:
    """
    Remove line and nested block comments from Rust source.

    Comments inside string or character literals are left alone, so a `//`
    in a URL or a brace in a literal is never mistaken for code.

    Returns
    -------
    str
        The source with comments removed and literals kept intact.
    """
    return _strip_comments(text, blank_literals=False)


def attached_attributes(structural: str, active: str) -> list[str]:
    """
    Return the attribute blocks directly attached to the following item.

    Bracket matching runs over the literal-blanked `structural` view, so a
    `[` or `]` inside a `#[doc = "..."]` literal cannot shift the scan, and
    each attribute's text is then read from the offset-aligned `active`
    view. Scanning backwards from the end of `structural` collects consecutive
    attribute blocks separated only by whitespace, so an attribute on an
    earlier item is never mistaken for one on the item.

    Parameters
    ----------
    structural : str
        Comment- and literal-blanked view ending at the item declaration.
    active : str
        Comment-stripped, literal-preserving view with the same offsets.

    Returns
    -------
    list[str]
        Attached attribute blocks in source order.
    """
    attributes: list[str] = []
    end = len(structural.rstrip())
    while end > 0 and structural[end - 1] == "]":
        open_bracket = _matching_open_bracket(structural, end - 1)
        if open_bracket <= 0 or structural[open_bracket - 1] != "#":
            break
        attributes.append(active[open_bracket - 1 : end])
        end = len(structural[: open_bracket - 1].rstrip())
    attributes.reverse()
    return attributes


def _matching_open_bracket(structural: str, close_index: int) -> int:
    """Return the index of the `[` matching the `]` at `close_index`, or -1."""
    depth = 0
    for index in range(close_index, -1, -1):
        match structural[index]:
            case "]":
                depth += 1
            case "[":
                depth -= 1
                if depth == 0:
                    return index
    return -1


def comment_free_code(text: str) -> str:
    """
    Remove comments and blank literals, keeping `strip_comments` offsets.

    Declaration searches need a view where neither a comment nor a literal can
    look like a `mod kernel;` declaration or a brace. Its offsets match the
    literal-preserving view callers use to extract attribute values and
    declaration bodies.

    Returns
    -------
    str
        Comment-free text in which literal contents are replaced by spaces.
    """
    return _strip_comments(text, blank_literals=True)
