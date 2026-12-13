#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production borrow-compatibility kernel.

The proof lane verifies the shipped kernel directly: `verus/harness_borrow/main.rs`
imports the production file with `#[path]`, and the kernel's specifications sit
in `cfg(verus_keep_ghost)` attributes that ordinary builds erase. Two Rust type
declarations are therefore selected by configuration: the Verus-native twin
used by the proof, and the shipped definition. Nothing in Cargo compiles both
at once, so this checker closes the seam mechanically.

It verifies that:

* the proof root's `#[path]` names the production kernel under the repository
  root;
* the kernel declares `first_harness_conflict` and carries the verified
  contract attribute;
* the `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))` declarations of
  `HarnessAccess` and `BorrowConflict` agree on their derives, variants, and
  fields.

Usage
-----
python3 scripts/check_verus_kernel_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge and both declaration pairs agree.
1
    A check failed; each failure is reported on standard error.
"""

import dataclasses as dc
import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)
GATED = "cfg(verus_keep_ghost)"
SHIPPED = "cfg(not(verus_keep_ghost))"


class BridgeError(Exception):
    """A single bridge or declaration mismatch."""


@dc.dataclass(frozen=True, slots=True)
class Declaration:
    """One parsed type declaration: its derives, body, and kind."""

    kind: str
    name: str
    derives: tuple[str, ...]
    body: str


def _skip_line_comment(text: str, index: int) -> int:
    """Return the offset of the newline ending the line comment at `index`."""
    newline = text.find("\n", index)
    return len(text) if newline < 0 else newline


def _comment_step(text: str, index: int, depth: int) -> tuple[int, int, bool]:
    """
    Classify one step of a comment-aware scan.

    Returns
    -------
    tuple[int, int, bool]
        Characters consumed, the new block depth, and whether the character is
        source text to keep.
    """
    pair = text[index : index + 2]
    if depth == 0 and pair == "//":
        return _skip_line_comment(text, index) - index, 0, False
    if pair == "/*":
        return 2, depth + 1, False
    if pair == "*/" and depth > 0:
        return 2, depth - 1, False
    if depth == 0:
        return 1, depth, True
    return 1, depth, False


def _strip_comments(text: str) -> str:
    """Remove line and nested block comments from Rust source."""
    result: list[str] = []
    depth = 0
    index = 0
    while index < len(text):
        consumed, depth, keep = _comment_step(text, index, depth)
        if keep:
            result.append(text[index])
        index += consumed
    return "".join(result)


def proof_module_path(root: Path) -> Path:
    """
    Return the kernel file named by the proof root's `#[path]`.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root or its `mod kernel` declaration is missing.
    """
    proof_root = root / PROOF_ROOT
    if not proof_root.is_file():
        msg = f"proof root does not exist: {PROOF_ROOT}"
        raise BridgeError(msg)
    text = _strip_comments(proof_root.read_text(encoding="utf-8"))
    pattern = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*\n\s*mod\s+kernel\s*;')
    match = pattern.search(text)
    if match is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return (proof_root.parent / match.group(1)).resolve()


def _gated_block(text: str) -> str:
    """Return the body of the kernel's `verus! { .. }` block."""
    start = text.find("verus! {")
    if start < 0:
        msg = "kernel file has no verus! block"
        raise BridgeError(msg)
    depth = 0
    for index in range(start, len(text)):
        match text[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return text[start + len("verus! {") : index]
    msg = "kernel file's verus! block is not closed"
    raise BridgeError(msg)


def _items(text: str, *, gated: bool) -> list[Declaration]:
    """Parse enum and struct declarations from one configuration branch."""
    if gated:
        target = _gated_block(text)
        pattern = re.compile(
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{(?P<body>[^}]*)\}",
            flags=re.DOTALL,
        )
        matches = list(pattern.finditer(target))
    else:
        pattern = re.compile(
            r"#\[cfg\(not\(verus_keep_ghost\)\)\]\s*"
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{(?P<body>[^}]*)\}",
            flags=re.DOTALL,
        )
        matches = list(pattern.finditer(text))
    declarations = []
    for match in matches:
        derives = tuple(
            sorted(
                part.strip()
                for group in re.findall(
                    r"#\[derive\(([^)]*)\)\]", match.group("derives")
                )
                for part in group.split(",")
            )
        )
        body = " ".join(match.group("body").split())
        declarations.append(
            Declaration(match.group("kind"), match.group("name"), derives, body)
        )
    return declarations


