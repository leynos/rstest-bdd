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
from verus_kernel_bridge_contracts import (
    FOLD_KERNEL_PATH,
    FOLD_PROOF_ROOT,
    KERNEL_PATH,
    PROOF_ROOT,
    require_fold_contracts,
    require_kernel_contract,
)
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    attached_attributes,
    brace_depths,
    check_declaration_pair,
    parse_declarations,
    strip_comments,
)


def _kernel_declaration_path(
    active: str,
    declaration: re.Match[str],
    depths: list[int],
    proof_root: Path = PROOF_ROOT,
) -> str | None:
    """
    Return the `#[path]` of one kernel module declaration.

    Parameters
    ----------
    active : str
        Comment-free proof root text.
    declaration : re.Match[str]
        The `mod kernel;` declaration being inspected.
    depths : list[int]
        Brace depth at every character of ``active``.
    proof_root : Path
        Repository-relative proof root to name in errors.

    Returns
    -------
    str | None
        The declared path, or `None` when the declaration has none.

    Raises
    ------
    BridgeError
        Raised when the declaration is conditional or not top-level.
    """
    attributes = attached_attributes(active[: declaration.start()])
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{proof_root} imports kernel conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if depths[declaration.start()] != 0:
        msg = f"{proof_root} imports kernel inside a nested scope"
        raise BridgeError(msg)
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    return None


def _require_proof_root(proof_root: Path, display: Path = PROOF_ROOT) -> None:
    """
    Check that the proof root file exists.

    Parameters
    ----------
    proof_root : Path
        Candidate proof root.
    display : Path
        Repository-relative path to name in the error.

    Raises
    ------
    BridgeError
        Raised when the proof root file is absent.
    """
    if not proof_root.is_file():
        msg = f"proof root does not exist: {display}"
        raise BridgeError(msg)


def _single_kernel_declaration(active: str, proof_root: Path = PROOF_ROOT) -> str:
    """
    Return the declared path of the proof root's one kernel import.

    Parameters
    ----------
    active : str
        Comment-free proof root text.
    proof_root : Path
        Repository-relative proof root to name in errors.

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
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", active))
    if not matches:
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    depths = brace_depths(active)
    declared_paths = [
        _kernel_declaration_path(active, match, depths, proof_root) for match in matches
    ]
    if len(matches) > 1:
        msg = f"{proof_root} has multiple kernel module declarations"
        raise BridgeError(msg)
    declared_path = declared_paths[0]
    if declared_path is None:
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return declared_path


def proof_module_path(root: Path, proof_root_rel: Path = PROOF_ROOT) -> Path:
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
    proof_root_rel : Path
        Repository-relative proof root to inspect.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.
    """
    proof_root = root / proof_root_rel
    _require_proof_root(proof_root, proof_root_rel)
    active = strip_comments(proof_root.read_text(encoding="utf-8"))
    declared_path = _single_kernel_declaration(active, proof_root_rel)
    return (proof_root.parent / declared_path).resolve()


def _require_imported_kernel(
    root: Path,
    proof_root_rel: Path = PROOF_ROOT,
    kernel_rel: Path = KERNEL_PATH,
) -> Path:
    """
    Return the kernel file the proof root imports, after checking it.

    Parameters
    ----------
    root : Path
        Repository root.
    proof_root_rel : Path
        Repository-relative proof root to inspect.
    kernel_rel : Path
        Repository-relative production kernel the proof must import.

    Returns
    -------
    Path
        The imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root imports another file or it is missing.
    """
    imported = proof_module_path(root, proof_root_rel)
    expected = (root / kernel_rel).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported kernel file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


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
    require_kernel_contract(text)
    declarations: DeclarationSet = parse_declarations(text)
    for name in ("HarnessAccess", "BorrowConflict"):
        check_declaration_pair(declarations, name)
    fold_kernel = _require_imported_kernel(root, FOLD_PROOF_ROOT, FOLD_KERNEL_PATH)
    require_fold_contracts(fold_kernel.read_text(encoding="utf-8"))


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
