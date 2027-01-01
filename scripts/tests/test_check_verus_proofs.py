"""Coverage for the registry-driven proof bridge and linkage entry point."""

from pathlib import Path

import pytest
from check_verus_proofs import BRIDGE_CHECKS, check_proofs
from verus_kernel_bridge_declarations import BridgeError
from verus_proof_fixtures import first_root, minimal_registry, write_registry
from verus_proof_registry import KNOWN_BRIDGE_CHECKS, RegistryError

REPO_ROOT = Path(__file__).resolve().parents[2]


def test_repository_bridge_and_linkage_pass() -> None:
    """Both checked-in roots pass their handler and generic linkage checks."""
    registry = check_proofs(REPO_ROOT)
    assert len(registry.roots) == 2, f"expected two roots: {registry.roots}"
    assert set(BRIDGE_CHECKS) == set(KNOWN_BRIDGE_CHECKS), (
        "bridge dispatch table must match the registry's known checks"
    )


def test_copied_implementation_fails_before_verus(tmp_path: Path) -> None:
    """The checker refuses a copied implementation in a proof input."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    spec = tmp_path / "verus/demo/spec.rs"
    spec.write_text(
        spec.read_text(encoding="utf-8")
        + "\npub fn first_harness_conflict(_requests: &[u8]) -> bool { false }\n",
        encoding="utf-8",
    )
    with pytest.raises(
        BridgeError, match="redefines production item first_harness_conflict"
    ):
        check_proofs(tmp_path)


def test_missing_control_makes_checker_refuse_registry(tmp_path: Path) -> None:
    """A root without a registered negative control is refused."""
    document = minimal_registry(tmp_path)
    first_root(document)["controls"] = []
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="negative control"):
        check_proofs(tmp_path)
