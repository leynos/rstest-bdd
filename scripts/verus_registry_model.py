"""Data model and constants for the authoritative Verus proof registry."""

import dataclasses as dc
import re
import typing as typ
from pathlib import Path

REGISTRY_PATH = Path("tools/verus/roots.json")
SCHEMA_VERSION = 1
KNOWN_BRIDGE_CHECKS: typ.Final[tuple[str, ...]] = ("harness_borrow", "step_resolution")
_ROOT_LAYOUT = re.compile(r"^verus/(?P<kernel>[^/]+)/main\.rs$")


class RegistryError(Exception):
    """The proof registry is missing, malformed or inconsistent."""


@dc.dataclass(frozen=True, slots=True)
class ControlEntry:
    """One seeded negative control and the region it must fail in.

    Attributes
    ----------
    id : str
        Unique control identifier, such as ``N0``.
    entry : str
        Repository-relative POSIX path of the control entry file.
    region : str
        Registered diagnostic region as written, ``path[:start[-end]]``.
    region_path : str
        Repository-relative POSIX path of the region file, normalized from
        the path part of ``region`` during validation.
    """

    id: str
    entry: str
    region: str
    region_path: str


@dc.dataclass(frozen=True, slots=True)
class ProofRoot:
    """One verified production kernel and its registration data.

    Attributes
    ----------
    id : str
        Registry identifier and proof-tree directory name.
    module_entry : str
        Repository-relative POSIX path of the Cargo module entry.
    production_sources : tuple[str, ...]
        Repository-relative POSIX paths of the proof's production sources.
    proof_root : str
        Repository-relative POSIX path of the positive proof root.
    bridge_check : str
        Name of the root-specific bridge check handler.
    witness_symbols : tuple[str, ...]
        Contract symbols the witness module must import and assert.
    proof_inputs : tuple[str, ...]
        Repository-relative POSIX paths of every positive proof input.
    controls : tuple[ControlEntry, ...]
        Seeded negative controls owned by the root.
    """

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
        """The proof-tree directory name for this root.

        Returns
        -------
        str
            Kernel directory name from the ``verus/<kernel>/main.rs`` layout.

        Raises
        ------
        RegistryError
            If ``proof_root`` is outside the registered layout.
        """
        match = _ROOT_LAYOUT.match(self.proof_root)
        if match is None:
            msg = f"root {self.id} is outside the verus/<kernel>/main.rs layout"
            raise RegistryError(msg)
        return match.group("kernel")

    def trigger_paths(self) -> tuple[str, ...]:
        """Return every repository path whose change must run this proof.

        Returns
        -------
        tuple[str, ...]
            Deduplicated module, production, proof-input, control, and region
            paths in registration order.
        """
        paths = [self.module_entry, *self.production_sources, *self.proof_inputs]
        for control in self.controls:
            paths.extend((control.entry, control.region_path))
        return tuple(dict.fromkeys(paths))


@dc.dataclass(frozen=True, slots=True)
class VerusRegistry:
    """The validated registry: ordered roots and shared trigger paths.

    Attributes
    ----------
    roots : tuple[ProofRoot, ...]
        Registered roots in registry order.
    shared_trigger_paths : tuple[str, ...]
        Repository paths that trigger proof runs for every root.
    """

    roots: tuple[ProofRoot, ...]
    shared_trigger_paths: tuple[str, ...]

    @property
    def proof_roots(self) -> tuple[str, ...]:
        """Every registered positive proof root, in order.

        Returns
        -------
        tuple[str, ...]
            Registered proof root paths.
        """
        return tuple(root.proof_root for root in self.roots)

    @property
    def controls(self) -> tuple[tuple[ProofRoot, ControlEntry], ...]:
        """Every control paired with the root that owns it.

        Returns
        -------
        tuple[tuple[ProofRoot, ControlEntry], ...]
            ``(root, control)`` pairs in registry order.
        """
        return tuple(
            (root, control) for root in self.roots for control in root.controls
        )

    def trigger_paths(self) -> tuple[str, ...]:
        """Return the shared and per-root path triggers, deduplicated.

        Returns
        -------
        tuple[str, ...]
            Shared trigger paths followed by per-root trigger paths.
        """
        paths = list(self.shared_trigger_paths)
        for root in self.roots:
            paths.extend(root.trigger_paths())
        return tuple(dict.fromkeys(paths))


def registry_proof_roots(roots: tuple[ProofRoot, ...]) -> tuple[str, ...]:
    """Return the proof root paths of *roots* in order.

    Parameters
    ----------
    roots : tuple[ProofRoot, ...]
        Validated proof roots in registry order.

    Returns
    -------
    tuple[str, ...]
        Repository-relative proof root paths in the same order.
    """
    return tuple(root.proof_root for root in roots)
