"""Parse and compare the configuration-selected kernel declarations.

The bridge check compares two Rust type declarations that Cargo never compiles
together: the Verus-native twin inside `verus! { .. }` and the shipped
definition behind `cfg(not(verus_keep_ghost))`. Only top-level declarations
count; a namesake nested in a function or module is a different item and must
not shadow the declaration the kernel actually ships. The module also locates
the attribute blocks directly attached to an item.
"""

import dataclasses as dc
import re

GATED = "cfg(verus_keep_ghost)"
SHIPPED = "cfg(not(verus_keep_ghost))"


class BridgeError(Exception):
    """A single bridge or declaration mismatch."""


@dc.dataclass(frozen=True, slots=True)
class Declaration:
    """One parsed type declaration: its derives, body, and kind."""

    kind: str
    name: str
    derives: tuple[str, ...]
    body: str


@dc.dataclass(frozen=True, slots=True)
class DeclarationSet:
    """The top-level gated and shipped declarations of one kernel file."""

    gated: tuple[Declaration, ...]
    shipped: tuple[Declaration, ...]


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
    result: list[str] = []
    depth = 0
    index = 0
    while index < len(text):
        if depth == 0 and (step := _literal_end(text, index)) is not None:
            result.append(text[index:step])
            index = step
            continue
        consumed, depth, keep = _comment_step(text, index, depth)
        if keep:
            result.append(text[index])
        index += consumed
    return "".join(result)


def gated_block(text: str) -> str:
    """Return the body of the kernel's `verus! { .. }` block."""
    start = text.find("verus! {")
    if start < 0:
        msg = "kernel file has no verus! block"
        raise BridgeError(msg)
    depth = 0
    for index in range(start, len(text)):
        match text[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return text[start + len("verus! {") : index]
    msg = "kernel file's verus! block is not closed"
    raise BridgeError(msg)


def brace_depths(text: str) -> list[int]:
    """Return the brace depth preceding each character of `text`."""
    depths: list[int] = []
    depth = 0
    for char in text:
        depths.append(depth)
        match char:
            case "{":
                depth += 1
            case "}":
                depth = max(0, depth - 1)
    return depths


def _closing_brace(text: str, open_index: int, depths: list[int]) -> int:
    """
    Return the index of the brace matching the opening brace at `open_index`.

    Parameters
    ----------
    text : str
        Source text.
    open_index : int
        Index of the `{` that opens the declaration body.
    depths : list[int]
        Brace depths preceding each character of `text`.

    Returns
    -------
    int
        Index of the matching closing brace.

    Raises
    ------
    BridgeError
        Raised when the opening brace has no matching closing brace.
    """
    body_depth = depths[open_index] + 1
    for index in range(open_index + 1, len(text)):
        if text[index] == "}" and depths[index] == body_depth:
            return index
    msg = "declaration body is not closed"
    raise BridgeError(msg)


def _matching_open_bracket(text: str, close_index: int) -> int:
    """Return the index of the `[` matching the `]` at `close_index`, or -1."""
    depth = 0
    for index in range(close_index, -1, -1):
        match text[index]:
            case "]":
                depth += 1
            case "[":
                depth -= 1
                if depth == 0:
                    return index
    return -1


def attached_attributes(prefix: str) -> list[str]:
    """
    Return every attribute block directly attached to the following item.

    Scanning backwards from `prefix` collects consecutive attribute blocks
    separated only by whitespace, so an attribute on an earlier item is never
    mistaken for one on the item.

    Returns
    -------
    list[str]
        Attached attribute blocks in source order.
    """
    attributes: list[str] = []
    end = len(prefix.rstrip())
    while end > 0 and prefix[end - 1] == "]":
        open_bracket = _matching_open_bracket(prefix, end - 1)
        if open_bracket <= 0 or prefix[open_bracket - 1] != "#":
            break
        attributes.append(prefix[open_bracket - 1 : end])
        end = len(prefix[: open_bracket - 1].rstrip())
    attributes.reverse()
    return attributes


def _items(text: str, *, gated: bool) -> list[Declaration]:
    """Parse top-level enum and struct declarations from one branch."""
    if gated:
        target = gated_block(text)
        pattern = re.compile(
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{",
            flags=re.DOTALL,
        )
    else:
        target = text
        pattern = re.compile(
            r"#\[cfg\(not\(verus_keep_ghost\)\)\]\s*"
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{",
            flags=re.DOTALL,
        )
    depths = brace_depths(target)
    declarations = []
    for match in pattern.finditer(target):
        if depths[match.start()] != 0:
            continue
        close_index = _closing_brace(target, match.end() - 1, depths)
        derives = tuple(
            sorted(
                part.strip()
                for group in re.findall(
                    r"#\[derive\(([^)]*)\)\]", match.group("derives")
                )
                for part in group.split(",")
            )
        )
        body = " ".join(target[match.end() : close_index].split())
        declarations.append(
            Declaration(match.group("kind"), match.group("name"), derives, body)
        )
    return declarations


def parse_declarations(text: str) -> DeclarationSet:
    """
    Parse the type declarations selected by each configuration branch.

    Parameters
    ----------
    text : str
        Contents of the kernel file.

    Returns
    -------
    DeclarationSet
        The top-level gated declarations and top-level shipped declarations.
    """
    active = strip_comments(text)
    return DeclarationSet(
        gated=tuple(_items(active, gated=True)),
        shipped=tuple(_items(active, gated=False)),
    )


def _declaration(declarations: tuple[Declaration, ...], name: str) -> Declaration:
    """Return the named declaration in one configuration branch."""
    for declaration in declarations:
        if declaration.name == name:
            return declaration
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def check_declaration_pair(declarations: DeclarationSet, name: str) -> None:
    """
    Compare the gated and shipped declarations of one type.

    Parameters
    ----------
    declarations : DeclarationSet
        Parsed declarations from the kernel file.
    name : str
        Type name to compare.

    Raises
    ------
    BridgeError
        Raised when the two branches disagree.
    """
    gated = _declaration(declarations.gated, name)
    shipped = _declaration(declarations.shipped, name)
    if (gated.kind, gated.derives, gated.body) != (
        shipped.kind,
        shipped.derives,
        shipped.body,
    ):
        msg = (
            f"{name} declarations disagree between {GATED} and {SHIPPED}\n"
            f"  gated:   {gated.kind} derives={gated.derives} body={gated.body}\n"
            f"  shipped: {shipped.kind} derives={shipped.derives} body={shipped.body}"
        )
        raise BridgeError(msg)
