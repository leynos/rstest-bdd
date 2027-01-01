"""Validate the structure and file layout of the Verus proof registry."""

import itertools as it
import operator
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
    """Validate a repository file and return its normalized POSIX path."""
    candidate = _require_string(text, subject)
    resolved = _repository_path(root, candidate, subject)
    if not resolved.is_file():
        msg = f"{subject} is not a file: {candidate}"
        raise RegistryError(msg)
    return resolved.relative_to(root.resolve()).as_posix()


def _parse_items[T](
    raw: object,
    subject: str,
    item_parser: cabc.Callable[[object], T],
    empty_message: str,
) -> tuple[T, ...]:
    """Parse a non-empty JSON list, refusing an empty result."""
    items = tuple(item_parser(item) for item in _require_list(raw, subject))
    if not items:
        msg = empty_message
        raise RegistryError(msg)
    return items


def _region_bounds(
    control_id: str, region: str, match: re.Match[str]
) -> tuple[int, int]:
    """Validate and return the one-based first and last region lines."""
    start = int(match.group("start"))
    end_text = match.group("end")
    end = start if end_text is None else int(end_text)
    if start < 1 or end < start:
        msg = f"control {control_id} region has an invalid line range: {region}"
        raise RegistryError(msg)
    return start, end


def _region_file(
    root: Path, control_id: str, region_path: object, kernel: str
) -> tuple[str, Path]:
    """Normalize a control region path and require its owning kernel tree."""
    normalized = _require_file(root, region_path, f"control {control_id} region path")
    resolved = (root / normalized).resolve()
    tree = (root / "verus" / kernel).resolve()
    if resolved != tree and tree not in resolved.parents:
        msg = f"control {control_id} region is outside verus/{kernel}/: {normalized}"
        raise RegistryError(msg)
    return normalized, resolved


def _parse_region(
    root: Path, control_id: str, text: object, kernel: str
) -> tuple[str, str]:
    """Validate a control region and return it with its normalized path."""
    region = _require_string(text, f"control {control_id} region")
    match = _REGION.match(region)
    if match is None:
        msg = f"control {control_id} region must be path[:start[-end]]: {region}"
        raise RegistryError(msg)
    _, end = _region_bounds(control_id, region, match)
    region_path, resolved = _region_file(root, control_id, match.group("path"), kernel)
    if end > len(resolved.read_text(encoding="utf-8").splitlines()):
        msg = f"control {control_id} region exceeds {region_path}: {region}"
        raise RegistryError(msg)
    return region, region_path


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
    region, region_path = _parse_region(root, control_id, raw.get("region"), kernel)
    return ControlEntry(control_id, entry, region, region_path)


def _require_proof_input_tree(root: Path, root_id: str, item: str) -> None:
    """Require a normalized proof input to sit in the positive proof tree."""
    tree = (root / "verus" / root_id).resolve()
    negative = tree / "negative"
    resolved = (root / item).resolve()
    if resolved != tree and tree not in resolved.parents:
        msg = f"root {root_id} proof input is outside its proof tree: {item}"
        raise RegistryError(msg)
    if resolved == negative or negative in resolved.parents:
        msg = f"root {root_id} proof input is in the negative control tree: {item}"
        raise RegistryError(msg)


def _parse_inputs(
    root: Path, root_id: str, proof_root: str, raw: object
) -> tuple[str, ...]:
    """Parse and validate the proof inputs of one root."""
    inputs = _parse_items(
        raw,
        f"root {root_id} proof inputs",
        lambda item: _require_file(root, item, f"root {root_id} proof input"),
        f"root {root_id} must name at least one proof input",
    )
    if proof_root not in inputs:
        msg = f"root {root_id} proof inputs must include its proof root"
        raise RegistryError(msg)
    for item in inputs:
        _require_proof_input_tree(root, root_id, item)
    return inputs


def _parse_root_header(root: Path, raw: dict[object, object]) -> tuple[str, str]:
    """Parse a root's identifier and normalized proof-root path."""
    root_id = _require_string(raw.get("id"), "root id")
    if _IDENTIFIER.match(root_id) is None:
        msg = f"root id must be a lower-case identifier: {root_id}"
        raise RegistryError(msg)
    proof_root = _require_string(raw.get("proof_root"), f"root {root_id} proof root")
    layout = _ROOT_LAYOUT.match(proof_root)
    if layout is None or layout.group("kernel") != root_id:
        msg = f"root {root_id} proof root must be verus/{root_id}/main.rs"
        raise RegistryError(msg)
    normalized = _require_file(root, proof_root, f"root {root_id} proof root")
    return root_id, normalized


def _parse_bridge_check(root_id: str, raw: object) -> str:
    """Parse and validate a root's bridge-check handler name."""
    bridge = _require_string(raw, f"root {root_id} bridge check")
    if bridge not in KNOWN_BRIDGE_CHECKS:
        msg = f"root {root_id} names unknown bridge check: {bridge}"
        raise RegistryError(msg)
    return bridge


