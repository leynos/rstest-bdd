"""Check registry-driven linkage between proof roots and production sources.

The bridge checks verify contracts and twin declarations inside the registered
production files. This module closes the surrounding graph: each registered
production module must resolve from its Cargo module entry, each proof root
must import the registered production sources with unconditional top-level
``mod`` declarations, every registered proof input must be reachable from its
root, witnesses must assert registered contract symbols, and every negative
control must import the file its diagnostic region names.
"""

import re
import typing as typ
from pathlib import Path

from verus_bridge_common import (
    is_conditional,
    module_declarations,
    require_imported,
    require_module_declaration,
    require_witness,
)
from verus_kernel_bridge_declarations import (
    BridgeError,
    attached_attributes,
    brace_depths,
    strip_comments,
)

if typ.TYPE_CHECKING:
    from verus_proof_registry import ControlEntry, ProofRoot

_PATH_ATTRIBUTE = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
_PRODUCTION_ITEM = re.compile(
    r"\b(?:fn|struct|enum|type|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)"
)
_DEFINITION = r"\b(?:fn|struct|enum|type|const|static)\s+{name}\b"


def _relative(root: Path, path: Path) -> str:
    """Return *path* relative to *root* when it lies inside it."""
    resolved_root = root.resolve()
    resolved = path.resolve()
    if resolved == resolved_root or resolved_root in resolved.parents:
        return resolved.relative_to(resolved_root).as_posix()
    return resolved.as_posix()


def _module_path(proof_root: Path, name: str, attributes: list[str]) -> Path:
    """Resolve one unconditional top-level module declaration to its file."""
    base = proof_root.parent
    for attribute in attributes:
        match = _PATH_ATTRIBUTE.fullmatch(attribute)
        if match is not None:
            return (base / match.group(1)).resolve()
    candidates = [base / f"{name}.rs", base / name / "mod.rs"]
    existing = [candidate.resolve() for candidate in candidates if candidate.is_file()]
    if len(existing) != 1:
        msg = (
            f"{proof_root} module {name} does not resolve to exactly one file: "
            f"{candidates}"
        )
        raise BridgeError(msg)
    return existing[0]


def _declared_module(
    proof_root: Path,
    active: str,
    declared: dict[str, Path],
    match: re.Match[str],
) -> None:
    """Validate and record one unconditional top-level module declaration."""
    name = match.group("name")
    attributes = attached_attributes(active[: match.start()])
    if any(is_conditional(attribute) for attribute in attributes):
        msg = f"{proof_root} declares module {name} conditionally"
        raise BridgeError(msg)
    if brace_depths(active)[match.start()] != 0:
        msg = f"{proof_root} declares module {name} inside a nested scope"
        raise BridgeError(msg)
    if name in declared:
        msg = f"{proof_root} declares module {name} more than once"
        raise BridgeError(msg)
    declared[name] = _module_path(proof_root, name, attributes)


def _declared_modules(proof_root: Path, active: str) -> dict[str, Path]:
    """Return every unconditional top-level module declaration of a proof root."""
    declared: dict[str, Path] = {}
    for match in module_declarations(active):
        _declared_module(proof_root, active, declared, match)
    return declared


def _production_modules(entry: ProofRoot) -> dict[str, Path]:
    """Return production module names mapped to their repository paths."""
    return {Path(source).stem: Path(source) for source in entry.production_sources}


def _check_production_modules(root: Path, entry: ProofRoot) -> None:
    """Check Cargo module entries and proof-root imports name production files."""
    for module, source in _production_modules(entry).items():
        require_module_declaration(root, Path(entry.module_entry), module, source)
        require_imported(root, Path(entry.proof_root), module, source)


def _resolve_proof_paths(
    root: Path, entry: ProofRoot
) -> tuple[Path, set[Path], set[Path]]:
    """Return the resolved proof root, production, and input paths."""
    proof_path = (root / entry.proof_root).resolve()
    production = {(root / source).resolve() for source in entry.production_sources}
    inputs = {(root / item).resolve() for item in entry.proof_inputs}
    return proof_path, production, inputs


