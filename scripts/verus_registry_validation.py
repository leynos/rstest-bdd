"""Validate the structure and file layout of the Verus proof registry."""

import re
import typing as typ
from pathlib import Path

from verus_registry_model import (
    KNOWN_BRIDGE_CHECKS,
    SCHEMA_VERSION,
    ControlEntry,
    ProofRoot,
    RegistryError,
    VerusRegistry,
    registry_proof_roots,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

_IDENTIFIER = re.compile(r"^[a-z][a-z0-9_]*$")
_SYMBOL = re.compile(r"^[a-z_][a-z0-9_]*$")
_REGION = re.compile(r"^(?P<path>.+?):(?P<start>\d+)(?:-(?P<end>\d+))?$")
_ROOT_LAYOUT = re.compile(r"^verus/(?P<kernel>[^/]+)/main\.rs$")
_CONTROL_LAYOUT = re.compile(
    r"^verus/(?P<kernel>[^/]+)/negative/main_(?P<name>[a-z0-9_]+)\.rs$"
)


def _require_string(value: object, subject: str) -> str:
    """Return a non-empty string, refusing any other JSON value."""
    if not isinstance(value, str) or not value:
        msg = f"{subject} must be a non-empty string"
        raise RegistryError(msg)
    return value


def _require_list(value: object, subject: str) -> list[object]:
    """Return a list value, refusing any other JSON value."""
    if not isinstance(value, list):
        msg = f"{subject} must be a list"
        raise RegistryError(msg)
    return value


def _require_symbol(value: object, subject: str) -> str:
    """Return a Rust identifier symbol, refusing any other JSON value."""
    symbol = _require_string(value, subject)
    if _SYMBOL.match(symbol) is None:
        msg = f"{subject} must be a Rust identifier: {symbol}"
        raise RegistryError(msg)
    return symbol


def _repository_path(root: Path, text: object, subject: str) -> Path:
    """Resolve a repository-relative path and refuse one leaving the root."""
    candidate = _require_string(text, subject)
    if Path(candidate).is_absolute():
        msg = f"{subject} must be repository-relative: {candidate}"
        raise RegistryError(msg)
    resolved_root = root.resolve()
    resolved = (resolved_root / candidate).resolve()
    if resolved != resolved_root and resolved_root not in resolved.parents:
        msg = f"{subject} escapes the repository root: {candidate}"
        raise RegistryError(msg)
    if not resolved.exists():
        msg = f"{subject} does not exist: {candidate}"
        raise RegistryError(msg)
    return resolved


def _require_file(root: Path, text: object, subject: str) -> str:
    """Validate a repository file path and return it as written."""
    candidate = _require_string(text, subject)
    resolved = _repository_path(root, candidate, subject)
    if not resolved.is_file():
        msg = f"{subject} is not a file: {candidate}"
        raise RegistryError(msg)
    return candidate


def _parse_region(root: Path, control_id: str, text: object, kernel: str) -> str:
    """Validate a control's region, including its owning proof tree."""
    region = _require_string(text, f"control {control_id} region")
    match = _REGION.match(region)
    if match is None:
        msg = f"control {control_id} region must be path[:start[-end]]: {region}"
        raise RegistryError(msg)
    start = int(match.group("start"))
    end_text = match.group("end")
    end = start if end_text is None else int(end_text)
    if start < 1 or end < start:
        msg = f"control {control_id} region has an invalid line range: {region}"
        raise RegistryError(msg)
    region_path = _require_file(
        root, match.group("path"), f"control {control_id} region path"
    )
    resolved = (root / region_path).resolve()
    tree = (root / "verus" / kernel).resolve()
    if resolved != tree and tree not in resolved.parents:
        msg = f"control {control_id} region is outside verus/{kernel}/: {region_path}"
        raise RegistryError(msg)
    if end > len(resolved.read_text(encoding="utf-8").splitlines()):
        msg = f"control {control_id} region exceeds {region_path}: {region}"
        raise RegistryError(msg)
    return region


def _parse_control(root: Path, raw: object, kernel: str) -> ControlEntry:
    """Parse one control entry and check it sits in the owning kernel layout."""
    if not isinstance(raw, dict):
        msg = "each control entry must be an object"
        raise RegistryError(msg)
    control_id = _require_string(raw.get("id"), "control id")
    entry = _require_file(root, raw.get("entry"), f"control {control_id} entry")
    layout = _CONTROL_LAYOUT.match(entry)
    if layout is None or layout.group("kernel") != kernel:
        msg = (
            f"control {control_id} entry must match "
            f"verus/{kernel}/negative/main_*.rs: {entry}"
        )
        raise RegistryError(msg)
    region = _parse_region(root, control_id, raw.get("region"), kernel)
    return ControlEntry(control_id, entry, region)


def _parse_witness_symbols(root_id: str, raw: object) -> tuple[str, ...]:
    """Parse and validate the witness symbols of one root."""
    symbols = tuple(
        _require_symbol(item, f"root {root_id} witness symbol")
        for item in _require_list(raw, f"root {root_id} witness symbols")
    )
    if not symbols:
        msg = f"root {root_id} must name at least one witness symbol"
        raise RegistryError(msg)
    _require_unique(symbols, f"witness symbol in root {root_id}")
    return symbols


def _parse_sources(root: Path, root_id: str, raw: object) -> tuple[str, ...]:
    """Parse and validate the production sources of one root."""
    sources = tuple(
        _require_file(root, item, f"root {root_id} production source")
        for item in _require_list(raw, f"root {root_id} production sources")
    )
    if not sources:
        msg = f"root {root_id} must name at least one production source"
        raise RegistryError(msg)
    return sources


def _parse_inputs(
    root: Path, root_id: str, proof_root: str, raw: object
) -> tuple[str, ...]:
    """Parse and validate the proof inputs of one root."""
    inputs = tuple(
        _require_file(root, item, f"root {root_id} proof input")
        for item in _require_list(raw, f"root {root_id} proof inputs")
    )
    if proof_root not in inputs:
        msg = f"root {root_id} proof inputs must include its proof root"
        raise RegistryError(msg)
    for item in inputs:
        if not item.startswith(f"verus/{root_id}/") or "/negative/" in item:
            msg = f"root {root_id} proof input is outside its proof tree: {item}"
            raise RegistryError(msg)
    return inputs


def _parse_controls(root: Path, root_id: str, raw: object) -> tuple[ControlEntry, ...]:
    """Parse and validate the negative controls of one root."""
    controls = tuple(
        _parse_control(root, item, root_id)
        for item in _require_list(raw, f"root {root_id} controls")
    )
    if not controls:
        msg = f"root {root_id} must register at least one negative control"
        raise RegistryError(msg)
    return controls


def _parse_root(root: Path, raw: object) -> ProofRoot:
    """Parse one proof root entry and check its layout and identifier."""
    if not isinstance(raw, dict):
        msg = "each proof root entry must be an object"
        raise RegistryError(msg)
    root_id = _require_string(raw.get("id"), "root id")
    if _IDENTIFIER.match(root_id) is None:
        msg = f"root id must be a lower-case identifier: {root_id}"
        raise RegistryError(msg)
    proof_root = _require_string(raw.get("proof_root"), f"root {root_id} proof root")
    layout = _ROOT_LAYOUT.match(proof_root)
    if layout is None or layout.group("kernel") != root_id:
        msg = f"root {root_id} proof root must be verus/{root_id}/main.rs"
        raise RegistryError(msg)
    _require_file(root, proof_root, f"root {root_id} proof root")
    bridge = _require_string(raw.get("bridge_check"), f"root {root_id} bridge check")
    if bridge not in KNOWN_BRIDGE_CHECKS:
        msg = f"root {root_id} names unknown bridge check: {bridge}"
        raise RegistryError(msg)
    symbols = _parse_witness_symbols(root_id, raw.get("witness_symbols"))
    module_entry = _require_file(
        root, raw.get("module_entry"), f"root {root_id} module entry"
    )
    sources = _parse_sources(root, root_id, raw.get("production_sources"))
    inputs = _parse_inputs(root, root_id, proof_root, raw.get("proof_inputs"))
    controls = _parse_controls(root, root_id, raw.get("controls"))
    return ProofRoot(
        id=root_id,
        module_entry=module_entry,
        production_sources=sources,
        proof_root=proof_root,
        bridge_check=bridge,
        witness_symbols=symbols,
        proof_inputs=inputs,
        controls=controls,
    )


def _require_unique(values: cabc.Iterable[str], subject: str) -> None:
    """Refuse any repeated value with a message naming it."""
    seen: set[str] = set()
    for value in values:
        if value in seen:
            msg = f"duplicate {subject}: {value}"
            raise RegistryError(msg)
        seen.add(value)


def _check_layout_registration(root: Path, registry: VerusRegistry) -> None:
    """Require every proof file and negative control under ``verus/`` registered."""
    registered_inputs = {
        item for root_entry in registry.roots for item in root_entry.proof_inputs
    }
    control_entries = {control.entry for _, control in registry.controls}
    tree = root / "verus"
    if not tree.is_dir():
        return
    for path in sorted(tree.rglob("*.rs")):
        item = path.relative_to(root).as_posix()
        if path.parent.name == "negative":
            if item in control_entries:
                continue
            if path.name.startswith("main"):
                msg = f"unregistered negative control entry: {item}"
                raise RegistryError(msg)
            continue
        if item not in registered_inputs:
            msg = f"unregistered proof input file: {item}"
            raise RegistryError(msg)


def _trigger_pattern(root: Path, text: object, subject: str) -> str:
    """Validate one CI path-filter pattern and return it as written."""
    pattern = _require_string(text, subject)
    resolved_root = root.resolve()
    prefix = pattern.split("*", 1)[0]
    if "**" not in pattern:
        _require_file(root, pattern, subject)
        return pattern
    if not prefix or pattern.startswith("/"):
        msg = f"{subject} must have a repository-relative prefix: {pattern}"
        raise RegistryError(msg)
    base = (resolved_root / prefix.rstrip("/")).resolve()
    if base != resolved_root and resolved_root not in base.parents:
        msg = f"{subject} escapes the repository root: {pattern}"
        raise RegistryError(msg)
    if not base.exists():
        msg = f"{subject} matches nothing: {pattern}"
        raise RegistryError(msg)
    return pattern


def _pairs(
    roots: tuple[ProofRoot, ...],
) -> tuple[tuple[ProofRoot, ControlEntry], ...]:
    """Return each control paired with its owning root."""
    return tuple((root, control) for root in roots for control in root.controls)


def validate_document(root: Path, document: object) -> VerusRegistry:
    """Validate a decoded registry document and return the typed registry."""
    if not isinstance(document, dict):
        msg = "proof registry must be a JSON object"
        raise RegistryError(msg)
    if document.get("schema_version") != SCHEMA_VERSION:
        msg = f"proof registry schema_version must be {SCHEMA_VERSION}"
        raise RegistryError(msg)
    shared = tuple(
        _trigger_pattern(root, item, "shared trigger path")
        for item in _require_list(
            document.get("shared_trigger_paths"), "shared trigger paths"
        )
    )
    roots = tuple(
        _parse_root(root, item)
        for item in _require_list(document.get("roots"), "proof roots")
    )
    if not roots:
        msg = "proof registry must register at least one root"
        raise RegistryError(msg)
    _require_unique(shared, "shared trigger path")
    _require_unique((root_entry.id for root_entry in roots), "root id")
    _require_unique(registry_proof_roots(roots), "proof root")
    _require_unique(
        (item for root_entry in roots for item in root_entry.proof_inputs),
        "proof input",
    )
    _require_unique(
        (control.id for _, control in _pairs(roots)),
        "control id",
    )
    _require_unique(
        (control.entry for _, control in _pairs(roots)),
        "control entry",
    )
    _require_unique(
        (source for root_entry in roots for source in root_entry.production_sources),
        "production source",
    )
    registry = VerusRegistry(roots=roots, shared_trigger_paths=shared)
    _check_layout_registration(root, registry)
    return registry
