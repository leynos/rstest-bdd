"""Linkage coverage for proof roots, proof inputs, witnesses, and controls."""

import json
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from verus_proof_registry import ProofRoot

import pytest
from verus_kernel_bridge_declarations import BridgeError
from verus_proof_fixtures import (
    first_root,
    minimal_registry,
    write_file,
    write_registry,
)
from verus_proof_linkage import check_root_linkage
from verus_proof_registry import load_registry

REPO_ROOT = Path(__file__).resolve().parents[2]


def _linked(
    tmp_path: Path,
    mutate: cabc.Callable[[Path, dict[str, object]], None] | None = None,
) -> ProofRoot:
    """Build, optionally mutate, validate, and run linkage for one root."""
    document = minimal_registry(tmp_path)
    if callable(mutate):
        mutate(tmp_path, document)
    write_registry(tmp_path, document)
    registry = load_registry(tmp_path)
    return registry.roots[0]


def test_real_repository_linkage_passes() -> None:
    """The checked-in proof trees are linked to their production sources."""
    registry = load_registry(REPO_ROOT)
    for entry in registry.roots:
        check_root_linkage(REPO_ROOT, entry)


def test_minimal_linkage_passes(tmp_path: Path) -> None:
    """The minimal proof tree satisfies every generic linkage check."""
    entry = _linked(tmp_path)
    check_root_linkage(tmp_path, entry)


def test_copied_production_implementation_is_refused(tmp_path: Path) -> None:
    """A proof input redefining a production item is refused."""
    entry = _linked(tmp_path)
    spec = tmp_path / "verus/demo/spec.rs"
    spec.write_text(
        spec.read_text(encoding="utf-8")
        + "\npub fn first_harness_conflict(_requests: &[u8]) -> bool { false }\n",
        encoding="utf-8",
    )
    with pytest.raises(
        BridgeError, match="redefines production item first_harness_conflict"
    ):
        check_root_linkage(tmp_path, entry)


def test_copied_production_implementation_in_proof_root_is_refused(
    tmp_path: Path,
) -> None:
    """A copied production item in the proof root itself is refused."""
    entry = _linked(tmp_path)
    main = tmp_path / "verus/demo/main.rs"
    main.write_text(
        main.read_text(encoding="utf-8")
        + "\npub fn first_harness_conflict(_requests: &[u8]) -> bool { false }\n",
        encoding="utf-8",
    )
    with pytest.raises(
        BridgeError, match="redefines production item first_harness_conflict"
    ):
        check_root_linkage(tmp_path, entry)


def test_renamed_production_import_is_refused(tmp_path: Path) -> None:
    """A proof root importing a copied production file is refused."""

    def mutate(root: Path, _document: dict[str, object]) -> None:
        """Add a copied kernel module and import it from the root."""
        write_file(
            root,
            "crates/demo/src/copy.rs",
            "pub fn first_harness_conflict(_requests: &[u8]) -> bool { false }\n",
        )
        write_file(
            root,
            "verus/demo/main.rs",
            '#[path = "../../crates/demo/src/copy.rs"]\nmod kernel;\n'
            "mod spec;\nmod witnesses;\n",
        )

    entry = _linked(tmp_path, mutate)
    with pytest.raises(BridgeError, match="expected"):
        check_root_linkage(tmp_path, entry)


def test_disconnected_proof_input_is_refused(tmp_path: Path) -> None:
    """A registered proof file omitted from the root is refused as disconnected."""
    entry = _linked(tmp_path)
    main = tmp_path / "verus/demo/main.rs"
    main.write_text(
        main.read_text(encoding="utf-8").replace("mod witnesses;\n", ""),
        encoding="utf-8",
    )
    with pytest.raises(BridgeError, match="disconnected proof file"):
        check_root_linkage(tmp_path, entry)


def test_unregistered_root_module_is_refused(tmp_path: Path) -> None:
    """An extra module resolving to an unregistered file is refused."""
    entry = _linked(tmp_path)
    write_file(tmp_path, "crates/demo/src/extra.rs", "pub fn extra() {}\n")
    main = tmp_path / "verus/demo/main.rs"
    main.write_text(
        main.read_text(encoding="utf-8")
        + '#[path = "../../crates/demo/src/extra.rs"]\nmod extra;\n',
        encoding="utf-8",
    )
    with pytest.raises(BridgeError, match="unregistered file"):
        check_root_linkage(tmp_path, entry)


def test_conditional_proof_input_module_is_refused(tmp_path: Path) -> None:
    """A conditional proof-input module declaration is refused."""
    entry = _linked(tmp_path)
    main = tmp_path / "verus/demo/main.rs"
    main.write_text(
        main.read_text(encoding="utf-8").replace(
            "mod spec;", "#[cfg(any())]\nmod spec;"
        ),
        encoding="utf-8",
    )
    with pytest.raises(BridgeError, match="conditionally"):
        check_root_linkage(tmp_path, entry)


