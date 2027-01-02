"""Checks for the Scenario Outline substitution proof bridge.

The outline proof root `verus/outline_substitution/main.rs` imports the
production substitution kernel with `#[path]`, so the function Verus proves is
the function the macro calls. This module owns the outline-specific half of
`scripts/check_verus_kernel_bridge.py`: the proof import, the exact verified
contract on `render_active`, and the `OutlinePlaceholder` twin that the ghost
build declares beside the shipped type in `rstest-bdd-patterns`.

The harness-borrow bridge lives in `check_verus_kernel_bridge.py`; that module
composes this one, and both share `verus_kernel_bridge_declarations` for the
comment-aware Rust parsing they depend on.
"""

import re
from pathlib import Path

from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import (
    BridgeError,
    Declaration,
    brace_depths,
    parse_declarations,
)
from verus_outline_reservation import require_new_output_twins

OUTLINE_PROOF_ROOT = Path("verus/outline_substitution/main.rs")
OUTLINE_KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/parsing/outline_substitution/kernel.rs"
)
PATTERNS_OUTLINE_PATH = Path("crates/rstest-bdd-patterns/src/outline.rs")
_RENDER_ACTIVE = re.compile(r"\b(?:pub\s*\(\s*crate\s*\)|pub)\s+fn\s+render_active\b")
_CFG_ATTRIBUTE = re.compile(r"#\[\s*cfg\s*\(")
_CFG_ANY_ATTRIBUTE = re.compile(r"#\[\s*cfg(?:_attr)?\s*\(")
_PATH_ATTRIBUTE = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')

# The exact verified contract attached to `render_active` behind
# `cfg(verus_keep_ghost)`. Whitespace is normalized before comparison so
# rustfmt's wrapping does not matter, while any extra clause or renamed
# predicate still differs.
_OUTLINE_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)
_OUTLINE_CONTRACT_BODY = (
    "result => requires "
    "crate::spec::well_formed("
    "template.spec_bytes(), references@, expected_cells as int), "
    "ensures match result { "
    "Ok(out) => crate::spec::emits("
    "template.spec_bytes(), references@, cells@, out@), "
    "Err(_) => true, }"
)


def _normalize_contract(text: str) -> str:
    """Remove whitespace and trailing commas so formatting is irrelevant."""
    tight = "".join(text.split())
    return tight.replace(",)", ")").replace(",}", "}").rstrip(",")


def _is_outline_contract_attribute(attribute: str) -> bool:
    """Return whether `attribute` applies the exact verified render contract."""
    match = _OUTLINE_CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and _normalize_contract(
        match.group("body")
    ) == _normalize_contract(_OUTLINE_CONTRACT_BODY)


def _declared_path(attributes: list[str]) -> str:
    """
    Return the `#[path]` value among `attributes`.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached directly to the module declaration.

    Returns
    -------
    str
        The declared relative path.

    Raises
    ------
    BridgeError
        Raised when no attribute declares a `#[path]`.
    """
    for attribute in attributes:
        candidate = _PATH_ATTRIBUTE.fullmatch(attribute)
        if candidate is not None:
            return candidate.group(1)
    msg = f"{OUTLINE_PROOF_ROOT} imports kernel without #[path]"
    raise BridgeError(msg)


def _outline_kernel_import(text: str) -> str:
    """
    Return the `#[path]` of the outline proof root's one kernel import.

    Parameters
    ----------
    text : str
        Proof root text.

    Returns
    -------
    str
        The declared relative path.

    Raises
    ------
    BridgeError
        Raised when the import is missing, repeated, conditional, nested, or
        lacks a `#[path]` attribute.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", structural))
    if len(matches) != 1:
        msg = f"{OUTLINE_PROOF_ROOT} must import kernel exactly once by #[path]"
        raise BridgeError(msg)
    match = matches[0]
    if brace_depths(structural)[match.start()] != 0:
        msg = f"{OUTLINE_PROOF_ROOT} imports kernel inside a nested scope"
        raise BridgeError(msg)
    attributes = attached_attributes(
        structural[: match.start()], active[: match.start()]
    )
    if any(_CFG_ANY_ATTRIBUTE.match(attribute) for attribute in attributes):
        msg = f"{OUTLINE_PROOF_ROOT} imports kernel conditionally"
        raise BridgeError(msg)
    return _declared_path(attributes)


def _require_outline_proof_import(root: Path) -> Path:
    """
    Return the outline kernel the outline proof root imports.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root is absent, does not import `kernel` by an
        unconditional top-level `#[path]`, or imports a different file.
    """
    proof_root = root / OUTLINE_PROOF_ROOT
    if not proof_root.is_file():
        msg = f"proof root does not exist: {OUTLINE_PROOF_ROOT}"
        raise BridgeError(msg)
    declared = _outline_kernel_import(proof_root.read_text(encoding="utf-8"))
    imported = (proof_root.parent / declared).resolve()
    expected = (root / OUTLINE_KERNEL_PATH).resolve()
    if imported != expected:
        msg = (
            f"{OUTLINE_PROOF_ROOT} imports kernel from {imported}, expected {expected}"
        )
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported outline kernel does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def _render_active_attributes(text: str) -> list[str]:
    """
    Return the attributes attached to the one `render_active` definition.

    Parameters
    ----------
    text : str
        Outline kernel text.

    Returns
    -------
    list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the function is absent or defined more than once.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    matches = list(_RENDER_ACTIVE.finditer(structural))
    if len(matches) != 1:
        msg = f"{OUTLINE_KERNEL_PATH} must define render_active exactly once"
        raise BridgeError(msg)
    start = matches[0].start()
    return attached_attributes(structural[:start], active[:start])


