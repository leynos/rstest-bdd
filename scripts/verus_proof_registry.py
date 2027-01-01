"""Load and validate the authoritative Verus proof registry.

One registry file, ``tools/verus/roots.json``, names every production source,
proof root, bridge check, witness symbol, proof input and seeded negative
control the proof gates read. The Make targets, lint bridge check, and proof
workflow derive their inputs from this module, so a root cannot be wired into
one gate and silently omitted from another.
"""

import json
import typing as typ

from verus_registry_model import (
    KNOWN_BRIDGE_CHECKS,
    REGISTRY_PATH,
    SCHEMA_VERSION,
    ControlEntry,
    ProofRoot,
    RegistryError,
    VerusRegistry,
    registry_proof_roots,
)
from verus_registry_validation import validate_document

if typ.TYPE_CHECKING:
    from pathlib import Path

__all__ = [
    "KNOWN_BRIDGE_CHECKS",
    "REGISTRY_PATH",
    "SCHEMA_VERSION",
    "ControlEntry",
    "ProofRoot",
    "RegistryError",
    "VerusRegistry",
    "load_registry",
    "registry_proof_roots",
]


def load_registry(root: Path) -> VerusRegistry:
    """Load and validate ``tools/verus/roots.json`` beneath *root*.

    Parameters
    ----------
    root : pathlib.Path
        Repository root containing ``tools/verus/roots.json``.

    Returns
    -------
    VerusRegistry
        The validated registry with ordered roots and shared trigger paths.

    Raises
    ------
    RegistryError
        If the file is missing, malformed, or fails any containment,
        existence, uniqueness, layout, witness or region check.
    """
    registry_file = root / REGISTRY_PATH
    if not registry_file.is_file():
        msg = f"proof registry does not exist: {REGISTRY_PATH}"
        raise RegistryError(msg)
    try:
        document = json.loads(registry_file.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        msg = f"proof registry is unreadable: {error}"
        raise RegistryError(msg) from error
    return validate_document(root, document)
