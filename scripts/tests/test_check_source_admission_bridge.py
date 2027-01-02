"""Failure-driven coverage for the source-admission Verus bridge check."""

from pathlib import Path

import pytest
from check_source_admission_bridge import BridgeError, check_bridge

KERNEL = Path("crates/rstest-bdd-patterns/src/source/kernel.rs")

GATED_TYPES = """\
#[cfg(verus_keep_ghost)]
verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteDomain {
    Raw,
    Normalized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionExcess {
    pub len: usize,
    pub limit: usize,
    pub domain: ByteDomain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    Positive { count: usize },
    Zero,
    Interrupted,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderState {
    Reading { raw_len: usize },
    Complete { raw_len: usize },
    Rejected { len: usize, limit: usize, domain: ByteDomain },
    IoFailed,
}

}
"""

SHIPPED_TYPES = """\
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteDomain {
    Raw,
    Normalized,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionExcess {
    pub len: usize,
    pub limit: usize,
    pub domain: ByteDomain,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    Positive { count: usize },
    Zero,
    Interrupted,
    Failed,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderState {
    Reading { raw_len: usize },
    Complete { raw_len: usize },
    Rejected { len: usize, limit: usize, domain: ByteDomain },
    IoFailed,
}
"""

FUNCTIONS = """\
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::checked_add_contract(a as nat, b as nat, result),
))]
pub fn checked_add(a: usize, b: usize) -> Option<usize> { a.checked_add(b) }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::normalized_len_contract(raw_len as nat, ends_with_lf, result),
))]
pub fn normalized_len(raw_len: usize, ends_with_lf: bool) -> Option<usize> { None }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::first_rejected_contract(limit as nat, result),
))]
pub fn first_rejected_len(limit: usize) -> usize { limit }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::admit_feature_contract(
            raw_len as nat,
            ends_with_lf,
            raw_limit as nat,
            max_normalized_len,
            result,
        ),
))]
pub fn admit_feature_len(
    raw_len: usize,
    ends_with_lf: bool,
    raw_limit: usize,
    max_normalized_len: Option<usize>,
) -> Option<AdmissionExcess> { None }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::admit_normalized_contract(
            raw_len as nat,
            ends_with_lf,
            max_normalized_len,
            result,
        ),
))]
pub fn admit_normalized_len(
    raw_len: usize,
    ends_with_lf: bool,
    max_normalized_len: Option<usize>,
) -> Option<AdmissionExcess> { None }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::zero_transition_contract(raw_len as nat, raw_limit as nat, result)
))]
pub fn zero_transition(raw_len: usize, raw_limit: usize) -> ReaderState {
    let _ = (raw_len, raw_limit);
    ReaderState::IoFailed
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::positive_transition_contract(
            raw_len as nat,
            count as nat,
            raw_limit as nat,
            result
        )
))]
pub fn positive_transition(
    raw_len: usize,
    count: usize,
    raw_limit: usize,
) -> ReaderState {
    let _ = (raw_len, count, raw_limit);
    ReaderState::IoFailed
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::read_transition_contract(
            raw_len as nat,
            event,
            raw_limit as nat,
            result,
        ),
))]
pub fn read_transition(
    raw_len: usize,
    event: ReadEvent,
    raw_limit: usize,
) -> ReaderState {
    let _ = (raw_len, event, raw_limit);
    ReaderState::IoFailed
}
"""


def write_tree(
    root: Path, *, preamble: str | None = None, functions: str | None = None
) -> Path:
    """Write a minimal proof tree and return the kernel path."""
    kernel_path = root / KERNEL
    kernel_path.parent.mkdir(parents=True)
    types = GATED_TYPES + "\n" + SHIPPED_TYPES if preamble is None else preamble
    body = FUNCTIONS if functions is None else functions
    kernel_path.write_text(types + "\n" + body)
    proof_root = root / "verus/source_admission/main.rs"
    proof_root.parent.mkdir(parents=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
    return kernel_path


def test_matching_tree_passes(tmp_path: Path) -> None:
    """The fixture that mirrors the real declarations is accepted."""
    write_tree(tmp_path)

    check_bridge(tmp_path)


@pytest.mark.parametrize("function", ["checked_add", "read_transition"])
def test_missing_contract_attribute_is_refused(tmp_path: Path, function: str) -> None:
    """A kernel without the verified contract attribute is refused."""
    body = FUNCTIONS.replace(f"crate::spec::{function}_contract", "unverified_contract")
    write_tree(tmp_path, functions=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


ADMIT_NORMALIZED_HEADER = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
    "    result => ensures\n"
    "        crate::spec::admit_normalized_contract"
)


def test_missing_function_is_refused(tmp_path: Path) -> None:
    """A kernel without one of the proved functions is refused."""
    start = FUNCTIONS.index(ADMIT_NORMALIZED_HEADER)
    end = FUNCTIONS.index("#[cfg_attr", start + 1)
    body = FUNCTIONS[:start] + FUNCTIONS[end:]
    write_tree(tmp_path, functions=body)

    with pytest.raises(BridgeError, match="does not declare admit_normalized_len"):
        check_bridge(tmp_path)


CHECKED_ADD_ATTRIBUTE = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
    "    result => ensures\n"
    "        crate::spec::checked_add_contract(a as nat, b as nat, result),\n"
    "))]"
)


def test_conditional_contract_attribute_is_refused(tmp_path: Path) -> None:
    """A contract conditionally compiled away is refused."""
    body = FUNCTIONS.replace(
        CHECKED_ADD_ATTRIBUTE,
        "#[cfg(any())]\n" + CHECKED_ADD_ATTRIBUTE,
    )
    write_tree(tmp_path, functions=body)

    with pytest.raises(BridgeError, match="conditionally compiles checked_add"):
        check_bridge(tmp_path)


def test_tautological_postcondition_is_refused(tmp_path: Path) -> None:
    """A postcondition weakened by a tautology is not the kernel contract."""
    body = FUNCTIONS.replace(
        "crate::spec::checked_add_contract(a as nat, b as nat, result)",
        "true || crate::spec::checked_add_contract(a as nat, b as nat, result)",
    )
    write_tree(tmp_path, functions=body)

    with pytest.raises(BridgeError, match="verified kernel contract"):
        check_bridge(tmp_path)


def test_one_variant_divergence_is_refused(tmp_path: Path) -> None:
    """A one-variant divergence between the branches is refused."""
    diverged = GATED_TYPES.replace("Failed,", "FailedBorrow,")
    write_tree(tmp_path, preamble=diverged + "\n" + SHIPPED_TYPES)

    with pytest.raises(BridgeError, match="ReadEvent declarations disagree"):
        check_bridge(tmp_path)


def test_renamed_path_is_refused(tmp_path: Path) -> None:
    """A `#[path]` naming a copy outside the production location is refused."""
    write_tree(tmp_path)
    copy = tmp_path / "elsewhere/kernel.rs"
    copy.parent.mkdir()
    copy.write_text((tmp_path / KERNEL).read_text(encoding="utf-8"), encoding="utf-8")
    proof_root = tmp_path / "verus/source_admission/main.rs"
    copied = copy.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{copied}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)