def _parse_root(root: Path, raw: object) -> ProofRoot:
    """Parse one proof root entry and check its layout and identifier."""
    if not isinstance(raw, dict):
        msg = "each proof root entry must be an object"
        raise RegistryError(msg)
    root_id, proof_root = _parse_root_header(root, raw)
    bridge = _parse_bridge_check(root_id, raw.get("bridge_check"))
    symbols = _parse_items(
        raw.get("witness_symbols"),
        f"root {root_id} witness symbols",
        lambda item: _require_symbol(item, f"root {root_id} witness symbol"),
        f"root {root_id} must name at least one witness symbol",
    )
    _require_unique(symbols, f"witness symbol in root {root_id}")
    module_entry = _require_file(
        root, raw.get("module_entry"), f"root {root_id} module entry"
    )
    sources = _parse_items(
        raw.get("production_sources"),
        f"root {root_id} production sources",
        lambda item: _require_file(root, item, f"root {root_id} production source"),
        f"root {root_id} must name at least one production source",
    )
    inputs = _parse_inputs(root, root_id, proof_root, raw.get("proof_inputs"))
    controls = _parse_items(
        raw.get("controls"),
        f"root {root_id} controls",
        lambda item: _parse_control(root, item, root_id),
        f"root {root_id} must register at least one negative control",
    )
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


def _require_negative_registered(item: str, path: Path, controls: set[str]) -> None:
    """Require every negative main file to be registered as a control."""
    if item in controls:
        return
    if path.name.startswith("main"):
        msg = f"unregistered negative control entry: {item}"
        raise RegistryError(msg)


def _registered_paths(registry: VerusRegistry) -> tuple[set[str], set[str]]:
    """Return registered positive input and control entry paths."""
    inputs = set(it.chain.from_iterable(entry.proof_inputs for entry in registry.roots))
    controls = {control.entry for _, control in registry.controls}
    return inputs, controls


def _check_layout_registration(root: Path, registry: VerusRegistry) -> None:
    """Require every proof file and negative control under ``verus/`` registered."""
    registered_inputs, control_entries = _registered_paths(registry)
    tree = root / "verus"
    if not tree.is_dir():
        return
    for path in sorted(tree.rglob("*.rs")):
        item = path.relative_to(root).as_posix()
        if path.parent.name == "negative":
            _require_negative_registered(item, path, control_entries)
            continue
        if item not in registered_inputs:
            msg = f"unregistered proof input file: {item}"
            raise RegistryError(msg)


def _require_trigger_prefix(root: Path, pattern: str, subject: str) -> None:
    """Require a wildcard trigger's prefix to name an existing repository path."""
    prefix = pattern.split("*", 1)[0].rstrip("/")
    if not prefix or pattern.startswith("/"):
        msg = f"{subject} must have a repository-relative prefix: {pattern}"
        raise RegistryError(msg)
    if not _exists_beneath(root, prefix):
        msg = f"{subject} escapes or matches nothing: {pattern}"
        raise RegistryError(msg)


def _exists_beneath(root: Path, prefix: str) -> bool:
    """Return whether *prefix* resolves to a path inside *root* that exists."""
    resolved_root = root.resolve()
    base = (resolved_root / prefix).resolve()
    return (base == resolved_root or resolved_root in base.parents) and base.exists()


def _trigger_pattern(root: Path, text: object, subject: str) -> str:
    """Validate one CI path-filter pattern and return it as written."""
    pattern = _require_string(text, subject)
    if "**" not in pattern:
        _require_file(root, pattern, subject)
        return pattern
    _require_trigger_prefix(root, pattern, subject)
    return pattern


def _require_unique_registry_fields(roots: tuple[ProofRoot, ...]) -> None:
    """Refuse duplicate identifiers, paths, and controls across roots."""
    controls = tuple(
        it.chain.from_iterable(map(operator.attrgetter("controls"), roots))
    )
    _require_unique(map(operator.attrgetter("id"), roots), "root id")
    _require_unique(registry_proof_roots(roots), "proof root")
    _require_unique(
        it.chain.from_iterable(map(operator.attrgetter("proof_inputs"), roots)),
        "proof input",
    )
    _require_unique(map(operator.attrgetter("id"), controls), "control id")
    _require_unique(map(operator.attrgetter("entry"), controls), "control entry")
    _require_unique(
        it.chain.from_iterable(map(operator.attrgetter("production_sources"), roots)),
        "production source",
    )


def validate_document(root: Path, document: object) -> VerusRegistry:
    """Validate a decoded registry document and return the typed registry.

    Parameters
    ----------
    root : pathlib.Path
        Repository root against which paths and files are resolved.
    document : object
        Decoded JSON document to validate.

    Returns
    -------
    VerusRegistry
        The validated typed registry.

    Raises
    ------
    RegistryError
        Raised when the document is malformed, contains a duplicate or
        inconsistent entry, or names missing, escaped, or misrouted files.
    """
    if not isinstance(document, dict):
        msg = "proof registry must be a JSON object"
        raise RegistryError(msg)
    if document.get("schema_version") != SCHEMA_VERSION:
        msg = f"proof registry schema_version must be {SCHEMA_VERSION}"
        raise RegistryError(msg)
    registry = _parse_registry(root, document)
    _check_layout_registration(root, registry)
    return registry


def _parse_registry(root: Path, document: dict[str, object]) -> VerusRegistry:
    """Parse and cross-check the registry's roots and shared triggers."""
    shared = tuple(
        _trigger_pattern(root, item, "shared trigger path")
        for item in _require_list(
            document.get("shared_trigger_paths"), "shared trigger paths"
        )
    )
    roots = _parse_items(
        document.get("roots"),
        "proof roots",
        lambda item: _parse_root(root, item),
        "proof registry must register at least one root",
    )
    _require_unique(shared, "shared trigger path")
    _require_unique_registry_fields(roots)
    return VerusRegistry(roots=roots, shared_trigger_paths=shared)
