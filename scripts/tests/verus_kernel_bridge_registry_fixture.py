"""Scratch-tree fixtures for the multi-root bridge checker tests."""

from pathlib import Path

import verus_kernel_bridges as registry


def write_harness_root(tmp_path: Path) -> None:
    """Copy the real harness-borrow kernel and proof root into the scratch tree.

    Parameters
    ----------
    tmp_path : Path
        Scratch repository root that receives the copied kernel and the
        generated proof root.

    Notes
    -----
    Writes the harness-borrow kernel path and ``bridge.proof_root`` from the
    registry entry with a relative ``#[path]`` import.
    """
    bridge = registry.BRIDGES[0]
    repo_root = Path(__file__).resolve().parents[2]
    kernel_path = tmp_path / bridge.kernel_path
    kernel_path.parent.mkdir(parents=True, exist_ok=True)
    kernel_path.write_text(
        (repo_root / bridge.kernel_path).read_text(encoding="utf-8"),
        encoding="utf-8",
    )
    proof_root = tmp_path / bridge.proof_root
    proof_root.parent.mkdir(parents=True, exist_ok=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )


def write_second_root(
    tmp_path: Path,
    *,
    contract_body: str,
    shipped_used: str = "Vec<String>",
    gated_used: str = "Vec<String>",
) -> None:
    """Write the name-allocation root with both branches and a contract.

    Parameters
    ----------
    tmp_path : Path
        Scratch repository root that receives the generated kernel and proof
        root.
    contract_body : str
        Postcondition body placed in the kernel's ``verus_spec`` attribute.
    shipped_used : str
        Type of the shipped ``NameAllocator.used`` field.
    gated_used : str
        Type of the Verus-gated ``NameAllocator.used`` field.

    Notes
    -----
    Writes the name-allocation kernel and ``verus/name_allocation/main.rs``
    with a relative ``#[path]`` import.
    """
    contract = (
        "#[cfg_attr(verus_keep_ghost, verus_spec("
        f"{contract_body}))]\n"
        "pub(crate) fn allocate() {}\n"
    )
    kernel_path = (
        tmp_path / "crates/rstest-bdd-macros/src/utils/name_allocation/kernel.rs"
    )
    kernel_path.parent.mkdir(parents=True)
    kernel_path.write_text(
        "#[cfg(not(verus_keep_ghost))]\n"
        "pub enum NameAllocationError {\n"
        "    Exhausted { stem: String, last_suffix: usize },\n"
        "}\n"
        "#[cfg(not(verus_keep_ghost))]\n"
        f"pub struct NameAllocator {{ pub used: {shipped_used} }}\n"
        "#[cfg(verus_keep_ghost)]\n"
        "verus! {\n"
        "pub enum NameAllocationError {\n"
        "    Exhausted { stem: String, last_suffix: usize },\n"
        "}\n"
        f"pub struct NameAllocator {{ pub used: {gated_used} }}\n"
        "}\n" + contract,
        encoding="utf-8",
    )
    proof_root = tmp_path / "verus/name_allocation/main.rs"
    proof_root.parent.mkdir(parents=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
