"""Failure-driven coverage for the Verus bridge's scenario-fold checks.

The bridge checker requires every fold kernel function named in its contract
map to be defined once and to carry the exact verified ``verus_spec``
attribute. These tests write a minimal proof tree around the shared fixture
builders and confirm that a copied kernel, a renamed function and a weakened
or missing postcondition are each refused.
"""

import typing as typ

import pytest
from check_verus_kernel_bridge import BridgeError, check_bridge
from verus_bridge_fold_fixtures import (
    CONSTANT,
    TAUTOLOGY,
    VERIFIED_CALLS,
    FoldCall,
    contract_attribute,
    fold_contracts_source,
    fold_contracts_with,
    write_fold_proof_root,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_fold_matching_tree_passes(tmp_path: Path) -> None:
    """A fold proof root importing the production kernel is accepted."""
    write_fold_proof_root(tmp_path)

    check_bridge(tmp_path)


def test_fold_renamed_path_is_refused(tmp_path: Path) -> None:
    """A fold proof root importing a copy is refused."""
    kernel_path = write_fold_proof_root(tmp_path)
    copy = tmp_path / "elsewhere/fold_kernel.rs"
    copy.parent.mkdir()
    copy.write_text(kernel_path.read_text(encoding="utf-8"), encoding="utf-8")
    proof_root = tmp_path / "verus/scenario_fold/main.rs"
    copied = copy.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{copied}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)


@pytest.mark.parametrize("call", VERIFIED_CALLS, ids=lambda call: call.role)
def test_fold_constant_postcondition_is_refused(tmp_path: Path, call: FoldCall) -> None:
    """A postcondition of literal `true` does not name the contract."""
    weakened = FoldCall(call.role, call.contract, call.args, CONSTANT)
    write_fold_proof_root(tmp_path, kernel=fold_contracts_with(weakened))

    with pytest.raises(
        BridgeError,
        match=f"does not attach the verified {call.contract}",
    ):
        check_bridge(tmp_path)


@pytest.mark.parametrize("call", VERIFIED_CALLS, ids=lambda call: call.role)
def test_fold_tautology_with_the_contract_is_currently_accepted(
    tmp_path: Path, call: FoldCall
) -> None:
    """A tautology that still names the contract is accepted by the current check.

    The fold checker matches that an attribute contains the contract call; it
    does not reject a disjunction that weakens the postcondition. This test
    pins the current behaviour so tightening it is a deliberate change rather
    than an accident, and so the gap stays visible in the suite.
    """
    weakened = FoldCall(call.role, call.contract, call.args, TAUTOLOGY)
    write_fold_proof_root(tmp_path, kernel=fold_contracts_with(weakened))

    check_bridge(tmp_path)


def test_fold_missing_contract_is_refused(tmp_path: Path) -> None:
    """A fold kernel with its attribute stripped off is refused."""
    call = VERIFIED_CALLS[3]
    body = fold_contracts_source().replace(contract_attribute(call), "")
    write_fold_proof_root(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="does not attach the verified fold_contract"):
        check_bridge(tmp_path)


def test_fold_missing_function_is_refused(tmp_path: Path) -> None:
    """A fold kernel missing one verified function is refused."""
    body = fold_contracts_source().replace("terminal_of", "terminal_renamed")
    write_fold_proof_root(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="must define terminal_of exactly once"):
        check_bridge(tmp_path)
