"""Failure-driven coverage for the Verus step-pattern bridge check."""

from pathlib import Path

import pytest
from check_verus_step_pattern_bridge import BridgeError, check_bridge

KERNEL = Path("crates/rstest-bdd-patterns/src/pattern/kernel.rs")
TWIN = Path("crates/rstest-bdd-patterns/src/pattern/kernel/verified.rs")
PROJECTION_TWIN = Path(
    "crates/rstest-bdd-patterns/src/pattern/kernel/verified_projection.rs"
)
PROOF_ROOT = Path("verus/step_pattern/main.rs")

PROOF_FUNCTIONS = (
    "is_name_byte",
    "is_ascii_whitespace",
    "scan_name",
    "skip_whitespace",
    "scan_hint",
    "scan_balanced_body",
    "scan_placeholder",
)

SHIPPED_BODY = """\
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderScan {
    Closed { close: usize },
    Unterminated,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintScan {
    Closed { start: usize, close: usize },
    Unterminated,
}
"""

SHIPPED_FUNCTIONS = """\
#[cfg(not(verus_keep_ghost))]
pub(crate) fn is_name_byte(byte: u8) -> bool {
    byte == b'_'
}

#[cfg(not(verus_keep_ghost))]
pub(crate) fn is_ascii_whitespace(byte: u8) -> bool {
    byte == b' '
}

#[cfg(not(verus_keep_ghost))]
pub(crate) fn scan_name(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        index += 1;
    }
    index
}

#[cfg(not(verus_keep_ghost))]
pub(crate) fn skip_whitespace(bytes: &[u8], index: usize) -> usize {
    let mut cursor = index;
    cursor
}

#[cfg(not(verus_keep_ghost))]
fn scan_hint(bytes: &[u8], colon: usize) -> HintScan {
    let hint_start = colon + 1;
    HintScan::Unterminated
}

#[cfg(not(verus_keep_ghost))]
fn scan_balanced_body(bytes: &[u8], start: usize) -> PlaceholderScan {
    let mut cursor = start;
    PlaceholderScan::Unterminated
}

#[cfg(not(verus_keep_ghost))]
pub fn scan_placeholder(bytes: &[u8], start: usize) -> PlaceholderScan {
    let name_end = scan_name(bytes, start);
    let after_whitespace = skip_whitespace(bytes, name_end);
    PlaceholderScan::Unterminated
}

#[cfg(not(verus_keep_ghost))]
pub(crate) fn placeholder_indices(flags: &[bool]) -> Vec<usize> {
    let mut indices: Vec<usize> = Vec::new();
    let mut index: usize = 0;
    while index < flags.len() {
        if flags[index] {
            indices.push(index);
        }
        index += 1;
    }
    indices
}
"""

EXPORT_BLOCK = """\
#[cfg(verus_keep_ghost)]
#[path = "kernel/verified.rs"]
mod verified;
#[cfg(verus_keep_ghost)]
#[path = "kernel/verified_projection.rs"]
mod verified_projection;
#[cfg(verus_keep_ghost)]
pub use verified::{
    HintScan,
    PlaceholderScan,
    placeholder_indices,
    scan_name,
    scan_placeholder,
    skip_whitespace,
};
"""

TWIN_BODY = """\
use vstd::prelude::{verus};

verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderScan {
    Closed { close: usize },
    Unterminated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintScan {
    Closed { start: usize, close: usize },
    Unterminated,
}

pub fn is_name_byte(byte: u8) -> (result: bool)
    ensures result == (byte == b'_'),
{
    byte == b'_'
}

pub fn is_ascii_whitespace(byte: u8) -> (result: bool)
    ensures result == (byte == b' '),
{
    byte == b' '
}

pub fn scan_name(bytes: &[u8], start: usize) -> (result: usize)
    ensures result <= bytes.len(),
{
    let mut index = start + 1;
    while index < bytes.len() {
        index += 1;
    }
    index
}

pub fn skip_whitespace(bytes: &[u8], index: usize) -> (result: usize)
    ensures result <= bytes.len(),
{
    let mut cursor = index;
    cursor
}

pub fn scan_hint(bytes: &[u8], colon: usize) -> (result: HintScan)
    ensures true,
{
    let hint_start = colon + 1;
    HintScan::Unterminated
}

pub fn scan_balanced_body(bytes: &[u8], start: usize) -> (result: PlaceholderScan)
    ensures true,
{
    let mut cursor = start;
    PlaceholderScan::Unterminated
}

pub fn scan_placeholder(bytes: &[u8], start: usize) -> (result: PlaceholderScan)
    ensures true,
{
    let name_end = scan_name(bytes, start);
    let after_whitespace = skip_whitespace(bytes, name_end);
    PlaceholderScan::Unterminated
}

}
"""

PROJECTION_TWIN_BODY = """\
use vstd::prelude::{verus};

verus! {

pub fn placeholder_indices(flags: &[bool]) -> (result: Vec<usize>)
    ensures true,
{
    let mut indices: Vec<usize> = Vec::new();
    let mut index: usize = 0;
    while index < flags.len() {
        if flags[index] {
            indices.push(index);
        }
        index += 1;
    }
    indices
}

}
"""


