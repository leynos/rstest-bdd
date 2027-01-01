"""Failure-driven coverage for the Verus step-resolution bridge check."""

import dataclasses
from pathlib import Path

import pytest
from verus_step_resolution_bridge import (
    RESOLUTION_PATH,
    SCORE_PATH,
    BridgeError,
    check_step_resolution_bridge,
)

SCORE_TYPES = """\
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SpecificityScore {
    /// Total number of literal characters in the pattern.
    pub literal_chars: usize,
    /// Number of placeholder tokens in the pattern.
    pub placeholder_count: usize,
    /// Number of placeholders with type hints (e.g., `{n:u32}`).
    pub typed_placeholder_count: usize,
}

#[cfg(verus_keep_ghost)]
verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SpecificityScore {
    /// Total number of literal characters in the pattern.
    pub literal_chars: usize,
    /// Number of placeholder tokens in the pattern.
    pub placeholder_count: usize,
    /// Number of placeholders with type hints (e.g., `{n:u32}`).
    pub typed_placeholder_count: usize,
}

}
"""

RESOLUTION_TYPES = """\
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidateResolution {
    Missing,
    Unique(usize),
    Tied(Vec<usize>),
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CandidateRank {
    pub is_exact: bool,
    pub score: SpecificityScore,
}

#[cfg(verus_keep_ghost)]
verus! {

#[verifier::allow(autoderive_clone_without_spec)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidateResolution {
    Missing,
    Unique(usize),
    Tied(Vec<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CandidateRank {
    pub is_exact: bool,
    pub score: SpecificityScore,
}

}
"""

SCORE_FUNCTIONS = """\
impl SpecificityScore {
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(result => ensures result == crate::spec::score_cmp(*self, *other))
    )]
    #[must_use]
    pub fn cmp_score(&self, other: &Self) -> Ordering {
        Ordering::Equal
    }
}
"""

RESOLUTION_FUNCTIONS = """\
impl CandidateRank {
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(result => ensures crate::spec::cmp_contract(*self, *other, result))
    )]
    #[must_use]
    pub fn cmp_rank(&self, other: &Self) -> Ordering {
        Ordering::Equal
    }
}

#[cfg_attr(
    verus_keep_ghost,
    verus_spec(result => ensures crate::spec::is_resolution_of(rows@, result))
)]
#[must_use]
pub fn resolve_candidates(rows: &[CandidateRank]) -> CandidateResolution {
    CandidateResolution::Missing
}
"""


@dataclasses.dataclass(slots=True)
class TreeOverrides:
    """Optional replacement fragments for one generated proof tree."""

    score_types: str | None = None
    score_functions: str | None = None
    resolution_types: str | None = None
    resolution_functions: str | None = None
    proof_root: str | None = None


def write_tree(root: Path, overrides: TreeOverrides | None = None) -> None:
    """Write a minimal proof tree mirroring the real bridge layout."""
    overrides = overrides or TreeOverrides()
    score_path = root / SCORE_PATH
    score_path.parent.mkdir(parents=True)
    score_path.write_text(
        (SCORE_TYPES if overrides.score_types is None else overrides.score_types)
        + (
            SCORE_FUNCTIONS
            if overrides.score_functions is None
            else overrides.score_functions
        ),
        encoding="utf-8",
    )
    resolution_path = root / RESOLUTION_PATH
    resolution_path.write_text(
        (
            RESOLUTION_TYPES
            if overrides.resolution_types is None
            else overrides.resolution_types
        )
        + (
            RESOLUTION_FUNCTIONS
            if overrides.resolution_functions is None
            else overrides.resolution_functions
        ),
        encoding="utf-8",
    )
    proof = root / "verus/step_resolution/main.rs"
    proof.parent.mkdir(parents=True)
    # Rust accepts forward slashes on every platform; emitting POSIX separators
    # also lets the fault tests below rewrite the import path portably.
    score_rel = (Path("../..") / SCORE_PATH).as_posix()
    resolution_rel = (Path("../..") / RESOLUTION_PATH).as_posix()
    proof.write_text(
        overrides.proof_root
        or (
            f'#[path = "{score_rel}"]\nmod score;\n'
            f'#[path = "{resolution_rel}"]\nmod resolution;\n\n'
            "fn main() {}\n"
        ),
        encoding="utf-8",
    )


def test_matching_tree_passes(tmp_path: Path) -> None:
    """The fixture mirroring the production bridge is accepted."""
    write_tree(tmp_path)

    check_step_resolution_bridge(tmp_path)


def test_tautological_resolution_contract_is_refused(tmp_path: Path) -> None:
    """A weakened postcondition for the fold is not the verified contract."""
    functions = RESOLUTION_FUNCTIONS.replace(
        "crate::spec::is_resolution_of(rows@, result)",
        "true || crate::spec::is_resolution_of(rows@, result)",
    )
    write_tree(tmp_path, TreeOverrides(resolution_functions=functions))

    with pytest.raises(BridgeError, match="verified contract"):
        check_step_resolution_bridge(tmp_path)


def test_missing_cmp_rank_contract_is_refused(tmp_path: Path) -> None:
    """A fold proof whose cmp_rank contract is missing is refused."""
    functions = RESOLUTION_FUNCTIONS.replace(
        "crate::spec::cmp_contract(*self, *other, result)",
        "true",
    )
    write_tree(tmp_path, TreeOverrides(resolution_functions=functions))

    with pytest.raises(BridgeError, match="verified contract"):
        check_step_resolution_bridge(tmp_path)


