"""Registry of production kernels verified by the Verus proof lane.

Each entry names one proof root, the production kernel file it imports with
``#[path]`` (relative to the repository root), the exact contract attribute
body the kernel must attach to its verified entry points, and the type
declarations that must agree between the Verus-native twin and the shipped
definition.

Keeping the registry in one data module lets ``check_verus_kernel_bridge.py``
cover more than one root without hard-coding a single kernel path; the order
is the order checks run and diagnostics are reported.
"""

import dataclasses


@dataclasses.dataclass(frozen=True, slots=True)
class KernelBridge:
    """One proof root and the production kernel it must verify.

    Attributes
    ----------
    proof_root : str
        Repository-relative path of the proof root.
    kernel_path : str
        Repository-relative path of the production kernel the root imports.
    contracted_functions : tuple[str, ...]
        Function names whose definitions must carry the verified contract.
    contract_body : str
        Exact ``verus_spec`` postcondition body required on each function.
    """

    #: Repository-relative path of the proof root.
    proof_root: str
    #: Repository-relative path of the production kernel the root imports.
    kernel_path: str
    #: Function names whose definitions must carry the verified contract.
    contracted_functions: tuple[str, ...]
    #: Exact ``verus_spec`` postcondition body required on each function.
    contract_body: str
    #: Type declarations compared between the two cfg branches.
    declaration_names: tuple[str, ...]


HARNESS_BORROW_CONTRACT = (
    "result => ensures crate::spec::kernel_contract(requests@, result)"
)

NAME_ALLOCATION_CONTRACT = (
    "result => requires crate::spec::allocator_invariant("
    "old(self).initial_suffix, old(self).max_suffix, "
    "old(self).used@, old(self).cursors@), "
    "ensures final(self).initial_suffix == old(self).initial_suffix, "
    "final(self).max_suffix == old(self).max_suffix, "
    "crate::spec::allocator_invariant("
    "old(self).initial_suffix, old(self).max_suffix, "
    "final(self).used@, final(self).cursors@), "
    "crate::spec::allocate_contract("
    "old(self).initial_suffix, old(self).max_suffix, "
    "old(self).used@, old(self).cursors@, base@, stem@, "
    "match result { Ok(name) => Ok(name@), "
    "Err(NameAllocationError::Exhausted { stem, last_suffix }) => "
    "{ Err((stem@, last_suffix)) } }, "
    "final(self).used@, final(self).cursors@)"
)

BRIDGES: tuple[KernelBridge, ...] = (
    KernelBridge(
        proof_root="verus/harness_borrow/main.rs",
        kernel_path=(
            "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
        ),
        contracted_functions=("first_harness_conflict",),
        contract_body=HARNESS_BORROW_CONTRACT,
        declaration_names=("HarnessAccess", "BorrowConflict"),
    ),
    KernelBridge(
        proof_root="verus/name_allocation/main.rs",
        kernel_path=("crates/rstest-bdd-macros/src/utils/name_allocation/kernel.rs"),
        contracted_functions=("allocate",),
        contract_body=NAME_ALLOCATION_CONTRACT,
        declaration_names=(
            "NameAllocationError",
            "NameAllocator",
        ),
    ),
)


__all__ = ("BRIDGES", "KernelBridge")
