"""Data model and constants for the authoritative Verus proof registry."""

import dataclasses as dc
import posixpath
import re
import typing as typ
from pathlib import Path

REGISTRY_PATH = Path("tools/verus/roots.json")
SCHEMA_VERSION = 1
KNOWN_BRIDGE_CHECKS: typ.Final[tuple[str, ...]] = ("harness_borrow", "step_resolution")
_REGION = re.compile(r"^(?P<path>.+?):(?P<start>\d+)(?:-(?P<end>\d+))?$")
_ROOT_LAYOUT = re.compile(r"^verus/(?P<kernel>[^/]+)/main\.rs$")


class RegistryError(Exception):
    """The proof registry is missing, malformed or inconsistent."""


@dc.dataclass(frozen=True, slots=True)
class ControlEntry:
    """One seeded negative control and the region it must fail in."""

    id: str
    entry: str
    region: str

    @property
    def region_path(self) -> str:
        """The region's file path with ``..`` segments resolved."""
        match = _REGION.match(self.region)
        if match is None:
            msg = f"control {self.id} has malformed region: {self.region}"
            raise RegistryError(msg)
        return posixpath.normpath(match.group("path"))


@dc.dataclass(frozen=True, slots=True)
class ProofRoot:
    """One verified production kernel and its registration data."""

    id: str
    module_entry: str
    production_sources: tuple[str, ...]
    proof_root: str
    bridge_check: str
    witness_symbols: tuple[str, ...]
    proof_inputs: tuple[str, ...]
    controls: tuple[ControlEntry, ...]

    @property
    def kernel(self) -> str:
        """The proof-tree directory name for this root."""
        match = _ROOT_LAYOUT.match(self.proof_root)
        if match is None:
            msg = f"root {self.id} is outside the verus/<kernel>/main.rs layout"
            raise RegistryError(msg)
        return match.group("kernel")

    def trigger_paths(self) -> tuple[str, ...]:
        """Return every repository path whose change must run this proof."""
        paths = [self.module_entry, *self.production_sources, *self.proof_inputs]
        for control in self.controls:
            paths.extend((control.entry, control.region_path))
        return tuple(dict.fromkeys(paths))


@dc.dataclass(frozen=True, slots=True)
class VerusRegistry:
    """The validated registry: ordered roots and shared trigger paths."""

    roots: tuple[ProofRoot, ...]
    shared_trigger_paths: tuple[str, ...]

    @property
    def proof_roots(self) -> tuple[str, ...]:
        """Every registered positive proof root, in order."""
        return tuple(root.proof_root for root in self.roots)

    @property
    def controls(self) -> tuple[tuple[ProofRoot, ControlEntry], ...]:
        """Every control paired with the root that owns it."""
        return tuple(
            (root, control) for root in self.roots for control in root.controls
        )

    def trigger_paths(self) -> tuple[str, ...]:
        """Return the shared and per-root path triggers, deduplicated."""
        paths = list(self.shared_trigger_paths)
        for root in self.roots:
            paths.extend(root.trigger_paths())
        return tuple(dict.fromkeys(paths))


def registry_proof_roots(roots: tuple[ProofRoot, ...]) -> tuple[str, ...]:
    """Return the proof root paths of *roots* in order."""
    return tuple(root.proof_root for root in roots)
