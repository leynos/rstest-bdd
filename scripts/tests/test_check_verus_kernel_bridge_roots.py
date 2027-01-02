"""Failure-driven coverage for the multi-root Verus bridge registry."""

from pathlib import Path

import pytest
from check_verus_kernel_bridge import BridgeError, check_all_bridges
from verus_kernel_bridge_registry_fixture import write_harness_root, write_second_root
from verus_kernel_bridges import NAME_ALLOCATION_CONTRACT


def test_repository_runs_every_registered_bridge() -> None:
    """The real repository satisfies every registered root's checks."""
    check_all_bridges(Path(__file__).resolve().parents[2])


def test_second_root_contract_drift_is_refused(tmp_path: Path) -> None:
    """A contract that is not the registered one is refused."""
    write_harness_root(tmp_path)
    write_second_root(
        tmp_path,
        contract_body="result => ensures crate::spec::something_else()",
    )

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_all_bridges(tmp_path)


def test_second_root_declaration_drift_is_refused(tmp_path: Path) -> None:
    """A declaration mismatch in the second kernel is reported for its name."""
    write_harness_root(tmp_path)
    write_second_root(
        tmp_path,
        contract_body=NAME_ALLOCATION_CONTRACT,
        shipped_used="Vec<String>",
        gated_used="Vec<char>",
    )

    with pytest.raises(BridgeError, match="NameAllocator declarations disagree"):
        check_all_bridges(tmp_path)
