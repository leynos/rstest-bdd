#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production borrow-compatibility kernel.

The proof lane verifies the shipped kernel directly: the proof root imports the
production file with `#[path]`, and the kernel's specifications sit in
`cfg(verus_keep_ghost)` attributes that ordinary builds erase. Two Rust type
declarations are therefore selected by configuration: the Verus-native twin
used by the proof, and the shipped definition. Nothing in Cargo compiles both
at once, so this checker closes the seam mechanically.

It verifies that the proof root imports the production kernel unconditionally,
that `first_harness_conflict` carries the exact verified contract attribute
unconditionally, and that the two configuration-selected declarations of
`HarnessAccess` and `BorrowConflict` agree.

Usage
-----
python3 scripts/check_verus_kernel_bridge.py [--repo-root PATH]
"""

import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from verus_bridge_common import import_path, require_imported
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    attached_attributes,
    check_declaration_pair,
    parse_declarations,
    strip_comments,
)

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)

# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `kernel_contract(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)

# The exact verified postcondition. Matching the complete body rejects
# tautologies and additional clauses that would weaken the kernel contract.
_EXPECTED_CONTRACT_BODY = re.compile(
    r"\s*result\s*=>\s*ensures\s+crate::spec::kernel_contract\s*\(\s*"
    r"requests@\s*,\s*result\s*\)\s*,?\s*"
)


def proof_module_path(root: Path, proof_root: Path = PROOF_ROOT) -> Path:
    """Return the kernel file named by the proof root's single `#[path]`.

    Parameters
    ----------
    root : pathlib.Path
        Repository root.
    proof_root : pathlib.Path
        Proof root whose kernel import is inspected.

    Returns
    -------
    pathlib.Path
        The resolved kernel file named by the ``#[path]`` attribute.

    Raises
    ------
    BridgeError
        Raised when the proof root or its unique import is absent.
    """
    proof_file = root / proof_root
    if not proof_file.is_file():
        msg = f"proof root does not exist: {proof_root}"
        raise BridgeError(msg)
    active = strip_comments(proof_file.read_text(encoding="utf-8"))
    declared_path = import_path(active, "kernel", proof_root)
    return (proof_file.parent / declared_path).resolve()


def _is_contract_attribute(attribute: str) -> bool:
    """Return whether `attribute` applies the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return (
        match is not None
        and _EXPECTED_CONTRACT_BODY.fullmatch(match.group("body")) is not None
    )


def _is_conditional_attribute(attribute: str) -> bool:
    """Return whether `attribute` gates the item on configuration."""
    return re.match(
        r"#\[\s*cfg(?:_attr)?\s*\(", attribute
    ) is not None and not _is_contract_attribute(attribute)


def _first_harness_conflict_attributes(active: str, kernel_path: Path) -> list[str]:
    """Return the attributes attached to the unique function definition."""
    matches = list(re.finditer(r"\bpub\s+fn\s+first_harness_conflict\b", active))
    if not matches:
        msg = f"{kernel_path} does not declare first_harness_conflict"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{kernel_path} defines first_harness_conflict more than once"
        raise BridgeError(msg)
    return attached_attributes(active[: matches[0].start()])


def _require_contract_attributes(attributes: list[str], kernel_path: Path) -> None:
    """Check that `first_harness_conflict` carries its contract unconditionally."""
    has_contract = any(_is_contract_attribute(attribute) for attribute in attributes)
    if not has_contract:
        msg = (
            f"{kernel_path} does not attach the verified kernel contract "
            "(verus_spec) to first_harness_conflict"
        )
        raise BridgeError(msg)
    if any(_is_conditional_attribute(attribute) for attribute in attributes):
        msg = (
            f"{kernel_path} conditionally compiles first_harness_conflict; "
            "the proof contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _require_kernel_contract(text: str, kernel_path: Path) -> None:
    """Check that the imported file declares the kernel and its contract."""
    active = strip_comments(text)
    attributes = _first_harness_conflict_attributes(active, kernel_path)
    _require_contract_attributes(attributes, kernel_path)


def check_bridge(
    root: Path,
    *,
    proof_root: Path = PROOF_ROOT,
    kernel_path: Path = KERNEL_PATH,
) -> None:
    """
    Run every harness-borrow bridge and declaration check.

    Parameters
    ----------
    root : Path
        Repository root.
    proof_root : Path
        Registered proof root to inspect.
    kernel_path : Path
        Registered production kernel the proof root must import.
    """
    imported = require_imported(root, proof_root, "kernel", kernel_path)
    text = imported.read_text(encoding="utf-8")
    _require_kernel_contract(text, kernel_path)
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
