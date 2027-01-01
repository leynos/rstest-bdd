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
_VISIBILITY = r"(?:pub(?:\s*\([^)]*\))?\s+)?"
_MODULE_DECLARATION = re.compile(
    rf"\b{_VISIBILITY}mod\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*;"
)


def module_declarations(active: str) -> list[re.Match[str]]:
    """Return every module declaration, including its visibility qualifier.

    Parameters
    ----------
    active : str
        Comment-free Rust source to scan.

    Returns
    -------
    list[re.Match[str]]
        Declarations found in source order, starting at any ``pub`` qualifier.
    """
    return list(_MODULE_DECLARATION.finditer(active))


def _declarations_for(active: str, module: str) -> list[re.Match[str]]:
    """Return declarations of *module*, including their visibility qualifier."""
    return [
        match for match in module_declarations(active) if match.group("name") == module
    ]


def is_conditional(attribute: str) -> bool:
    """Return whether *attribute* gates an item on configuration.

    Parameters
    ----------
    attribute : str
        One attached Rust attribute block.

    Returns
    -------
    bool
        ``True`` when the attribute starts with a ``cfg`` or ``cfg_attr``.
    """
    return _CONDITIONAL.match(attribute) is not None


def _require_unconditional(
    active: str,
    match: re.Match[str],
    subject: str,
    detail: str = "",
) -> None:
    """Require a module declaration to be unconditional and top-level."""
    attributes = attached_attributes(active[: match.start()])
    if any(is_conditional(attribute) for attribute in attributes):
        msg = f"{subject} conditionally{detail}"
        raise BridgeError(msg)
    if brace_depths(active)[match.start()] != 0:
        msg = f"{subject} inside a nested scope"
        raise BridgeError(msg)


def _import_declaration(active: str, module: str, proof_root: Path) -> re.Match[str]:
    """Return the proof root's unique unconditional import declaration."""
    matches = _declarations_for(active, module)
    if not matches:
        msg = f"{proof_root} does not import a module named {module} by #[path]"
        raise BridgeError(msg)
    for match in matches:
        _require_unconditional(
            active,
            match,
            f"{proof_root} imports {module}",
            "; the proof build import must be unconditional",
        )
    if len(matches) > 1:
        msg = f"{proof_root} has multiple {module} module declarations"
        raise BridgeError(msg)
    return matches[0]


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
    match = _import_declaration(active, module, proof_root)
    attributes = attached_attributes(active[: match.start()])
    for attribute in attributes:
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


def _entry_declaration(active: str, module_entry: Path, module: str) -> re.Match[str]:
    """Return the module entry's unique unconditional declaration."""
    matches = _declarations_for(active, module)
    if not matches:
        msg = f"{module_entry} does not declare a module named {module}"
        raise BridgeError(msg)
    for match in matches:
        _require_unconditional(active, match, f"{module_entry} declares {module}")
    if len(matches) > 1:
        msg = f"{module_entry} declares a module named {module} more than once"
        raise BridgeError(msg)
    return matches[0]


def _module_source(module_entry: Path, module: str, attributes: list[str]) -> Path:
    """Resolve an explicit ``#[path]`` attribute or default module layout."""
    base = module_entry.parent
    for attribute in attributes:
        candidate = _PATH_ATTRIBUTE.fullmatch(attribute)
        if candidate is not None:
            return (base / candidate.group(1)).resolve()
    candidates = [base / f"{module}.rs", base / module / "mod.rs"]
    existing = [path.resolve() for path in candidates if path.is_file()]
    if len(existing) != 1:
        msg = (
            f"{module_entry} module {module} does not resolve to exactly one "
            f"source file: {candidates}"
        )
        raise BridgeError(msg)
    return existing[0]


def _require_expected_source(
    module_entry: Path, module: str, resolved: Path, expected: Path
) -> None:
    """Fail unless the resolved module source is the registered file."""
    expected_resolved = expected.resolve()
    if resolved != expected_resolved:
        msg = (
            f"{module_entry} module {module} resolves to {resolved}, "
            f"expected {expected_resolved}"
        )
        raise BridgeError(msg)


def require_module_declaration(
    root: Path, module_entry: Path, module: str, expected_path: Path
) -> Path:
    """Check that a Cargo module entry declares *module* and resolves *expected_path*.

    Parameters
    ----------
    root : pathlib.Path
        Repository root.
    module_entry : pathlib.Path
        Cargo module entry, relative to *root*.
    module : str
        Module name declared by the entry.
    expected_path : pathlib.Path
        Production file the declaration must resolve to.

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
    match = _entry_declaration(active, module_entry, module)
    attributes = attached_attributes(active[: match.start()])
    resolved = _module_source(entry, module, attributes)
    _require_expected_source(module_entry, module, resolved, root / expected_path)
    return resolved


def require_witness(text: str, subject: str, symbols: tuple[str, ...]) -> None:
    """Check that a witness module imports and asserts its contract symbols.

    Parameters
    ----------
    text : str
        Witness module source.
    subject : str
        File label used in failure messages.
    symbols : tuple[str, ...]
        Contract symbols the module must call.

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
