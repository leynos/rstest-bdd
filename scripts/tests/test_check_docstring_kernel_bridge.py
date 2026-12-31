"""Failure-driven coverage for the DocString kernel bridge check."""

from pathlib import Path

import pytest
from check_docstring_kernel_bridge import BridgeError, check_bridge

KERNEL = Path("crates/rstest-bdd-patterns/src/docstring/kernel.rs")
PROOF_ROOT = Path("verus/docstring_location/main.rs")
SPEC = Path("verus/docstring_location/spec.rs")

KERNEL_BODY = """\
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result as int == crate::spec::clamp_nat(value as int, limit as int),
))]
pub fn clamp_to(value: usize, limit: usize) -> usize {
    if value <= limit { value } else { limit }
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result.0 as int == crate::spec::clamp_nat(step_end as int, source_len as int),
        result.0 as int <= result.1 as int,
        result.1 as int <= source_len as int,
        result.1 as int == crate::spec::range_end_nat(
            source_len as int,
            step_end as int,
            next_step_start as int,
            table_start as int,
            container_limit as int,
        ),
))]
pub fn range_bounds(
    source_len: usize,
    step_end: usize,
    next_step_start: usize,
    table_start: usize,
    container_limit: usize,
) -> (usize, usize) {
    let _ = (next_step_start, table_start, container_limit);
    (step_end.min(source_len), step_end.min(source_len))
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result == crate::spec::disjoint_spec(pairs@),
))]
pub fn ranges_disjoint(pairs: &[(usize, usize)]) -> bool {
    let _ = pairs;
    true
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::spliced_contract(pairs@, source_len as int, result),
))]
pub fn spliced_len(source_len: usize, pairs: &[(usize, usize)]) -> Option<usize> {
    let _ = pairs;
    None
}
"""

SPEC_BODY = """\
pub spec fn clamp_nat(value: int, limit: int) -> int;
pub spec fn range_end_nat(
    source_len: int,
    step_end: int,
    next_step_start: int,
    table_start: int,
    container_limit: int,
) -> int;
pub spec fn disjoint_spec(pairs: Seq<(usize, usize)>) -> bool;
pub proof fn spliced_contract(
    pairs: Seq<(usize, usize)>,
    source_len: int,
    result: Option<usize>,
) ensures true;
"""


def write_tree(
    root: Path, *, kernel: str | None = None, spec: str | None = None
) -> Path:
    """Write a minimal proof tree and return the kernel path."""
    kernel_path = root / KERNEL
    kernel_path.parent.mkdir(parents=True)
    kernel_path.write_text(KERNEL_BODY if kernel is None else kernel)

    proof_root = root / PROOF_ROOT
    proof_root.parent.mkdir(parents=True, exist_ok=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    spec_path = root / SPEC
    spec_path.write_text(SPEC_BODY if spec is None else spec)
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
    proof_root = tmp_path / PROOF_ROOT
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
    """A proof root importing the kernel without `#[path]` is refused."""
    write_tree(tmp_path)
    (tmp_path / PROOF_ROOT).write_text("mod kernel;\n", encoding="utf-8")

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


def test_conditional_kernel_import_is_refused(tmp_path: Path) -> None:
    """A disabled production import cannot hide an active copied kernel."""
    _write_proof_import(
        tmp_path,
        '#[cfg(any())]\n#[path = "@PRODUCTION@"]\nmod kernel;\nfn main() {}\n',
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


def test_comment_markers_in_literals_do_not_hide_a_nested_import(
    tmp_path: Path,
) -> None:
    """A URL literal's `//` must not blank the braces of an enclosing module."""
    _write_proof_import(
        tmp_path,
        'const DOC: &str = "https://example.com";\n'
        'mod wrapper {\n    #[path = "@PRODUCTION@"]\n    mod kernel;\n}\n'
        "fn main() {}\n",
    )

    with pytest.raises(BridgeError, match="nested scope"):
        check_bridge(tmp_path)


def test_missing_kernel_function_is_refused(tmp_path: Path) -> None:
    """A kernel missing a verified function is refused."""
    write_tree(tmp_path, kernel=KERNEL_BODY.replace("pub fn clamp_to", "pub fn other"))

    with pytest.raises(BridgeError, match="does not declare clamp_to"):
        check_bridge(tmp_path)


def test_kernel_function_in_nested_module_is_refused(tmp_path: Path) -> None:
    """A kernel wrapped in a conditional module is not the compiled kernel."""
    wrapped = f"#[cfg(any())]\nmod disabled {{\n{KERNEL_BODY}}}\n"
    write_tree(tmp_path, kernel=wrapped)

    with pytest.raises(BridgeError, match="nested scope"):
        check_bridge(tmp_path)


def test_braces_in_literals_do_not_count_as_a_nested_scope(tmp_path: Path) -> None:
    """Unmatched braces inside string or character literals are not scopes."""
    literal_prefix = (
        'const LABEL: &str = "{";\n'
        'const GROUP: &str = "{}";\n'
        "const OPEN: char = '{';\n"
        'const RAW: &str = r#"}"#;\n'
        "fn borrowed<'a>(text: &'a str) -> &'a str { text }\n"
    )
    write_tree(tmp_path, kernel=literal_prefix + KERNEL_BODY)

    check_bridge(tmp_path)


def test_missing_contract_attribute_is_refused(tmp_path: Path) -> None:
    """A kernel function without its verified contract is refused."""
    body = KERNEL_BODY.replace(
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures\n"
        "        result as int == crate::spec::clamp_nat(value as int, limit as int),\n"
        "))]\n",
        "",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified contract"):
        check_bridge(tmp_path)


def test_tautological_postcondition_is_refused(tmp_path: Path) -> None:
    """A postcondition weakened by a tautology is not the kernel contract."""
    body = KERNEL_BODY.replace(
        "result == crate::spec::disjoint_spec(pairs@),",
        "true || result == crate::spec::disjoint_spec(pairs@),",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified contract"):
        check_bridge(tmp_path)


def test_commented_contract_is_refused(tmp_path: Path) -> None:
    """A contract mention in a comment is not an attached attribute."""
    body = KERNEL_BODY.replace(
        "        result == crate::spec::disjoint_spec(pairs@),",
        "        // result == crate::spec::disjoint_spec(pairs@),",
    )
    write_tree(tmp_path, kernel=body)

    with pytest.raises(BridgeError, match="verified contract"):
        check_bridge(tmp_path)


def test_missing_spec_function_is_refused(tmp_path: Path) -> None:
    """A spec module missing a named specification is refused."""
    spec = SPEC_BODY.replace("pub spec fn clamp_nat", "pub spec fn other")
    write_tree(tmp_path, spec=spec)

    with pytest.raises(BridgeError, match="does not define clamp_nat"):
        check_bridge(tmp_path)