def _check_declared_inputs(
    root: Path,
    entry: ProofRoot,
    declared: dict[str, Path],
    resolved_sets: tuple[set[Path], set[Path]],
) -> set[Path]:
    """Check every declared non-production module resolves to a proof input."""
    production, inputs = resolved_sets
    imported_inputs: set[Path] = set()
    for name, resolved in declared.items():
        if resolved in production:
            continue
        if resolved not in inputs:
            msg = (
                f"{entry.proof_root} declares module {name} resolving to "
                f"unregistered file {_relative(root, resolved)}"
            )
            raise BridgeError(msg)
        imported_inputs.add(resolved)
    return imported_inputs


def _check_positive_modules(root: Path, entry: ProofRoot) -> None:
    """Check proof inputs are reachable and no unregistered module is imported."""
    proof_path, production, inputs = _resolve_proof_paths(root, entry)
    active = strip_comments(proof_path.read_text(encoding="utf-8"))
    declared = _declared_modules(proof_path, active)
    imported_inputs = _check_declared_inputs(
        root, entry, declared, (production, inputs)
    )
    for item in entry.proof_inputs:
        resolved = (root / item).resolve()
        if resolved == proof_path:
            continue
        if resolved not in imported_inputs:
            msg = (
                f"proof input {item} is not declared by {entry.proof_root}; "
                "a disconnected proof file cannot be verified"
            )
            raise BridgeError(msg)


def _check_witnesses(root: Path, entry: ProofRoot) -> None:
    """Check the witness module imports and asserts registered contract symbols."""
    witness_rel = [
        item for item in entry.proof_inputs if Path(item).name == "witnesses.rs"
    ]
    if not witness_rel:
        msg = f"root {entry.id} has no registered witnesses.rs proof input"
        raise BridgeError(msg)
    witness_path = root / witness_rel[0]
    require_witness(
        witness_path.read_text(encoding="utf-8"),
        witness_rel[0],
        entry.witness_symbols,
    )
    production_text = "\n".join(
        strip_comments((root / source).read_text(encoding="utf-8"))
        for source in entry.production_sources
    )
    for symbol in entry.witness_symbols:
        if re.search(rf"\bcrate::spec::{re.escape(symbol)}\b", production_text) is None:
            msg = (
                f"root {entry.id} witness symbol {symbol} is not named by a "
                "registered production contract"
            )
            raise BridgeError(msg)


def _check_no_copied_implementations(root: Path, entry: ProofRoot) -> None:
    """Reject proof inputs that redefine registered production items."""
    production_names: set[str] = set()
    for source in entry.production_sources:
        active = strip_comments((root / source).read_text(encoding="utf-8"))
        production_names.update(_PRODUCTION_ITEM.findall(active))
    definitions = [
        (name, re.compile(_DEFINITION.format(name=re.escape(name))))
        for name in sorted(production_names)
    ]
    for item in entry.proof_inputs:
        active = strip_comments((root / item).read_text(encoding="utf-8"))
        for name, pattern in definitions:
            if pattern.search(active):
                msg = (
                    f"proof input {item} redefines production item {name}; "
                    "the proof must use the imported production implementation"
                )
                raise BridgeError(msg)


def _path_imports(entry_path: Path, active: str) -> set[Path]:
    """Return the files a negative control imports through #[path]."""
    return {
        (entry_path.parent / match.group(1)).resolve()
        for match in _PATH_ATTRIBUTE.finditer(active)
    }


def _check_control_region(root: Path, control: ControlEntry) -> None:
    """Require a negative control to import the file its region names."""
    entry_path = root / control.entry
    active = strip_comments(entry_path.read_text(encoding="utf-8"))
    imported = _path_imports(entry_path, active)
    region_file = (root / control.region_path).resolve()
    if region_file not in imported:
        msg = (
            f"control {control.id} imports no file at its diagnostic region "
            f"path {control.region_path}"
        )
        raise BridgeError(msg)


def check_root_linkage(root: Path, entry: ProofRoot) -> None:
    """Run every generic proof-to-production linkage check for one root.

    Parameters
    ----------
    root : pathlib.Path
        Repository root.
    entry : ProofRoot
        Validated root entry whose production sources and proof inputs are
        checked.

    Notes
    -----
    A failing module, import, witness, copied definition, or control region
    surfaces as ``BridgeError`` from the helper that detected it.
    """
    _check_production_modules(root, entry)
    _check_positive_modules(root, entry)
    _check_witnesses(root, entry)
    _check_no_copied_implementations(root, entry)
    for control in entry.controls:
        _check_control_region(root, control)