def parse_declarations(text: str) -> list[Declaration]:
    """
    Parse the type declarations selected by each configuration branch.

    Parameters
    ----------
    text : str
        Contents of the kernel file.

    Returns
    -------
    list[Declaration]
        The gated declarations followed by the shipped declarations.
    """
    active = _strip_comments(text)
    return _items(active, gated=True) + _items(active, gated=False)


def _declaration(declarations: list[Declaration], start: int, name: str) -> Declaration:
    """Return the named declaration in one half of the parsed list."""
    for declaration in declarations[start:]:
        if declaration.name == name:
            return declaration
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def check_declaration_pair(declarations: list[Declaration], name: str) -> None:
    """
    Compare the gated and shipped declarations of one type.

    Parameters
    ----------
    declarations : list[Declaration]
        Parsed declarations from the kernel file.
    name : str
        Type name to compare.

    Raises
    ------
    BridgeError
        Raised when the two branches disagree.
    """
    half = len(declarations) // 2
    gated = _declaration(declarations[:half], 0, name)
    shipped = _declaration(declarations[half:], 0, name)
    gated_body = gated.body
    shipped_body = shipped.body
    if (gated.kind, gated.derives, gated_body) != (
        shipped.kind,
        shipped.derives,
        shipped_body,
    ):
        msg = (
            f"{name} declarations disagree between {GATED} and {SHIPPED}\n"
            f"  gated:   {gated.kind} derives={gated.derives} body={gated_body}\n"
            f"  shipped: {shipped.kind} derives={shipped.derives} body={shipped_body}"
        )
        raise BridgeError(msg)


def _require_imported_kernel(root: Path) -> Path:
    """
    Return the kernel file the proof root imports, after checking it.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        The imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root imports another file or it is missing.
    """
    imported = proof_module_path(root)
    expected = (root / KERNEL_PATH).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported kernel file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def _require_kernel_contract(text: str) -> None:
    """
    Check that the imported file declares the kernel and its contract.

    The contract must be the `verus_spec` attribute attached to the function;
    an occurrence in a comment elsewhere is not evidence that Verus checks the
    postcondition.

    Parameters
    ----------
    text : str
        The imported kernel file's text.

    Raises
    ------
    BridgeError
        Raised when the function or its attached contract attribute is absent.
    """
    active = _strip_comments(text)
    match = re.search(r"pub\s+fn\s+first_harness_conflict\b", active)
    if match is None:
        msg = f"{KERNEL_PATH} does not declare first_harness_conflict"
        raise BridgeError(msg)
    window_start = max(0, match.start() - 512)
    attribute = active.rfind("#[cfg_attr(", window_start, match.start())
    attached = active[attribute : match.start()] if attribute >= 0 else ""
    if "verus_spec(" not in attached or "kernel_contract" not in attached:
        msg = (
            f"{KERNEL_PATH} does not attach the verified kernel contract "
            "(verus_spec) to first_harness_conflict"
        )
        raise BridgeError(msg)


def check_bridge(root: Path) -> None:
    """
    Run every bridge and declaration check.

    The individual checks report a `BridgeError` through the helpers they
    call.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    imported = _require_imported_kernel(root)
    text = imported.read_text(encoding="utf-8")
    _require_kernel_contract(text)
    declarations = parse_declarations(text)
    for name in ("HarnessAccess", "BorrowConflict"):
        check_declaration_pair(declarations, name)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-verus-kernel-bridge", help=__doc__)


@app.default
def main(
    *,
    repo_root: typ.Annotated[
        Path | None, Parameter(env_var="RSTEST_BDD_REPO_ROOT")
    ] = None,
) -> None:
    """
    Check the proof-to-production bridge.

    Parameters
    ----------
    repo_root : Path | None
        Repository root to check, defaulting to the current directory.

    Raises
    ------
    SystemExit
        Raised with status 1 when a check fails.
    """
    root = Path.cwd() if repo_root is None else repo_root
    try:
        check_bridge(root.resolve())
    except BridgeError as error:
        print(f"verus-kernel-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
