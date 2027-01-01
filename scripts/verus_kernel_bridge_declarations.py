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

from kernel_bridge_source import comment_free_code, strip_comments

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


def _gated_body_span(text: str) -> tuple[int, int]:
    """
    Return the `(start, end)` of the kernel's `verus! { .. }` body.

    The brace match runs over the literal-blanked view, so a `}` inside a
    string literal cannot be mistaken for the macro's closing brace.

    Returns
    -------
    tuple[int, int]
        Half-open offsets of the body between the `verus! {` opener and the
        matching closing brace.

    Raises
    ------
    BridgeError
        Raised when the kernel has no closed `verus!` block.
    """
    structural = comment_free_code(text)
    start = structural.find("verus! {")
    if start < 0:
        msg = "kernel file has no verus! block"
        raise BridgeError(msg)
    depth = 0
    for index in range(start, len(structural)):
        match structural[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return start + len("verus! {"), index
    msg = "kernel file's verus! block is not closed"
    raise BridgeError(msg)


def _declaration_pattern(*, gated: bool) -> re.Pattern[str]:
    """Return the declaration pattern for the gated or shipped branch."""
    if gated:
        return re.compile(
            r"(?P<derives>(?P<derive_list>(?:#\[derive\([^)]*\)\]\s*)*))"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{",
            flags=re.DOTALL,
        )
    return re.compile(
        r"(?P<cfg>#\[cfg\(not\(verus_keep_ghost\)\)\]\s*)"
        r"(?P<derives>(?P<derive_list>(?:#\[derive\([^)]*\)\]\s*)*))"
        r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{",
        flags=re.DOTALL,
    )


def _derive_list(active: str, match: re.Match[str]) -> tuple[str, ...]:
    """Return the sorted derive names from one declaration's prefix."""
    return tuple(
        sorted(
            part.strip()
            for group in re.findall(
                r"#\[derive\(([^)]*)\)\]",
                active[match.start("derive_list") : match.end("derive_list")],
            )
            for part in group.split(",")
        )
    )


def _items(text: str, *, gated: bool) -> list[Declaration]:
    """Parse top-level enum and struct declarations from one branch."""
    active = strip_comments(text)
    structural = comment_free_code(text)
    start, end, depth_baseline = _gated_region(text, structural, gated=gated)
    pattern = _declaration_pattern(gated=gated)
    depths = brace_depths(structural)
    declarations = []
    for match in pattern.finditer(structural, start, end):
        if depths[match.start()] != depth_baseline:
            continue
        close_index = _closing_brace(structural, match.end() - 1, depths)
        body = " ".join(active[match.end() : close_index].split())
        declarations.append(
            Declaration(
                match.group("kind"),
                match.group("name"),
                _derive_list(active, match),
                body,
            )
        )
    return declarations


def _gated_region(text: str, structural: str, *, gated: bool) -> tuple[int, int, int]:
    """Return the search region and top-level brace depth for one branch."""
    if not gated:
        return 0, len(text), 0
    start, end = _gated_body_span(text)
    return start, end, brace_depths(structural)[start]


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
    return DeclarationSet(
        gated=tuple(_items(text, gated=True)),
        shipped=tuple(_items(text, gated=False)),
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