def _require_unconditional_contract(attributes: list[str]) -> None:
    """
    Check the definition carries the verified contract behind no cfg gate.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the contract is absent or the definition is conditional.
    """
    if not any(_is_outline_contract_attribute(attribute) for attribute in attributes):
        msg = (
            f"{OUTLINE_KERNEL_PATH} does not attach the verified render contract "
            "(verus_spec) to render_active"
        )
        raise BridgeError(msg)
    if any(_CFG_ATTRIBUTE.match(attribute) for attribute in attributes):
        msg = (
            f"{OUTLINE_KERNEL_PATH} conditionally compiles render_active; "
            "the proof contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _require_outline_contract(text: str) -> None:
    """
    Check `render_active` carries the verified contract unconditionally.

    The two attribute checks live in `_render_active_attributes` and
    `_require_unconditional_contract`, which raise `BridgeError`; this helper
    only supplies the comment-free text those checks read.

    Parameters
    ----------
    text : str
        The outline kernel file's text.
    """
    attributes = _render_active_attributes(text)
    _require_unconditional_contract(attributes)


def _declaration_body(structural: str, active: str, open_index: int) -> str:
    """
    Return the whitespace-collapsed body of the brace group at `open_index`.

    Parameters
    ----------
    structural : str
        Comment- and literal-blanked source text.
    active : str
        Comment-free, literal-preserving source text with matching offsets.
    open_index : int
        Index of the opening `{`.

    Returns
    -------
    str
        The body text between the braces, with runs of whitespace collapsed.

    Raises
    ------
    BridgeError
        Raised when the brace group is not closed.
    """
    depths = brace_depths(structural)
    body_depth = depths[open_index] + 1
    for index in range(open_index + 1, len(structural)):
        if structural[index] == "}" and depths[index] == body_depth:
            return " ".join(active[open_index + 1 : index].split())
    msg = "shipped OutlinePlaceholder body is not closed"
    raise BridgeError(msg)


def _shipped_outline_placeholder(text: str) -> Declaration:
    """Parse the shipped `OutlinePlaceholder` from the patterns crate."""
    structural = comment_free_code(text)
    active = strip_comments(text)
    pattern = re.compile(
        r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
        r"pub\s+struct\s+OutlinePlaceholder\s*\{"
    )
    match = pattern.search(structural)
    if match is None:
        msg = f"{PATTERNS_OUTLINE_PATH} does not declare OutlinePlaceholder"
        raise BridgeError(msg)
    derives = tuple(
        sorted(
            part.strip()
            for group in re.findall(
                r"#\[derive\(([^)]*)\)\]",
                active[match.start("derives") : match.end("derives")],
            )
            for part in group.split(",")
        )
    )
    body = _declaration_body(structural, active, match.end() - 1)
    return Declaration("struct", "OutlinePlaceholder", derives, body)


def _require_one_ghost_twin(text: str) -> Declaration:
    """Return the kernel's single ghost `OutlinePlaceholder` twin."""
    gated = [
        declaration
        for declaration in parse_declarations(text).gated
        if declaration.name == "OutlinePlaceholder"
    ]
    if len(gated) != 1:
        msg = f"{OUTLINE_KERNEL_PATH} must declare one ghost OutlinePlaceholder twin"
        raise BridgeError(msg)
    return gated[0]


def check_outline_bridge(root: Path) -> None:
    """
    Check the outline proof root, its import, the contract, and the twins.

    Parameters
    ----------
    root : Path
        Repository root.

    Raises
    ------
    BridgeError
        Raised when a bridge or declaration check fails.
    """
    kernel_path = _require_outline_proof_import(root)
    text = kernel_path.read_text(encoding="utf-8")
    _require_outline_contract(text)
    require_new_output_twins(text)
    twin = _require_one_ghost_twin(text)
    shipped_text = (root / PATTERNS_OUTLINE_PATH).read_text(encoding="utf-8")
    shipped = _shipped_outline_placeholder(shipped_text)
    if (twin.kind, twin.derives, twin.body) != (
        shipped.kind,
        shipped.derives,
        shipped.body,
    ):
        msg = (
            "OutlinePlaceholder declarations disagree between the kernel twin "
            "and the shipped type\n"
            f"  twin:   {twin.kind} derives={twin.derives} body={twin.body}\n"
            f"  shipped: {shipped.kind} derives={shipped.derives} body={shipped.body}"
        )
        raise BridgeError(msg)
