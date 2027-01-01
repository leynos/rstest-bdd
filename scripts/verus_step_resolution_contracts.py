#!/usr/bin/env python3
"""
Check the verified contracts attached to the production resolution code.

The proof root imports `crates/rstest-bdd-patterns/src/score.rs` and
`crates/rstest-bdd-patterns/src/resolution.rs` with `#[path]`. This module owns
the part of the bridge check that confirms `cmp_score`, `cmp_rank` and
`resolve_candidates` carry their exact verified postcondition attributes
unconditionally, including rejecting a definition nested inside a conditionally
compiled item. It is imported by `verus_step_resolution_bridge.py`, which owns
the proof-root import checks and the command-line entry point.
"""

import dataclasses
import re
import typing as typ

from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import BridgeError, brace_depths

if typ.TYPE_CHECKING:
    from pathlib import Path

# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `is_resolution_of(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)


@dataclasses.dataclass(frozen=True, slots=True)
class _SourceViews:
    """One file's comment-free views and the verified definition's offset."""

    active: str
    structural: str
    offset: int


def _is_contract(attribute: str, body_pattern: re.Pattern[str]) -> bool:
    """Return whether `attribute` applies the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and body_pattern.fullmatch(match.group("body")) is not None


def _find_unique_definition(active: str, path: Path, signature: str) -> re.Match[str]:
    """
    Return the unique definition matching `signature` in comment-free text.

    Parameters
    ----------
    active : str
        Comment-free file contents.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.

    Returns
    -------
    re.Match[str]
        The matched definition.

    Raises
    ------
    BridgeError
        Raised when the definition is missing or repeated.
    """
    matches = list(re.finditer(signature, active))
    if not matches:
        msg = f"{path} does not declare the verified function: {signature}"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{path} defines the verified function more than once: {signature}"
        raise BridgeError(msg)
    return matches[0]


def _check_contract_attributes(
    attributes: list[str],
    path: Path,
    signature: str,
    body_pattern: re.Pattern[str],
) -> None:
    """
    Check that the definition's attributes carry the unconditional contract.

    Parameters
    ----------
    attributes : list[str]
        Attributes attached to the definition.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.
    body_pattern : re.Pattern[str]
        Regular expression matching the required postcondition body.

    Raises
    ------
    BridgeError
        Raised when the contract is absent or altered, or the definition is
        conditionally compiled.
    """
    if not any(_is_contract(attribute, body_pattern) for attribute in attributes):
        msg = f"{path} does not attach the verified contract to {signature}"
        raise BridgeError(msg)
    for attribute in attributes:
        if re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) is None:
            continue
        if _is_contract(attribute, body_pattern):
            continue
        msg = (
            f"{path} conditionally compiles {signature}; the proof "
            "contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _closes_attribute(structural: str, close_index: int) -> bool:
    """Return whether the `]` at `close_index` closes a `#[...]` attribute."""
    depth = 0
    for index in range(close_index, -1, -1):
        match structural[index]:
            case "]":
                depth += 1
            case "[":
                depth -= 1
                if depth == 0:
                    return index > 0 and structural[index - 1] == "#"
    return False


def _is_item_terminator(char: str, char_depth: int, header_depth: int) -> bool:
    """Return whether a character ends the preceding item at this depth."""
    if char == ";":
        return char_depth == header_depth
    if char == "}":
        return char_depth == header_depth + 1
    return False


def _item_header_end(structural: str, open_index: int) -> int:
    """
    Return the offset of an item header's last attached attribute.

    Scanning back from the opening brace stops at the first attribute close
    bracket so a multi-line header whose brace sits on its own line still
    reaches the `#[cfg(..)]` attribute attached above it. A preceding item
    terminator ends the search, so an earlier item's attributes are never
    attributed to this one.

    Returns
    -------
    int
        The offset just past the header's last attribute, or the opening
        brace's offset when no attribute is attached.
    """
    depths = brace_depths(structural)
    depth = depths[open_index]
    for index in range(open_index - 1, -1, -1):
        char = structural[index]
        if char == "]" and _closes_attribute(structural, index):
            return index + 1
        if _is_item_terminator(char, depths[index], depth):
            break
    return open_index


def _enclosing_item_attributes(
    structural: str, active: str, offset: int
) -> list[list[str]]:
    """
    Return the attached attributes of every block enclosing `offset`.

    Parameters
    ----------
    structural : str
        Comment-free, literal-blanked source text, so a brace or bracket inside
        a string literal cannot shift the enclosing-item scan.
    active : str
        Comment-free source text with literals kept, used to read the attached
        attribute text.
    offset : int
        Offset of the verified definition inside `structural`.

    Returns
    -------
    list[list[str]]
        Attribute blocks attached to each enclosing item header, outermost
        last. Each entry is the attribute list of one enclosing block.
    """
    depths = brace_depths(structural)
    depth = depths[offset] if offset < len(depths) else 0
    enclosing: list[list[str]] = []
    limit = offset
    while depth > 0:
        depth -= 1
        open_index = -1
        for index in range(limit - 1, -1, -1):
            if structural[index] == "{" and depths[index] == depth:
                open_index = index
                break
        if open_index < 0:
            break
        end = _item_header_end(structural, open_index)
        enclosing.append(attached_attributes(structural[:end], active[:end]))
        limit = open_index
    return enclosing


def _check_enclosing_guards(views: _SourceViews, path: Path, signature: str) -> None:
    """
    Reject a verified definition inside a conditionally compiled item.

    Parameters
    ----------
    views : _SourceViews
        The comment-free source views and the verified definition's offset.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.

    Raises
    ------
    BridgeError
        Raised when an enclosing item carries a `cfg` or `cfg_attr` guard.
    """
    for attributes in _enclosing_item_attributes(
        views.structural, views.active, views.offset
    ):
        if any(
            re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
        ):
            msg = (
                f"{path} conditionally compiles enclosing item around {signature}; "
                "the proof contract must attach to an unconditional definition"
            )
            raise BridgeError(msg)


def _require_contract(
    text: str, path: Path, signature: str, body_pattern: re.Pattern[str]
) -> None:
    """
    Check that one definition carries its verified contract unconditionally.

    Parameters
    ----------
    text : str
        File contents.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.
    body_pattern : re.Pattern[str]
        Regular expression matching the required postcondition body.

    Prose note: a `BridgeError` propagates from the helpers when the definition
    is missing or repeated, the contract is absent or altered, or the definition
    is conditionally compiled.
    """
    active = strip_comments(text)
    structural = comment_free_code(text)
    match = _find_unique_definition(structural, path, signature)
    views = _SourceViews(active=active, structural=structural, offset=match.start())
    attributes = attached_attributes(
        views.structural[: views.offset], views.active[: views.offset]
    )
    _check_contract_attributes(attributes, path, signature, body_pattern)
    _check_enclosing_guards(views, path, signature)


def require_contracts(
    score_text: str,
    score_path: Path,
    resolution_text: str,
    resolution_path: Path,
) -> None:
    """
    Check the pattern files declare the verified functions and their contracts.

    Parameters
    ----------
    score_text : str
        Contents of the production `score.rs`.
    score_path : Path
        Path to `score.rs`, for error messages.
    resolution_text : str
        Contents of the production `resolution.rs`.
    resolution_path : Path
        Path to `resolution.rs`, for error messages.
    """
    _require_contract(
        score_text,
        score_path,
        r"\bpub\s+fn\s+cmp_score\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+result\s*==\s*"
            r"crate::spec::score_cmp\s*\(\s*\*self\s*,\s*\*other\s*\)\s*,?\s*"
        ),
    )
    _require_contract(
        resolution_text,
        resolution_path,
        r"\bpub\s+fn\s+cmp_rank\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+"
            r"crate::spec::cmp_contract\s*\(\s*\*self\s*,\s*\*other\s*,\s*result\s*\)\s*,?\s*"
        ),
    )
    _require_contract(
        resolution_text,
        resolution_path,
        r"\bpub\s+fn\s+resolve_candidates\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+"
            r"crate::spec::is_resolution_of\s*\(\s*rows@\s*,\s*result\s*\)\s*,?\s*"
        ),
    )
