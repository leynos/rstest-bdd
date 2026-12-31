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


def strip_comments(text: str) -> str:
    """Remove line and nested block comments from Rust source."""
    result: list[str] = []
    depth = 0
    index = 0
    while index < len(text):
        consumed, depth, keep = _comment_step(text, index, depth)
        if keep:
            result.append(text[index])
        index += consumed
    return "".join(result)


def gated_block(text: str) -> str:
    """Return the body of the first `cfg(verus_keep_ghost)` `verus! { .. }` block.

    A file may mention `verus! {` in a doc comment or in an example; only the
    block gated on `cfg(verus_keep_ghost)` is compiled by the proof build.
    Comment-free text passed by the callers still contains doc comments, so
    the gate is matched on the attribute directly above `verus! {`.
    """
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


def _gated_target(text: str) -> str:
    """Return the first `verus! { .. }` block that follows the ghost gate.

    Doc comments in a comment-free file can still contain the text
    `verus! {`; the gate attribute identifies the block the proof build
    compiles.
    """
    for match in re.finditer(r"#\[cfg\(verus_keep_ghost\)\]\s*verus!\s*\{", text):
        depth = 0
        for index in range(match.end() - 1, len(text)):
            if text[index] == "{":
                depth += 1
            elif text[index] == "}":
                depth -= 1
                if depth == 0:
                    return text[match.end() : index]
        msg = "kernel file's verus! block is not closed"
        raise BridgeError(msg)
    return gated_block(text)


def _items(text: str, *, gated: bool) -> list[Declaration]:
    """Parse top-level enum and struct declarations from one branch."""
    if gated:
        target = _gated_target(text)
        pattern = re.compile(
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*(?:<[^>]*>)?\s*\{",
            flags=re.DOTALL,
        )
    else:
        target = text
        pattern = re.compile(
            r"#\[cfg\(not\(verus_keep_ghost\)\)\]\s*"
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*(?:<[^>]*>)?\s*\{",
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
