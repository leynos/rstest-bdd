"""Failure-driven coverage for the Verus kernel bridge check."""

from pathlib import Path

import pytest
from check_verus_kernel_bridge import BridgeError, check_bridge

KERNEL = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)
FOLD_KERNEL = Path("crates/rstest-bdd/src/runner/engine/fold_kernel.rs")

GATED_TYPES = """\
#[cfg(verus_keep_ghost)]
verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HarnessAccess {
    Shared,
    Exclusive,
}

#[derive(Clone, Copy)]
pub struct BorrowConflict {
    pub request: usize,
    pub earlier: usize,
}

}
"""

SHIPPED_TYPES = """\
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HarnessAccess {
    Shared,
    Exclusive,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy)]
pub struct BorrowConflict {
    pub request: usize,
    pub earlier: usize,
}
"""

KERNEL_BODY = """\
/// Decide the first harness-borrow conflict in a signature.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures crate::spec::kernel_contract(requests@, result),
))]
pub fn first_harness_conflict(
    requests: &[Option<HarnessAccess>],
) -> Option<BorrowConflict> {
    let _ = requests;
    None
}
"""


FOLD_CONTRACTS_BODY = """\
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::terminal_contract(status, result),
))]
pub(crate) const fn terminal_of(status: StepStatus) -> Option<TerminalKind> {
    None
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::first_terminal_contract(statuses@, result),
))]
pub(crate) fn first_terminal_index(statuses: &[StepStatus]) -> Option<usize> {
    let _ = statuses;
    None
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::policy_contract(plan_allows_skipping, fail_on_skipped, result),
))]
pub(crate) const fn resolve_skip_policy(
    plan_allows_skipping: bool,
    fail_on_skipped: bool,
) -> (bool, bool) {
    (plan_allows_skipping, fail_on_skipped)
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::fold_contract(explicit_failure, step_count, forced, result),
))]
pub(crate) fn fold_harness_result(
    explicit_failure: bool,
    step_count: usize,
    forced: bool,
) -> FoldVerdict {
    let _ = (explicit_failure, step_count, forced);
    FoldVerdict::Pass
}
"""


def write_fold_tree(tmp_path: Path, kernel: str | None = None) -> Path:
    """Write the scenario-fold proof root and a minimal kernel fixture.

    Parameters
    ----------
    tmp_path : Path
        Scratch repository root.
    kernel : str | None
        Kernel body to write instead of the default fixture.

    Returns
    -------
    Path
        The fold kernel path.
    """
    kernel_path = tmp_path / FOLD_KERNEL
    kernel_path.parent.mkdir(parents=True)
    kernel_path.write_text(
        FOLD_CONTRACTS_BODY if kernel is None else kernel, encoding="utf-8"
    )
    proof_root = tmp_path / "verus/scenario_fold/main.rs"
    proof_root.parent.mkdir(parents=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
    return kernel_path


def write_tree(
    root: Path, *, preamble: str | None = None, kernel: str | None = None
) -> Path:
    """Write a minimal proof tree and return the kernel path."""
    kernel_path = root / KERNEL
    kernel_path.parent.mkdir(parents=True)
    types = GATED_TYPES + "\n" + SHIPPED_TYPES if preamble is None else preamble
    content = KERNEL_BODY if kernel is None else kernel
    kernel_path.write_text(types + "\n" + content)
    proof_root = root / "verus/harness_borrow/main.rs"
    proof_root.parent.mkdir(parents=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
    if not (root / "verus/scenario_fold/main.rs").exists():
        write_fold_tree(root)
    return kernel_path


def _write_proof_import(tmp_path: Path, template: str) -> None:
    """
    Write a copied kernel and proof root using a templated import.

    `@PRODUCTION@` and `@COPIED@` are replaced by the proof-relative paths of
    the production and copied kernels.

    Parameters
    ----------
    tmp_path : Path
        Scratch repository root.
    template : str
        Proof root source using the placeholders above.
    """
    kernel_path = write_tree(tmp_path)
    copy = tmp_path / "elsewhere/kernel.rs"
    copy.parent.mkdir()
    copy.write_text((tmp_path / KERNEL).read_text(encoding="utf-8"), encoding="utf-8")
    proof_root = tmp_path / "verus/harness_borrow/main.rs"
    production = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    copied = copy.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        template.replace("@PRODUCTION@", production).replace("@COPIED@", copied),
        encoding="utf-8",
    )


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
    _write_proof_import(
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
    _write_proof_import(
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
    _write_proof_import(
        tmp_path,
        '#[cfg(any())]\n#[path = "@PRODUCTION@"]\nmod kernel;\n'
        '#[path = "@COPIED@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="conditionally"):
        check_bridge(tmp_path)


def test_multiple_kernel_imports_are_refused(tmp_path: Path) -> None:
    """Two unconditional kernel imports leave the proof target ambiguous."""
    _write_proof_import(
        tmp_path,
        '#[path = "@PRODUCTION@"]\nmod kernel;\n'
        '#[path = "@PRODUCTION@"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="multiple kernel module declarations"):
        check_bridge(tmp_path)


def test_nested_kernel_import_is_refused(tmp_path: Path) -> None:
    """A kernel import inside a nested scope is not the proof root import."""
    _write_proof_import(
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


def _write_fold_proof_root(tmp_path: Path, kernel: str | None = None) -> Path:
    """Write the harness tree and the fold root; return the fold kernel path."""
    write_tree(tmp_path)
    kernel_path = tmp_path / FOLD_KERNEL
    kernel_path.parent.mkdir(parents=True, exist_ok=True)
    kernel_path.write_text(
        FOLD_CONTRACTS_BODY if kernel is None else kernel, encoding="utf-8"
    )
    return kernel_path


def test_fold_matching_tree_passes(tmp_path: Path) -> None:
    """A fold proof root importing the production kernel is accepted."""
    _write_fold_proof_root(tmp_path)
    check_bridge(tmp_path)


def test_fold_renamed_path_is_refused(tmp_path: Path) -> None:
    """A fold proof root importing a copy is refused."""
    kernel_path = _write_fold_proof_root(tmp_path)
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


def test_fold_missing_contract_is_refused(tmp_path: Path) -> None:
    """A fold kernel function without its contract attribute is refused."""
    body = FOLD_CONTRACTS_BODY.replace(
        "crate::spec::fold_contract(explicit_failure, step_count, forced, result),",
        "true,",
    )
    # Remove only this occurrence of the attribute line so the pattern fails.
    body = body.replace(
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures\n"
        "        true,\n"
        "))]\n"
        "pub(crate) fn fold_harness_result",
        "pub(crate) fn fold_harness_result",
    )
    _write_fold_proof_root(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified fold_contract"):
        check_bridge(tmp_path)


def test_fold_missing_function_is_refused(tmp_path: Path) -> None:
    """A fold kernel missing one verified function is refused."""
    body = FOLD_CONTRACTS_BODY.replace("terminal_of", "terminal_renamed")
    _write_fold_proof_root(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="must define terminal_of exactly once"):
        check_bridge(tmp_path)
