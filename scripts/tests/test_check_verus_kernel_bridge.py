"""Failure-driven coverage for the Verus kernel bridge check."""

import typing as typ

import pytest
from check_verus_kernel_bridge import BridgeError, check_bridge
from verus_bridge_fold_fixtures import (
    GATED_TYPES,
    KERNEL_BODY,
    SHIPPED_TYPES,
    write_proof_import,
    write_tree,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_matching_tree_passes(tmp_path: Path) -> None:
    """The fixture that mirrors the real declarations is accepted."""
    write_tree(tmp_path)

    check_bridge(tmp_path)


def test_missing_path_attribute_is_refused(tmp_path: Path) -> None:
    """A proof root that imports the kernel without `#[path]` is refused."""
    write_tree(tmp_path)
    proof_root = tmp_path / "verus/harness_borrow/main.rs"
    proof_root.write_text("mod kernel;\n\nfn main() {}\n", encoding="utf-8")

    with pytest.raises(BridgeError, match="does not import a module named kernel"):
        check_bridge(tmp_path)


def test_renamed_path_is_refused(tmp_path: Path) -> None:
    """A `#[path]` naming a copy outside the production location is refused."""
    write_proof_import(
        tmp_path,
        '#[path = "@COPIED@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)


def test_missing_symbol_is_refused(tmp_path: Path) -> None:
    """A kernel without the decided function is refused."""
    write_tree(tmp_path, kernel="/// Nothing to see here.\npub fn other() {}\n")

    with pytest.raises(BridgeError, match="does not declare first_harness_conflict"):
        check_bridge(tmp_path)


def test_one_token_divergence_is_refused(tmp_path: Path) -> None:
    """A one-variant divergence between the branches is refused."""
    diverged = GATED_TYPES.replace("Shared,", "SharedBorrow,")
    write_tree(tmp_path, preamble=diverged + "\n" + SHIPPED_TYPES)

    with pytest.raises(BridgeError, match="HarnessAccess declarations disagree"):
        check_bridge(tmp_path)


def test_missing_contract_attribute_is_refused(tmp_path: Path) -> None:
    """A kernel without the verified contract attribute is refused."""
    body = KERNEL_BODY.replace("kernel_contract", "unverified_contract")
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_commented_import_does_not_shadow_the_active_copy(tmp_path: Path) -> None:
    """A commented production import cannot hide an active import of a copy."""
    write_proof_import(
        tmp_path,
        '/* #[path = "@PRODUCTION@"]\nmod kernel; */\n'
        '#[path = "@COPIED@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)


def test_commented_contract_is_refused(tmp_path: Path) -> None:
    """A `kernel_contract` mention in a comment is not the attached attribute."""
    function = (
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures crate::spec::kernel_contract(requests@, result),\n"
        "))]\n"
    )
    body = KERNEL_BODY.replace(function, "// kernel_contract\n")
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_tautological_postcondition_is_refused(tmp_path: Path) -> None:
    """A postcondition weakened by a tautology is not the kernel contract."""
    body = KERNEL_BODY.replace(
        "result => ensures crate::spec::kernel_contract(requests@, result),",
        "result => ensures true || crate::spec::kernel_contract(requests@, result),",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_conditional_kernel_import_is_refused(tmp_path: Path) -> None:
    """A disabled production import cannot hide an active copied kernel."""
    write_proof_import(
        tmp_path,
        '#[cfg(any())]\n#[path = "@PRODUCTION@"]\nmod kernel;\n'
        '#[path = "@COPIED@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="conditionally"):
        check_bridge(tmp_path)


def test_multiple_kernel_imports_are_refused(tmp_path: Path) -> None:
    """Two unconditional kernel imports leave the proof target ambiguous."""
    write_proof_import(
        tmp_path,
        '#[path = "@PRODUCTION@"]\nmod kernel;\n'
        '#[path = "@PRODUCTION@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="multiple kernel module declarations"):
        check_bridge(tmp_path)


def test_nested_kernel_import_is_refused(tmp_path: Path) -> None:
    """A kernel import inside a nested scope is not the proof root import."""
    write_proof_import(
        tmp_path,
        'mod wrapper {\n    #[path = "@PRODUCTION@"]\n    mod kernel;\n}\n'
        "fn main() {}\n",
    )

    with pytest.raises(BridgeError, match="nested scope"):
        check_bridge(tmp_path)


def test_unrelated_gated_declaration_does_not_join_the_pair(tmp_path: Path) -> None:
    """A top-level declaration of another type is not compared with these two."""
    gated = GATED_TYPES.replace(
        "verus! {\n\n", "verus! {\n\npub enum Unrelated {\n    Value,\n}\n\n"
    )
    write_tree(tmp_path, preamble=gated + "\n" + SHIPPED_TYPES)

    check_bridge(tmp_path)


def test_nested_namesake_does_not_shadow_the_top_level_declaration(
    tmp_path: Path,
) -> None:
    """A nested declaration of the same name is a different item."""
    gated = GATED_TYPES.replace(
        "verus! {\n\n",
        "verus! {\n\nmod nested {\n"
        "    pub enum HarnessAccess {\n"
        "        Wrong,\n"
        "    }\n"
        "}\n\n",
    )
    write_tree(tmp_path, preamble=gated + "\n" + SHIPPED_TYPES)

    check_bridge(tmp_path)


def test_shipped_drift_is_detected_beside_an_unrelated_gated_declaration(
    tmp_path: Path,
) -> None:
    """Separate branches still compare the shipped type against the gated twin."""
    gated = GATED_TYPES.replace(
        "verus! {\n\n", "verus! {\n\npub enum Unrelated {\n    Value,\n}\n\n"
    )
    shipped = SHIPPED_TYPES.replace("Shared,", "SharedBorrow,")
    write_tree(tmp_path, preamble=gated + "\n" + shipped)

    with pytest.raises(BridgeError, match="HarnessAccess declarations disagree"):
        check_bridge(tmp_path)


def test_shipped_drift_is_detected_beside_a_nested_namesake(
    tmp_path: Path,
) -> None:
    """A nested namesake does not hide drift in the shipped top-level type."""
    nested = (
        "mod nested {\n"
        "    #[derive(Clone, Copy)]\n"
        "    pub struct BorrowConflict {\n"
        "        pub request: usize,\n"
        "        pub earlier: usize,\n"
        "    }\n"
        "}\n\n"
    )
    gated = GATED_TYPES.replace("verus! {\n\n", "verus! {\n\n" + nested)
    shipped = SHIPPED_TYPES.replace("pub earlier: usize,", "pub earliest: usize,")
    write_tree(tmp_path, preamble=gated + "\n" + shipped)

    with pytest.raises(BridgeError, match="BorrowConflict declarations disagree"):
        check_bridge(tmp_path)


def test_disabled_contract_predicate_is_refused(tmp_path: Path) -> None:
    """A contract behind a predicate that never enables it is not verified."""
    body = KERNEL_BODY.replace(
        "cfg_attr(verus_keep_ghost, verus_spec(",
        "cfg_attr(any(), verus_spec(",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_contract_on_an_intervening_function_is_refused(tmp_path: Path) -> None:
    """An attribute attached to another function does not cover this one."""
    attribute = (
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures crate::spec::kernel_contract(requests@, result),\n"
        "))]\n"
    )
    kernel = (
        attribute
        + "pub fn other() {}\n\n"
        + "pub fn first_harness_conflict(\n"
        + "    requests: &[Option<HarnessAccess>],\n"
        + ") -> Option<BorrowConflict> {\n"
        + "    let _ = requests;\n"
        + "    None\n"
        + "}\n"
    )
    write_tree(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_disabled_contracted_definition_is_refused(tmp_path: Path) -> None:
    """A contracted definition disabled by cfg cannot stand in for the active one."""
    disabled = (
        "#[cfg(any())]\n"
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures crate::spec::kernel_contract(requests@, result),\n"
        "))]\n"
        "pub fn first_harness_conflict(\n"
        "    requests: &[Option<HarnessAccess>],\n"
        ") -> Option<BorrowConflict> {\n"
        "    let _ = requests;\n"
        "    None\n"
        "}\n\n"
        "pub fn first_harness_conflict(\n"
        "    requests: &[Option<HarnessAccess>],\n"
        ") -> Option<BorrowConflict> {\n"
        "    let _ = requests;\n"
        "    None\n"
        "}\n"
    )
    write_tree(tmp_path, kernel=disabled)

    with pytest.raises(BridgeError, match=r"more than once"):
        check_bridge(tmp_path)


def test_single_conditionally_compiled_definition_is_refused(tmp_path: Path) -> None:
    """A single contracted definition behind a gating cfg is refused."""
    body = KERNEL_BODY.replace(
        "#[cfg_attr(verus_keep_ghost, verus_spec(",
        "#[cfg(any())]\n#[cfg_attr(verus_keep_ghost, verus_spec(",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="conditionally compiles"):
        check_bridge(tmp_path)


def test_record_variant_drift_after_nested_braces_is_refused(tmp_path: Path) -> None:
    """A differing variant after a record variant is compared past its braces."""
    gated = GATED_TYPES.replace(
        "pub enum HarnessAccess {\n    Shared,\n    Exclusive,\n}",
        "pub enum HarnessAccess {\n    Shared { tag: u8 },\n    Exclusive,\n}",
    )
    shipped = SHIPPED_TYPES.replace(
        "pub enum HarnessAccess {\n    Shared,\n    Exclusive,\n}",
        "pub enum HarnessAccess {\n    Shared { tag: u8 },\n    DifferentExclusive,\n}",
    )
    write_tree(tmp_path, preamble=gated + "\n" + shipped)

    with pytest.raises(BridgeError, match="HarnessAccess declarations disagree"):
        check_bridge(tmp_path)