def test_missing_score_contract_is_refused(tmp_path: Path) -> None:
    """A score without its verified contract is refused."""
    functions = SCORE_FUNCTIONS.replace(
        "verus_spec(result => ensures result == crate::spec::score_cmp(*self, *other))",
        "verus_spec(result => ensures true)",
    )
    write_tree(tmp_path, TreeOverrides(score_functions=functions))

    with pytest.raises(BridgeError, match="verified contract"):
        check_step_resolution_bridge(tmp_path)


def test_commented_contract_is_refused(tmp_path: Path) -> None:
    """A contract mention in a comment does not attach to the function."""
    functions = SCORE_FUNCTIONS.replace(
        "verus_spec(result => ensures result == crate::spec::score_cmp(*self, *other))",
        "// result == crate::spec::score_cmp(*self, *other)",
    )
    write_tree(tmp_path, TreeOverrides(score_functions=functions))

    with pytest.raises(BridgeError, match="verified contract"):
        check_step_resolution_bridge(tmp_path)


def test_conditional_definition_is_refused(tmp_path: Path) -> None:
    """A conditionally compiled verified function is refused."""
    functions = SCORE_FUNCTIONS.replace(
        "    #[must_use]\n    pub fn cmp_score",
        "    #[cfg(any())]\n    #[must_use]\n    pub fn cmp_score",
    )
    write_tree(tmp_path, TreeOverrides(score_functions=functions))

    with pytest.raises(BridgeError, match="conditionally compiles"):
        check_step_resolution_bridge(tmp_path)


@pytest.mark.parametrize(
    "header",
    [
        "impl SpecificityScore {",
        "impl SpecificityScore\n{",
    ],
    ids=["same_line", "multiline"],
)
def test_enclosing_item_guard_is_refused(tmp_path: Path, header: str) -> None:
    """A conditionally compiled enclosing impl is refused."""
    functions = SCORE_FUNCTIONS.replace(
        "impl SpecificityScore {",
        f"#[cfg(any())]\n{header}",
    )
    assert functions != SCORE_FUNCTIONS, "fixture guard must change the impl"
    write_tree(tmp_path, TreeOverrides(score_functions=functions))

    with pytest.raises(BridgeError, match="conditionally compiles enclosing item"):
        check_step_resolution_bridge(tmp_path)


@pytest.mark.parametrize(
    "header",
    [
        "impl SpecificityScore {",
        "impl SpecificityScore\n{",
    ],
    ids=["same_line", "multiline"],
)
def test_multiline_enclosing_item_without_guard_is_accepted(
    tmp_path: Path, header: str
) -> None:
    """The same multi-line header without a guard is accepted."""
    functions = SCORE_FUNCTIONS.replace("impl SpecificityScore {", header)
    write_tree(tmp_path, TreeOverrides(score_functions=functions))

    check_step_resolution_bridge(tmp_path)


def test_renamed_score_import_is_refused(tmp_path: Path) -> None:
    """A proof root importing a copied score file is refused."""
    write_tree(tmp_path)
    proof = tmp_path / "verus/step_resolution/main.rs"
    proof.write_text(
        proof.read_text(encoding="utf-8").replace("src/score.rs", "src/score_copy.rs"),
        encoding="utf-8",
    )
    copy = tmp_path / "crates/rstest-bdd-patterns/src/score_copy.rs"
    copy.write_text(
        (tmp_path / SCORE_PATH).read_text(encoding="utf-8"), encoding="utf-8"
    )

    with pytest.raises(BridgeError, match="expected"):
        check_step_resolution_bridge(tmp_path)


def test_missing_score_import_is_refused(tmp_path: Path) -> None:
    """A proof root that does not import score is refused."""
    write_tree(
        tmp_path,
        TreeOverrides(
            proof_root=(
                '#[path = "../../crates/rstest-bdd-patterns/src/resolution.rs"]\n'
                "mod resolution;\n\nfn main() {}\n"
            ),
        ),
    )

    with pytest.raises(BridgeError, match="does not import a module named score"):
        check_step_resolution_bridge(tmp_path)


def test_conditional_import_is_refused(tmp_path: Path) -> None:
    """A conditionally enabled production import is refused."""
    write_tree(tmp_path)
    proof = tmp_path / "verus/step_resolution/main.rs"
    proof.write_text(
        proof.read_text(encoding="utf-8").replace(
            '#[path = "../../crates/rstest-bdd-patterns/src/score.rs"]',
            '#[cfg(any())]\n#[path = "../../crates/rstest-bdd-patterns/src/score.rs"]',
        ),
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="conditionally"):
        check_step_resolution_bridge(tmp_path)


def test_enum_variant_drift_is_refused(tmp_path: Path) -> None:
    """One different variant in the gated twin is refused."""
    gated = RESOLUTION_TYPES.replace(
        "    Unique(usize),\n    Tied(Vec<usize>),\n}\n\n#[derive(Clone, Copy",
        "    Unique(usize),\n    TiedTogether(Vec<usize>),\n}\n\n#[derive(Clone, Copy",
    )
    assert gated != RESOLUTION_TYPES, "fixture replacement must change the twin"
    write_tree(tmp_path, TreeOverrides(resolution_types=gated))

    with pytest.raises(BridgeError, match="CandidateResolution declarations disagree"):
        check_step_resolution_bridge(tmp_path)


def test_field_drift_is_refused(tmp_path: Path) -> None:
    """One different field between twin and shipped is refused."""
    gated = SCORE_TYPES.replace(
        "    pub typed_placeholder_count: usize,\n}\n\n}\n",
        "    pub typed_placeholder_count: u64,\n}\n\n}\n",
    )
    write_tree(tmp_path, TreeOverrides(score_types=gated))

    with pytest.raises(BridgeError, match="SpecificityScore declarations disagree"):
        check_step_resolution_bridge(tmp_path)