@pytest.mark.parametrize("visibility", ["pub ", "pub(crate) "])
def test_conditional_public_proof_input_module_is_refused(
    tmp_path: Path, visibility: str
) -> None:
    """Visibility before a conditional module does not hide its cfg attribute."""
    entry = _linked(tmp_path)
    main = tmp_path / "verus/demo/main.rs"
    main.write_text(
        main.read_text(encoding="utf-8").replace(
            "mod witnesses;",
            f"#[cfg(any())]\n{visibility}mod witnesses;",
        ),
        encoding="utf-8",
    )
    with pytest.raises(BridgeError, match="conditionally"):
        check_root_linkage(tmp_path, entry)


def test_missing_module_entry_declaration_is_refused(tmp_path: Path) -> None:
    """The production module entry must declare each registered source."""
    entry = _linked(tmp_path)
    write_file(tmp_path, "crates/demo/src/lib.rs", "pub fn unrelated() {}\n")
    with pytest.raises(BridgeError, match="does not declare a module named kernel"):
        check_root_linkage(tmp_path, entry)


@pytest.mark.parametrize("visibility", ["pub ", "pub(crate) "])
def test_conditional_public_module_entry_declaration_is_refused(
    tmp_path: Path, visibility: str
) -> None:
    """A visible conditional module declaration in the entry is refused."""
    entry = _linked(tmp_path)
    write_file(
        tmp_path,
        "crates/demo/src/lib.rs",
        f"#[cfg(any())]\n{visibility}mod kernel;\n",
    )
    with pytest.raises(BridgeError, match="conditionally"):
        check_root_linkage(tmp_path, entry)


def test_module_entry_explicit_path_to_another_file_is_refused(
    tmp_path: Path,
) -> None:
    """An explicit #[path] in the module entry resolves before comparison."""
    entry = _linked(tmp_path)
    write_file(tmp_path, "crates/demo/src/other.rs", "pub fn other() {}\n")
    write_file(
        tmp_path,
        "crates/demo/src/lib.rs",
        '#[path = "other.rs"]\npub mod kernel;\n',
    )
    with pytest.raises(BridgeError, match="resolves to"):
        check_root_linkage(tmp_path, entry)


def test_module_entry_explicit_path_to_expected_file_passes(tmp_path: Path) -> None:
    """An explicit #[path] that resolves to the registered file is accepted."""
    entry = _linked(tmp_path)
    write_file(
        tmp_path,
        "crates/demo/src/lib.rs",
        '#[path = "kernel.rs"]\npub mod kernel;\n',
    )
    check_root_linkage(tmp_path, entry)


def test_module_entry_resolving_to_another_file_is_refused(tmp_path: Path) -> None:
    """A Cargo module resolving to a different source is refused."""
    _linked(tmp_path)
    write_file(tmp_path, "crates/other/src/lib.rs", "mod kernel;\n")
    write_file(tmp_path, "crates/other/src/kernel.rs", "pub fn other() {}\n")
    document = json.loads(
        (tmp_path / "tools/verus/roots.json").read_text(encoding="utf-8")
    )
    first_root(document)["module_entry"] = "crates/other/src/lib.rs"
    write_registry(tmp_path, document)
    registry = load_registry(tmp_path)
    with pytest.raises(BridgeError, match="resolves to"):
        check_root_linkage(tmp_path, registry.roots[0])


def test_witness_without_contract_assertion_is_refused(tmp_path: Path) -> None:
    """A witness module that never calls its contract symbol is refused."""
    entry = _linked(tmp_path)
    write_file(
        tmp_path,
        "verus/demo/witnesses.rs",
        "use crate::spec::kernel_contract;\n\n"
        "proof fn witness() {\n    assert(true);\n}\n",
    )
    with pytest.raises(BridgeError, match="does not assert witness symbol"):
        check_root_linkage(tmp_path, entry)


def test_witness_symbol_absent_from_production_contract_is_refused(
    tmp_path: Path,
) -> None:
    """A registered witness symbol must be named by a production contract."""

    def mutate(root: Path, document: dict[str, object]) -> None:
        """Retarget the witness module at an unregistered symbol."""
        first_root(document)["witness_symbols"] = ["is_resolution_of"]
        write_file(
            root,
            "verus/demo/witnesses.rs",
            "use crate::spec::{is_resolution_of};\n\nproof fn witness() {\n"
            "    assert(is_resolution_of(1));\n}\n",
        )

    entry = _linked(tmp_path, mutate)
    with pytest.raises(
        BridgeError, match="not named by a registered production contract"
    ):
        check_root_linkage(tmp_path, entry)


def test_misrouted_control_region_is_refused(tmp_path: Path) -> None:
    """A control must import the file its diagnostic region names."""
    entry = _linked(tmp_path)
    write_file(
        tmp_path,
        "verus/demo/negative/main_n0.rs",
        '#[path = "n0_other.rs"]\nmod n0_other;\n\nfn main() {}\n',
    )
    write_file(tmp_path, "verus/demo/negative/n0_other.rs", "proof fn probe() {}\n")
    with pytest.raises(BridgeError, match="imports no file at its diagnostic region"):
        check_root_linkage(tmp_path, entry)
