"""Fixtures shared by the Verus step-pattern bridge tests."""

from pathlib import Path

KERNEL = Path("crates/rstest-bdd-patterns/src/pattern/kernel.rs")
TWIN = Path("crates/rstest-bdd-patterns/src/pattern/kernel/verified.rs")
PROJECTION = Path("crates/rstest-bdd-patterns/src/pattern/kernel/projection.rs")
PROJECTION_TWIN = Path(
    "crates/rstest-bdd-patterns/src/pattern/kernel/verified_projection.rs"
)
PROOF_ROOT = Path("verus/step_pattern/main.rs")


def write_proof_root(tmp_path: Path, kernel_path: Path, template: str) -> None:
    """Write a proof root importing `kernel_path`, expanding `{relative}`."""
    proof_root = tmp_path / PROOF_ROOT
    relative = kernel_path.relative_to(proof_root.parent, walk_up=True).as_posix()
    proof_root.write_text(template.replace("{relative}", relative), encoding="utf-8")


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
const OPEN_BRACE: u8 = b'{';
const CLOSE_BRACE: u8 = b'}';
const COLON: u8 = b':';
const BACKSLASH: u8 = b'\\';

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
pub enum Token {
    Literal(String),
    Placeholder { start: usize, end: usize, name: String, hint: Option<String> },
    OpenBrace { index: usize },
    CloseBrace { index: usize },
}

#[cfg(not(verus_keep_ghost))]
pub struct PlaceholderOccurrence {
    pub name: String,
    pub hint: Option<String>,
    pub start: usize,
    pub end: usize,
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
    PlaceholderOccurrence,
    PlaceholderScan,
    Token,
    project_occurrences,
    scan_name,
    scan_placeholder,
    skip_whitespace,
};
"""

TWIN_BODY = """\
use vstd::prelude::{verus};

verus! {

const OPEN_BRACE: u8 = b'{';
const CLOSE_BRACE: u8 = b'}';
const COLON: u8 = b':';
const BACKSLASH: u8 = b'\\';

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

pub enum Token {
    Literal(String),
    Placeholder { start: usize, end: usize, name: String, hint: Option<String> },
    OpenBrace { index: usize },
    CloseBrace { index: usize },
}

pub struct PlaceholderOccurrence {
    pub name: String,
    pub hint: Option<String>,
    pub start: usize,
    pub end: usize,
}

pub fn project_occurrences(
    tokens: &[Token],
) -> (result: (Vec<PlaceholderOccurrence>, Vec<String>))
    ensures true,
{
    let mut occurrences: Vec<PlaceholderOccurrence> = Vec::with_capacity(tokens.len());
    let mut distinct: Vec<String> = Vec::new();
    let mut index: usize = 0;
    while index < tokens.len() {
        if let Token::Placeholder { start, end, name, hint } = &tokens[index] {
            if !name_is_recorded(&distinct, name.as_str()) {
                distinct.push(name.clone());
            }
            occurrences.push(PlaceholderOccurrence {
                name: name.clone(),
                hint: hint.clone(),
                start: *start,
                end: *end,
            });
        }
        index += 1;
    }
    (occurrences, distinct)
}

pub fn name_is_recorded(names: &[String], name: &str) -> (result: bool)
    ensures true,
{
    let mut index: usize = 0;
    while index < names.len() {
        if names[index].as_str() == name {
            return true;
        }
        index += 1;
    }
    false
}

}
"""


SHIPPED_PROJECTION = """\
use super::{PlaceholderOccurrence, Token};

pub(crate) fn project_occurrences(
    tokens: &[Token],
) -> (Vec<PlaceholderOccurrence>, Vec<String>) {
    let mut occurrences: Vec<PlaceholderOccurrence> = Vec::with_capacity(tokens.len());
    let mut distinct: Vec<String> = Vec::new();
    let mut index: usize = 0;
    while index < tokens.len() {
        if let Token::Placeholder { start, end, name, hint } = &tokens[index] {
            if !name_is_recorded(&distinct, name.as_str()) {
                distinct.push(name.clone());
            }
            occurrences.push(PlaceholderOccurrence {
                name: name.clone(),
                hint: hint.clone(),
                start: *start,
                end: *end,
            });
        }
        index += 1;
    }
    (occurrences, distinct)
}

fn name_is_recorded(names: &[String], name: &str) -> bool {
    let mut index: usize = 0;
    while index < names.len() {
        if names[index].as_str() == name {
            return true;
        }
        index += 1;
    }
    false
}
"""


def _write_module(path: Path, content: str) -> None:
    """Write `content` to `path`, creating its parent directory."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def _take_override(overrides: dict[str, str | None], key: str, default: str) -> str:
    """Return the named override, removing it from `overrides`."""
    value = overrides.pop(key, None)
    return default if value is None else value


def write_tree(root: Path, **overrides: str | None) -> Path:
    """
    Write a minimal proof tree, returning the kernel path.

    Parameters
    ----------
    root : Path
        Repository root to write the fixture tree under.
    **overrides : str | None
        Optional replacements for `kernel`, `twin`, `projection`, and
        `projection_twin`.

    Returns
    -------
    Path
        Path to the written kernel file.

    Raises
    ------
    TypeError
        Raised when an unsupported override keyword is supplied.
    """
    kernel_path = root / KERNEL
    kernel = SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK
    _write_module(kernel_path, _take_override(overrides, "kernel", kernel))
    _write_module(root / TWIN, _take_override(overrides, "twin", TWIN_BODY))
    _write_module(
        root / PROJECTION,
        _take_override(overrides, "projection", SHIPPED_PROJECTION),
    )
    _write_module(
        root / PROJECTION_TWIN,
        _take_override(overrides, "projection_twin", PROJECTION_TWIN_BODY),
    )
    if overrides:
        msg = f"unexpected write_tree overrides: {sorted(overrides)}"
        raise TypeError(msg)
    (root / PROOF_ROOT).parent.mkdir(parents=True, exist_ok=True)
    write_proof_root(
        root,
        kernel_path,
        '#[path = "{relative}"]\nmod kernel;\n\nfn main() {}\n',
    )
    return kernel_path
