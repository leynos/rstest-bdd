"""Proof-tree fixtures shared by the Verus bridge test modules.

Each fixture writes the smallest tree the bridge check accepts for one proof
root, so an outline test can vary one file without repeating the harness
setup.
"""

from pathlib import Path

HARNESS_KERNEL = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)

HARNESS_GATED_TYPES = """\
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

HARNESS_SHIPPED_TYPES = """\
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

HARNESS_KERNEL_BODY = """\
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


def write_tree(
    root: Path, *, preamble: str | None = None, kernel: str | None = None
) -> Path:
    """Write a minimal proof tree and return the kernel path."""
    kernel_path = root / HARNESS_KERNEL
    kernel_path.parent.mkdir(parents=True)
    types = (
        HARNESS_GATED_TYPES + "\n" + HARNESS_SHIPPED_TYPES
        if preamble is None
        else preamble
    )
    content = HARNESS_KERNEL_BODY if kernel is None else kernel
    kernel_path.write_text(types + "\n" + content)
    proof_root = root / "verus/harness_borrow/main.rs"
    proof_root.parent.mkdir(parents=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
    write_outline(root)
    return kernel_path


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
