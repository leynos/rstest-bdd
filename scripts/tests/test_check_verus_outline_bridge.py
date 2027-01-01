"""Failure-driven coverage for the outline-substitution bridge check."""

from pathlib import Path

import outline_bridge_fixtures as fixtures
import pytest
from check_verus_kernel_bridge import BridgeError, check_bridge

OUTLINE_KERNEL = Path(
    "crates/rstest-bdd-macros/src/parsing/outline_substitution/kernel.rs"
)
PATTERNS_OUTLINE = Path("crates/rstest-bdd-patterns/src/outline.rs")

OUTLINE_KERNEL_BODY = """\
#[cfg(verus_keep_ghost)]
verus! {

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinePlaceholder {
    pub range: Range<usize>,
    pub header_index: usize,
}

}

#[cfg(not(verus_keep_ghost))]
fn new_output(capacity: usize) -> String { String::with_capacity(capacity) }

#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures result@ == Seq::<char>::empty(),
))]
fn new_output(_capacity: usize) -> String { String::new() }

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires
        crate::spec::well_formed(
            template.spec_bytes(),
            references@,
            expected_cells as int,
        ),
    ensures
        match result {
            Ok(out) => crate::spec::emits(
                template.spec_bytes(),
                references@,
                cells@,
                out@,
            ),
            Err(_) => true,
        },
))]
pub(crate) fn render_active(
    template: &str,
    references: &[OutlinePlaceholder],
    cells: &[String],
    expected_cells: usize,
) -> Result<String, RenderError> {
    let _ = (template, references, cells, expected_cells);
    Err(RenderError::LengthOverflow)
}
"""

SHIPPED_OUTLINE_PLACEHOLDER = """\
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinePlaceholder {
    pub range: Range<usize>,
    pub header_index: usize,
}
"""


def write_outline(
    root: Path, *, kernel: str | None = None, shipped: str | None = None
) -> Path:
    """Write an outline proof fixture and return the kernel path."""
    kernel_path = root / OUTLINE_KERNEL
    kernel_path.parent.mkdir(parents=True, exist_ok=True)
    kernel_path.write_text(
        OUTLINE_KERNEL_BODY if kernel is None else kernel, encoding="utf-8"
    )
    (root / PATTERNS_OUTLINE).parent.mkdir(parents=True, exist_ok=True)
    (root / PATTERNS_OUTLINE).write_text(
        SHIPPED_OUTLINE_PLACEHOLDER if shipped is None else shipped,
        encoding="utf-8",
    )
    proof_root = root / "verus/outline_substitution/main.rs"
    proof_root.parent.mkdir(parents=True, exist_ok=True)
    proof_root.write_text(
        f'#[path = "../../{OUTLINE_KERNEL.as_posix()}"]\n'
        "mod kernel;\n\nfn main() {}\n",
        encoding="utf-8",
    )
    return kernel_path


def test_outline_bridge_accepts_the_matching_tree(tmp_path: Path) -> None:
    """The outline fixture that mirrors the real twin and contract is accepted."""
    fixtures.write_tree(tmp_path)

    check_bridge(tmp_path)


def test_outline_contract_mutation_is_refused(tmp_path: Path) -> None:
    """An outline contract with an extra clause is refused."""
    fixtures.write_tree(tmp_path)
    body = OUTLINE_KERNEL_BODY.replace(
        "Err(_) => true,",
        "Err(_) => true, Ok(_) => crate::spec::yes(),",
    )
    fixtures.write_outline(tmp_path, kernel=body)

    with pytest.raises(
        BridgeError, match="does not attach the verified render contract"
    ):
        check_bridge(tmp_path)


def test_outline_twin_drift_is_refused(tmp_path: Path) -> None:
    """A ghost OutlinePlaceholder that differs from the shipped one is refused."""
    fixtures.write_tree(tmp_path)
    shipped = SHIPPED_OUTLINE_PLACEHOLDER.replace(
        "header_index: usize", "header_index: u32"
    )
    fixtures.write_outline(tmp_path, shipped=shipped)

    with pytest.raises(BridgeError, match="OutlinePlaceholder declarations disagree"):
        check_bridge(tmp_path)


def test_outline_shipped_reservation_drift_is_refused(tmp_path: Path) -> None:
    """A shipped new_output that drops its reservation is refused."""
    fixtures.write_tree(tmp_path)
    kernel = fixtures.OUTLINE_KERNEL_BODY.replace(
        "String::with_capacity(capacity)", "String::new()"
    )
    fixtures.write_outline(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="String::with_capacity"):
        check_bridge(tmp_path)


def test_outline_ghost_reservation_drift_is_refused(tmp_path: Path) -> None:
    """A ghost new_output that reserves a capacity is refused."""
    fixtures.write_tree(tmp_path)
    kernel = fixtures.OUTLINE_KERNEL_BODY.replace(
        "fn new_output(_capacity: usize) -> String { String::new() }",
        "fn new_output(_capacity: usize) -> String "
        "{ String::with_capacity(_capacity) }",
    )
    fixtures.write_outline(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="ghost new_output"):
        check_bridge(tmp_path)


def test_outline_missing_ghost_reservation_twin_is_refused(tmp_path: Path) -> None:
    """Dropping the ghost new_output twin is refused."""
    fixtures.write_tree(tmp_path)
    ghost = (
        "#[cfg(verus_keep_ghost)]\n"
        "#[cfg_attr(verus_keep_ghost, verus_spec(\n"
        "    result => ensures result@ == Seq::<char>::empty(),\n"
        "))]\n"
        "fn new_output(_capacity: usize) -> String { String::new() }\n\n"
    )
    kernel = fixtures.OUTLINE_KERNEL_BODY.replace(ghost, "")
    fixtures.write_outline(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="one shipped and one ghost new_output"):
        check_bridge(tmp_path)


def test_outline_proof_import_copy_is_refused(tmp_path: Path) -> None:
    """An outline proof root importing a copied kernel is refused."""
    fixtures.write_tree(tmp_path)
    copy = tmp_path / "elsewhere/kernel.rs"
    copy.parent.mkdir()
    copy.write_text(OUTLINE_KERNEL_BODY, encoding="utf-8")
    proof_root = tmp_path / "verus/outline_substitution/main.rs"
    proof_root.write_text(
        '#[path = "../../elsewhere/kernel.rs"]\nmod kernel;\n\nfn main() {}\n',
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="imports kernel from"):
        check_bridge(tmp_path)
