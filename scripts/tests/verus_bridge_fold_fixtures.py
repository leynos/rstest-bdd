"""Fixture trees and contract text for the Verus kernel bridge tests.

The bridge checker inspects a repository tree laid out like the real one: a
proof root that imports a kernel by `#[path]`, the kernel's two configuration
branches, and the scenario-fold kernel with its four verified contracts. Both
test modules need to write that tree, and the accepting and refusing cases need
the same contract text, so those builders live here rather than in either test
module.

The two modules are split by concern: the bridge's import and declaration
checks in ``test_check_verus_kernel_bridge``, and the scenario-fold contract
checks in ``test_check_verus_kernel_bridge_fold``. Each stays under the
400-line module budget because the shared writers live in this support module.
"""

import dataclasses as dc
from pathlib import Path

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

#: The kind that matches the verified contract shape.
VERIFIED = "verified"
#: The kind that adds a `true ||` tautology before the contract call.
TAUTOLOGY = "tautology"
#: The kind that replaces the postcondition with a literal `true`.
CONSTANT = "constant"


@dc.dataclass(frozen=True, slots=True)
class FoldCall:
    """One fold kernel function and how its contract attribute is written.

    Attributes
    ----------
    role : str
        The function's own role: ``terminal_of``, ``first_terminal_index``,
        ``resolve_skip_policy`` or ``fold_harness_result``.
    contract : str
        The spec contract the attribute names.
    args : str
        The contract's argument text.
    kind : str
        One of ``VERIFIED``, ``TAUTOLOGY`` or ``CONSTANT``.
    """

    role: str
    contract: str
    args: str
    kind: str = VERIFIED


#: The four verified fold kernel functions and their contract calls.
VERIFIED_CALLS: tuple[FoldCall, ...] = (
    FoldCall("terminal_of", "terminal_contract", "status, result"),
    FoldCall("first_terminal_index", "first_terminal_contract", "statuses@, result"),
    FoldCall(
        "resolve_skip_policy",
        "policy_contract",
        "plan_allows_skipping, fail_on_skipped, result",
    ),
    FoldCall(
        "fold_harness_result",
        "fold_contract",
        "explicit_failure, step_count, forced, result",
    ),
)

_CALL_BODIES: dict[str, str] = {
    "terminal_of": (
        "pub(crate) const fn terminal_of(status: StepStatus) "
        "-> Option<TerminalKind> {\n"
        "    None\n"
        "}\n"
    ),
    "first_terminal_index": (
        "pub(crate) fn first_terminal_index(statuses: &[StepStatus]) "
        "-> Option<usize> {\n"
        "    let _ = statuses;\n"
        "    None\n"
        "}\n"
    ),
    "resolve_skip_policy": (
        "pub(crate) const fn resolve_skip_policy(\n"
        "    plan_allows_skipping: bool,\n"
        "    fail_on_skipped: bool,\n"
        ") -> (bool, bool) {\n"
        "    (plan_allows_skipping, fail_on_skipped)\n"
        "}\n"
    ),
    "fold_harness_result": (
        "pub(crate) fn fold_harness_result(\n"
        "    explicit_failure: bool,\n"
        "    step_count: usize,\n"
        "    forced: bool,\n"
        ") -> FoldVerdict {\n"
        "    let _ = (explicit_failure, step_count, forced);\n"
        "    FoldVerdict::Pass\n"
        "}\n"
    ),
}


_BASE_POSTCONDITIONS: dict[str, str] = {
    "terminal_of": "crate::spec::terminal_contract(status, result)",
    "first_terminal_index": (
        "crate::spec::first_terminal_contract(\n"
        "            statuses@,\n"
        "            match result {\n"
        "                Some(k) => Some(k as int),\n"
        "                None => None,\n"
        "            },\n"
        "        )"
    ),
    "resolve_skip_policy": (
        "crate::spec::policy_contract(plan_allows_skipping, fail_on_skipped, result)"
    ),
    "fold_harness_result": (
        "crate::spec::fold_contract(explicit_failure, step_count, forced, result)"
    ),
}


def contract_postcondition(call: FoldCall) -> str:
    """Return the ``ensures`` clause text for one fold call.

    Parameters
    ----------
    call : FoldCall
        The function and the kind of postcondition to write.

    Returns
    -------
    str
        The text the ``verus_spec`` attribute carries after ``result =>``.
    """
    if call.kind == CONSTANT:
        return "true"
    contract = _BASE_POSTCONDITIONS[call.role]
    if call.kind == TAUTOLOGY:
        return f"true || {contract}"
    return contract


def contract_attribute(call: FoldCall) -> str:
    """Return the full attribute block for one fold call."""
    postcondition = contract_postcondition(call)
    return (
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        f"    result => ensures {postcondition},\n"
        "))]\n"
    )


def fold_contracts_source(calls: tuple[FoldCall, ...] = VERIFIED_CALLS) -> str:
    """Render the four fold kernel functions with their contract attributes.

    Parameters
    ----------
    calls : tuple[FoldCall, ...]
        The four calls to render, in kernel order.

    Returns
    -------
    str
        Rust source text defining the four functions.
    """
    return "\n\n".join(
        contract_attribute(call) + _CALL_BODIES[call.role] for call in calls
    )


def fold_contracts_with(call: FoldCall) -> str:
    """Render the verified fold kernel with one call written differently.

    Parameters
    ----------
    call : FoldCall
        The replacement for the call with the same ``role``.

    Returns
    -------
    str
        Rust source text where only ``call.role`` differs from the verified
        shape.
    """
    calls = tuple(call if item.role == call.role else item for item in VERIFIED_CALLS)
    return fold_contracts_source(calls)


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
        fold_contracts_source() if kernel is None else kernel, encoding="utf-8"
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


def write_proof_import(tmp_path: Path, template: str) -> None:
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


def write_fold_proof_root(tmp_path: Path, kernel: str | None = None) -> Path:
    """Write the harness tree and the fold root; return the fold kernel path."""
    write_tree(tmp_path)
    kernel_path = tmp_path / FOLD_KERNEL
    kernel_path.parent.mkdir(parents=True, exist_ok=True)
    kernel_path.write_text(
        fold_contracts_source() if kernel is None else kernel, encoding="utf-8"
    )
    return kernel_path
