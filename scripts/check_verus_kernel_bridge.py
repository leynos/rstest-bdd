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
  contract attribute attached directly to it;
* the top-level `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))`
  declarations of `HarnessAccess` and `BorrowConflict` agree on their derives,
  variants, and fields.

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

import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    check_declaration_pair,
    parse_declarations,
    strip_comments,
)

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)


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
    text = strip_comments(proof_root.read_text(encoding="utf-8"))
    pattern = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*\n\s*mod\s+kernel\s*;')
    match = pattern.search(text)
    if match is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return (proof_root.parent / match.group(1)).resolve()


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


# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `kernel_contract(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)


def _matching_open_bracket(text: str, close_index: int) -> int:
    """Return the index of the `[` matching the `]` at `close_index`, or -1."""
    depth = 0
    for index in range(close_index, -1, -1):
        match text[index]:
            case "]":
                depth += 1
            case "[":
                depth -= 1
                if depth == 0:
                    return index
    return -1


def _attached_attribute(prefix: str) -> str:
    """
    Return the attribute block separated from the following item by whitespace.

    Scanning backwards from `prefix` stops at the first non-whitespace token
    that is not the closing bracket of an attribute, so an attribute on an
    earlier item is never mistaken for one on the item.

    Returns
    -------
    str
        The attribute block, or an empty string when none is directly attached.
    """
    end = len(prefix.rstrip())
    if end == 0 or prefix[end - 1] != "]":
        return ""
    open_bracket = _matching_open_bracket(prefix, end - 1)
    if open_bracket <= 0:
        return ""
    if prefix[open_bracket - 1] != "#":
        return ""
    return prefix[open_bracket - 1 : end]


def _is_contract_attribute(attribute: str) -> bool:
    """Return whether `attribute` applies `verus_spec` under `verus_keep_ghost`."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and "kernel_contract" in match.group("body")


def _require_kernel_contract(text: str) -> None:
    """
    Check that the imported file declares the kernel and its contract.

    The contract must be a `cfg_attr(verus_keep_ghost, verus_spec(..))`
    attribute attached directly to `first_harness_conflict`. An occurrence in a
    comment, on an intervening item, or behind a predicate such as `any()`
    that never enables it is not evidence that Verus checks the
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
    active = strip_comments(text)
    match = re.search(r"\bpub\s+fn\s+first_harness_conflict\b", active)
    if match is None:
        msg = f"{KERNEL_PATH} does not declare first_harness_conflict"
        raise BridgeError(msg)
    attribute = _attached_attribute(active[: match.start()])
    if not _is_contract_attribute(attribute):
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
    declarations: DeclarationSet = parse_declarations(text)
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
