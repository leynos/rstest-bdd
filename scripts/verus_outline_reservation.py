"""Checks for the outline kernel's allocation-reservation configuration twins.

The shipped kernel reserves the output buffer through `new_output`, which
calls `String::with_capacity(capacity)`. The Verus build swaps that one body
for `String::new()` because the prover has no allocator model. The difference
is deliberate and narrow, so this module owns the closed-world check that keeps
it to that documented pair and keeps the ghost body's empty-buffer contract
attached. Behavioural reservation is pinned separately by the accepted-length
capacity test.

The bridge check does not prove allocation behaviour; it records the exact
correspondence boundary between the proved kernel and the shipped one.
"""

import re

from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import BridgeError, brace_depths

_FN_DECLARATION = re.compile(r"\bfn\s+new_output\b")
_SHIPPED_CFG = re.compile(
    r"#\[\s*cfg\s*\(\s*not\s*\(\s*verus_keep_ghost\s*\)\s*\)\s*\]"
)
_GHOST_CFG = re.compile(r"#\[\s*cfg\s*\(\s*verus_keep_ghost\s*\)\s*\]")
_ANY_CFG = re.compile(r"#\[\s*cfg(?:_attr)?\s*\(")
_GHOST_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)
_GHOST_CONTRACT_BODY = "result => ensures result@ == Seq::<char>::empty(),"

SHIPPED_BODY = "String::with_capacity(capacity)"
GHOST_BODY = "String::new()"

type Twin = tuple[list[str], str]


def _normalize(text: str) -> str:
    """Remove whitespace and trailing commas so formatting is irrelevant."""
    tight = "".join(text.split())
    return tight.replace(",)", ")").replace(",}", "}").rstrip(",")


def _function_body(structural: str, active: str, open_index: int) -> str:
    """Return the whitespace-collapsed body of the brace group at `open_index`."""
    depths = brace_depths(structural)
    body_depth = depths[open_index] + 1
    for index in range(open_index + 1, len(structural)):
        if structural[index] == "}" and depths[index] == body_depth:
            return " ".join(active[open_index + 1 : index].split())
    msg = "new_output body is not closed"
    raise BridgeError(msg)


def _top_level_declarations(text: str) -> list[Twin]:
    """Return the top-level `new_output` definitions with their attributes."""
    structural = comment_free_code(text)
    active = strip_comments(text)
    depths = brace_depths(structural)
    declarations: list[Twin] = []
    for match in _FN_DECLARATION.finditer(structural):
        if depths[match.start()] != 0:
            continue
        attributes = attached_attributes(
            structural[: match.start()], active[: match.start()]
        )
        open_index = structural.find("{", match.end())
        if open_index < 0:
            msg = "new_output declaration has no body"
            raise BridgeError(msg)
        declarations.append((
            attributes,
            _function_body(structural, active, open_index),
        ))
    return declarations


def _has_attribute(attributes: list[str], pattern: re.Pattern[str]) -> bool:
    """Return whether one attribute fully matches `pattern`."""
    return any(pattern.fullmatch(attribute) for attribute in attributes)


def _matches_ghost_contract(attribute: str) -> bool:
    """Return whether one attribute states the empty-buffer ghost contract."""
    match = _GHOST_CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and _normalize(match.group("body")) == _normalize(
        _GHOST_CONTRACT_BODY
    )


def _has_ghost_contract(attributes: list[str]) -> bool:
    """Return whether `attributes` carries the empty-buffer ghost contract."""
    return any(_matches_ghost_contract(attribute) for attribute in attributes)


def _is_allowed_cfg(attribute: str, allowed: tuple[re.Pattern[str], ...]) -> bool:
    """Return whether one cfg attribute matches an allowed twin form."""
    return any(pattern.fullmatch(attribute) for pattern in allowed)


def _unexpected_cfg(
    attributes: list[str], allowed: tuple[re.Pattern[str], ...]
) -> bool:
    """Return whether a cfg attribute is outside the documented twin form."""
    return any(
        _ANY_CFG.match(attribute) is not None
        and not _is_allowed_cfg(attribute, allowed)
        for attribute in attributes
    )


def _cfg_branches(attributes: list[str]) -> tuple[bool, bool]:
    """Return whether the attributes select the shipped or ghost cfg branch."""
    shipped = _has_attribute(attributes, _SHIPPED_CFG)
    ghost = _has_attribute(attributes, _GHOST_CFG)
    return shipped, ghost


def _partition_twins(text: str) -> tuple[list[Twin], list[Twin]]:
    """Split top-level `new_output` definitions into shipped and ghost twins."""
    shipped: list[Twin] = []
    ghost: list[Twin] = []
    for attributes, body in _top_level_declarations(text):
        is_shipped, is_ghost = _cfg_branches(attributes)
        if is_shipped == is_ghost:
            msg = "new_output must be selected by exactly one cfg branch"
            raise BridgeError(msg)
        target = shipped if is_shipped else ghost
        target.append((attributes, body))
    return shipped, ghost


def _require_shipped_twin(attributes: list[str], body: str) -> None:
    """Refuse a shipped `new_output` that does not reserve as documented."""
    if body != SHIPPED_BODY:
        msg = (
            "shipped new_output must reserve with "
            f"String::with_capacity(capacity); found {body}"
        )
        raise BridgeError(msg)
    if _unexpected_cfg(attributes, (_SHIPPED_CFG,)):
        msg = "shipped new_output carries an unexpected cfg attribute"
        raise BridgeError(msg)


def _require_ghost_twin(attributes: list[str], body: str) -> None:
    """Refuse a ghost `new_output` without its empty-buffer contract."""
    if body != GHOST_BODY:
        msg = f"ghost new_output must start from String::new(); found {body}"
        raise BridgeError(msg)
    if not _has_ghost_contract(attributes):
        msg = "ghost new_output must carry its empty-buffer verus_spec contract"
        raise BridgeError(msg)
    allowed = (_GHOST_CFG, _GHOST_CONTRACT_ATTRIBUTE)
    if _unexpected_cfg(attributes, allowed):
        msg = "ghost new_output carries an unexpected cfg attribute"
        raise BridgeError(msg)


def require_new_output_twins(text: str) -> None:
    """
    Require one shipped and one ghost `new_output` definition.

    Parameters
    ----------
    text : str
        The outline kernel file's text.

    Raises
    ------
    BridgeError
        Raised when either twin is missing, duplicated, carries an unexpected
        cfg attribute, or differs from its documented body and contract.
    """
    shipped, ghost = _partition_twins(text)
    if len(shipped) != 1 or len(ghost) != 1:
        msg = (
            "kernel must declare one shipped and one ghost new_output twin; "
            f"found shipped={len(shipped)} ghost={len(ghost)}"
        )
        raise BridgeError(msg)
    shipped_attributes, shipped_body = shipped[0]
    ghost_attributes, ghost_body = ghost[0]
    _require_shipped_twin(shipped_attributes, shipped_body)
    _require_ghost_twin(ghost_attributes, ghost_body)
