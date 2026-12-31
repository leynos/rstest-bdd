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
  variants, and fields;
* the outline-substitution proof root `verus/outline_substitution/main.rs`
  imports the production kernel, `render_active` carries the verified
  row-width and emits contract, and the kernel's ghost `OutlinePlaceholder`
  twin agrees with the shipped definition in `rstest-bdd-patterns`.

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
from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    brace_depths,
    check_declaration_pair,
    parse_declarations,
)
from verus_outline_bridge import check_outline_bridge

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)


def _kernel_declaration_path(
    structural: str, active: str, declaration: re.Match[str], depths: list[int]
) -> str | None:
    """
    Return the `#[path]` of one kernel module declaration.

    Returns
    -------
    str | None
        The declared path, or `None` when the declaration has none.

    Raises
    ------
    BridgeError
        Raised when the declaration is conditional or not top-level.
    """
    attributes = attached_attributes(
        structural[: declaration.start()], active[: declaration.start()]
    )
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{PROOF_ROOT} imports kernel conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if depths[declaration.start()] != 0:
        msg = f"{PROOF_ROOT} imports kernel inside a nested scope"
        raise BridgeError(msg)
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    return None


def _require_proof_root(proof_root: Path) -> None:
    """
    Check that the proof root file exists.

    Parameters
    ----------
    proof_root : Path
        Candidate proof root.

    Raises
    ------
    BridgeError
        Raised when the proof root file is absent.
    """
    if not proof_root.is_file():
        msg = f"proof root does not exist: {PROOF_ROOT}"
        raise BridgeError(msg)


def _single_kernel_declaration(text: str) -> str:
    """
    Return the declared path of the proof root's one kernel import.

    Parameters
    ----------
    text : str
        Raw proof root source text.

    Returns
    -------
    str
        The path declared by the kernel module's `#[path]` attribute.

    Raises
    ------
    BridgeError
        Raised when the proof root lacks exactly one valid top-level kernel
        declaration or its `#[path]` attribute is absent.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", structural))
    if not matches:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    depths = brace_depths(structural)
    declared_paths = [
        _kernel_declaration_path(structural, active, match, depths) for match in matches
    ]
    if len(matches) > 1:
        msg = f"{PROOF_ROOT} has multiple kernel module declarations"
        raise BridgeError(msg)
    declared_path = declared_paths[0]
    if declared_path is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return declared_path


def proof_module_path(root: Path) -> Path:
    """
    Return the kernel file named by the proof root's `#[path]`.

    The kernel module must be a single top-level, unconditional declaration
    that the proof build resolves, and its `#[path]` attribute must name a
    file. Conditional or scoped kernel imports are rejected because the checker
    cannot tell which declaration the proof build enables.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.
    """
    proof_root = root / PROOF_ROOT
    _require_proof_root(proof_root)
    declared_path = _single_kernel_declaration(proof_root.read_text(encoding="utf-8"))
    return (proof_root.parent / declared_path).resolve()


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

# The exact verified postcondition. Matching the complete body rejects
# tautologies and additional clauses that would weaken the kernel contract.
_EXPECTED_CONTRACT_BODY = re.compile(
    r"\s*result\s*=>\s*ensures\s+crate::spec::kernel_contract\s*\(\s*"
    r"requests@\s*,\s*result\s*\)\s*,?\s*"
)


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


def _first_harness_conflict_attributes(structural: str, active: str) -> list[str]:
    """
    Return the attributes attached to the one `first_harness_conflict` definition.

    Parameters
    ----------
    structural : str
        Comment-free, literal-blanked kernel text, so a function signature in a
        string literal cannot match the declaration search.
    active : str
        Comment-free kernel text with literals kept, used to extract the
        attached attribute blocks.

    Returns
    -------
    list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the function is absent or defined more than once.
    """
    matches = list(re.finditer(r"\bpub\s+fn\s+first_harness_conflict\b", structural))
    if not matches:
        msg = f"{KERNEL_PATH} does not declare first_harness_conflict"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{KERNEL_PATH} defines first_harness_conflict more than once"
        raise BridgeError(msg)
    return attached_attributes(
        structural[: matches[0].start()], active[: matches[0].start()]
    )


def _require_contract_attributes(attributes: list[str]) -> None:
    """
    Check that `first_harness_conflict` carries its contract unconditionally.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the verified contract is absent or the definition is
        conditionally compiled.
    """
    has_contract = any(_is_contract_attribute(attribute) for attribute in attributes)
    if not has_contract:
        msg = (
            f"{KERNEL_PATH} does not attach the verified kernel contract "
            "(verus_spec) to first_harness_conflict"
        )
        raise BridgeError(msg)
    is_conditional = any(
        _is_conditional_attribute(attribute) for attribute in attributes
    )
    if is_conditional:
        msg = (
            f"{KERNEL_PATH} conditionally compiles first_harness_conflict; "
            "the proof contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _require_kernel_contract(text: str) -> None:
    """
    Check that the imported file declares the kernel and its contract.

    The contract must be a `cfg_attr(verus_keep_ghost, verus_spec(..))`
    attribute attached directly to `first_harness_conflict`. An occurrence in a
    comment, on an intervening item, or behind a predicate such as `any()`
    that never enables it is not evidence that Verus checks the
    postcondition. A conditionally compiled definition is refused because the
    proof build cannot tell which definition it verifies.

    Parameters
    ----------
    text : str
        The imported kernel file's text.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    attributes = _first_harness_conflict_attributes(structural, active)
    _require_contract_attributes(attributes)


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
    check_outline_bridge(root)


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