def write_tree(
    root: Path,
    *,
    kernel: str | None = None,
    twin: str | None = None,
    projection_twin: str | None = None,
) -> Path:
    """Write a minimal proof tree and return the kernel path."""
    kernel_path = root / KERNEL
    kernel_path.parent.mkdir(parents=True, exist_ok=True)
    if kernel is None:
        kernel = SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK
    kernel_path.write_text(kernel, encoding="utf-8")
    verified = root / TWIN
    verified.parent.mkdir(parents=True, exist_ok=True)
    verified.write_text(TWIN_BODY if twin is None else twin, encoding="utf-8")
    projection = root / PROJECTION_TWIN
    projection.write_text(
        PROJECTION_TWIN_BODY if projection_twin is None else projection_twin,
        encoding="utf-8",
    )
    proof_root = root / PROOF_ROOT
    proof_root.parent.mkdir(parents=True, exist_ok=True)
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )
    return kernel_path


def test_matching_tree_passes(tmp_path: Path) -> None:
    """A fixture mirroring the real kernel and twins is accepted."""
    write_tree(tmp_path)

    check_bridge(tmp_path)


def test_missing_export_is_refused(tmp_path: Path) -> None:
    """A kernel that omits a verified re-export is refused."""
    kernel = (SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK).replace(
        "    placeholder_indices,\n", ""
    )
    write_tree(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="does not re-export"):
        check_bridge(tmp_path)


def test_statement_divergence_is_refused(tmp_path: Path) -> None:
    """A one-statement drift between shipped and twin is refused."""
    twin = TWIN_BODY.replace(
        "    let mut cursor = index;\n",
        "    let mut cursor = index;\n    let _ = bytes;\n",
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="executable statements differ"):
        check_bridge(tmp_path)


def test_rustfmt_layout_difference_passes(tmp_path: Path) -> None:
    """A formatting-only layout difference between shipped and twin passes."""
    one_line_arm = (
        "        HintScan::Closed { start: hint_start, close: colon }"
        " => HintScan::Unterminated,\n"
    )
    twin = TWIN_BODY.replace(
        "    HintScan::Unterminated\n",
        "    match HintScan::Unterminated {\n"
        + one_line_arm
        + "        _ => HintScan::Unterminated,\n"
        "    }\n",
        1,
    )
    kernel = (SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK).replace(
        "    HintScan::Unterminated\n",
        "    match HintScan::Unterminated {\n"
        "        HintScan::Closed {\n"
        "            start: hint_start,\n"
        "            close: colon,\n"
        "        } => HintScan::Unterminated,\n"
        "        _ => HintScan::Unterminated,\n"
        "    }\n",
        1,
    )
    write_tree(tmp_path, kernel=kernel, twin=twin)

    check_bridge(tmp_path)


def test_parameter_divergence_is_refused(tmp_path: Path) -> None:
    """A changed parameter list between shipped and twin is refused."""
    twin = TWIN_BODY.replace(
        "pub fn skip_whitespace(bytes: &[u8], index: usize)",
        "pub fn skip_whitespace(bytes: &[u8], start: usize)",
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="parameters differ"):
        check_bridge(tmp_path)


def test_enum_divergence_is_refused(tmp_path: Path) -> None:
    """A changed variant between shipped and twin enums is refused."""
    twin = TWIN_BODY.replace(
        "    Unterminated,\n}", "    Unterminated,\n    Extra,\n}", 1
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="PlaceholderScan differs"):
        check_bridge(tmp_path)


def test_projection_divergence_is_refused(tmp_path: Path) -> None:
    """A changed projection step in the twin is refused."""
    projection = PROJECTION_TWIN_BODY.replace("indices.push(index);", "indices.pop();")
    write_tree(tmp_path, projection_twin=projection)

    with pytest.raises(
        BridgeError, match="placeholder_indices executable statements differ"
    ):
        check_bridge(tmp_path)


def test_conditional_kernel_import_is_refused(tmp_path: Path) -> None:
    """A proof root importing the kernel conditionally is refused."""
    kernel_path = write_tree(tmp_path)
    proof_root = tmp_path / PROOF_ROOT
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[cfg(any())]\n#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="conditionally"):
        check_bridge(tmp_path)


def test_unrelated_earlier_conditional_is_not_attached(tmp_path: Path) -> None:
    """An earlier conditional item does not make the kernel import conditional."""
    kernel_path = write_tree(tmp_path)
    proof_root = tmp_path / PROOF_ROOT
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        "#[cfg(any())]\nconst UNUSED: usize = 0;\n\n"
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    check_bridge(tmp_path)


def test_path_text_in_earlier_item_is_not_attached(tmp_path: Path) -> None:
    """A path-looking string in another item is not the kernel's attribute."""
    kernel_path = write_tree(tmp_path)
    proof_root = tmp_path / PROOF_ROOT
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'const DECOY: &str = r#"#[path = "{relative}"]"#;\n'
        "mod kernel;\n\nfn main() {}\n",
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="by \\#\\[path\\]"):
        check_bridge(tmp_path)


def test_renamed_path_is_refused(tmp_path: Path) -> None:
    """A proof root pointing at a copied kernel is refused."""
    kernel_path = write_tree(tmp_path)
    copy = tmp_path / "elsewhere/kernel.rs"
    copy.parent.mkdir()
    copy.write_text(kernel_path.read_text(encoding="utf-8"), encoding="utf-8")
    proof_root = tmp_path / PROOF_ROOT
    relative = copy.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(
        f'#[path = "{relative}"]\nmod kernel;\n\nfn main() {{}}\n',
        encoding="utf-8",
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)
