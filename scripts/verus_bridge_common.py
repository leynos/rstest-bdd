"""Shared proof-root import and comment helpers for the Verus bridge checks.

Both bridge checks read a proof root's bare ``mod <name>;`` declarations, their
attached ``#[path]`` attributes and the enclosing guards around a definition.
Keeping those checks here stops the two scripts from drifting on how a
conditional, nested or duplicated import is refused.
"""

import re
import typing as typ

from verus_kernel_bridge_declarations import (
    BridgeError,
    attached_attributes,
    brace_depths,
    strip_comments,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

_CONDITIONAL = re.compile(r"#\[\s*cfg(?:_attr)?\s*\(")
_PATH_ATTRIBUTE = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
_WITNESS_IMPORT = re.compile(
    r"\buse\s+crate::spec::\{?[^;]*\b"
    r"(?:kernel_contract|is_resolution_of|score_cmp|cmp_contract)\b"
)
_WITNESS_CALL = re.compile(
    r"\b(?:kernel_contract|is_resolution_of|score_cmp|cmp_contract)\s*\("
)


def is_conditional(attribute: str) -> bool:
    """Return whether *attribute* gates an item on configuration."""
    return _CONDITIONAL.match(attribute) is not None


def import_path(active: str, module: str, proof_root: Path) -> str:
    """Return the declared path of one proof-root module import.

    Parameters
    ----------
    active : str
        Comment-free proof root text.
    module : str
        Module name the root must import.
    proof_root : pathlib.Path
        Proof root containing the declaration, for error messages.

    Returns
    -------
    str
        The path declared by the module's ``#[path]`` attribute.

    Raises
    ------
    BridgeError
        Raised when the declaration is absent, repeated, conditional, nested,
        or lacks a ``#[path]`` attribute.
    """
    matches = list(re.finditer(rf"\bmod\s+{re.escape(module)}\s*;", active))
    if not matches:
        msg = f"{proof_root} does not import a module named {module} by #[path]"
        raise BridgeError(msg)
    attributes_by_match = [
        attached_attributes(active[: match.start()]) for match in matches
    ]
    depths = brace_depths(active)
    for match, attributes in zip(matches, attributes_by_match, strict=True):
        if any(is_conditional(attribute) for attribute in attributes):
            msg = (
                f"{proof_root} imports {module} conditionally; the proof build "
                "import must be unconditional"
            )
            raise BridgeError(msg)
        if depths[match.start()] != 0:
            msg = f"{proof_root} imports {module} inside a nested scope"
            raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{proof_root} has multiple {module} module declarations"
        raise BridgeError(msg)
    for attribute in attributes_by_match[0]:
        candidate = _PATH_ATTRIBUTE.fullmatch(attribute)
        if candidate is not None:
            return candidate.group(1)
    msg = f"{proof_root} does not import a module named {module} by #[path]"
    raise BridgeError(msg)


def require_imported(
    root: Path,
    proof_root: Path,
    module: str,
    expected_path: Path,
) -> Path:
    """Return the production file a proof-root module imports.

    Parameters
    ----------
    root : pathlib.Path
        Repository root.
    proof_root : pathlib.Path
        Proof root, relative to *root*.
    module : str
        Module name the proof root imports.
    expected_path : pathlib.Path
        Production file the module must name.

    Returns
    -------
    pathlib.Path
        The imported production file.

    Raises
    ------
    BridgeError
        Raised when the proof root is absent, imports another file, or the
        imported file is missing.
    """
    proof_file = root / proof_root
    if not proof_file.is_file():
        msg = f"proof root does not exist: {proof_root}"
        raise BridgeError(msg)
    active = strip_comments(proof_file.read_text(encoding="utf-8"))
    declared = import_path(active, module, proof_root)
    imported = (proof_file.parent / declared).resolve()
    expected = (root / expected_path).resolve()
    if imported != expected:
        msg = f"{proof_root} imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def require_module_declaration(
    root: Path, module_entry: Path, module: str, expected_path: Path
) -> Path:
    """Check that a Cargo module entry declares *module* and resolves *expected_path*.

    Returns
    -------
    pathlib.Path
        The resolved module source named by the entry.

    Raises
    ------
    BridgeError
        Raised when the entry is absent, the declaration is missing, repeated,
        nested, conditional, ambiguous, or resolves elsewhere.
    """
    entry = root / module_entry
    if not entry.is_file():
        msg = f"module entry does not exist: {module_entry}"
        raise BridgeError(msg)
    active = strip_comments(entry.read_text(encoding="utf-8"))
    matches = list(re.finditer(rf"\bmod\s+{re.escape(module)}\s*;", active))
    if not matches:
        msg = f"{module_entry} does not declare a module named {module}"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{module_entry} declares a module named {module} more than once"
        raise BridgeError(msg)
    match = matches[0]
    attributes = attached_attributes(active[: match.start()])
    if any(is_conditional(attribute) for attribute in attributes):
        msg = f"{module_entry} declares {module} conditionally"
        raise BridgeError(msg)
    if brace_depths(active)[match.start()] != 0:
        msg = f"{module_entry} declares {module} inside a nested scope"
        raise BridgeError(msg)
    base = entry.parent
    candidates = [base / f"{module}.rs", base / module / "mod.rs"]
    existing = [candidate.resolve() for candidate in candidates if candidate.is_file()]
    if len(existing) != 1:
        msg = (
            f"{module_entry} module {module} does not resolve to exactly one "
            f"source file: {candidates}"
        )
        raise BridgeError(msg)
    expected = (root / expected_path).resolve()
    if existing[0] != expected:
        msg = (
            f"{module_entry} module {module} resolves to {existing[0]}, "
            f"expected {expected}"
        )
        raise BridgeError(msg)
    return existing[0]


def require_witness(text: str, subject: str, symbols: tuple[str, ...]) -> None:
    """Check that a witness module imports and asserts its contract symbols.

    Raises
    ------
    BridgeError
        Raised when a required symbol is not imported from ``crate::spec`` or
        never called in the witness module.
    """
    active = strip_comments(text)
    if not _WITNESS_IMPORT.search(active):
        msg = f"{subject} does not import a contract symbol from crate::spec"
        raise BridgeError(msg)
    for symbol in symbols:
        call = re.search(rf"\b{re.escape(symbol)}\s*\(", active)
        if call is None:
            msg = f"{subject} does not assert witness symbol {symbol}"
            raise BridgeError(msg)
