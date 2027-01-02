#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production pipe-capture kernel.

The proof root `verus/pipe_capture/main.rs` imports the production kernel with
`#[path]`. The kernel's specification attributes are gated on
`cfg(verus_keep_ghost)` and ordinary builds erase them. This checker keeps the
proof import and the configuration-selected declarations in step mechanically.

It verifies that:

* the proof root's `#[path]` names the production kernel under the repository
  root;
* the kernel defines `retain` and `is_complete` exactly once at top level and
  attaches the exact verified contract to each;
* the `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))` declarations of
  `Terminal`, `Retention`, and `RetentionStep` agree.

Usage
-----
python3 scripts/check_verus_pipe_capture_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The proof root, the contract attributes, and all declaration pairs agree.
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
    brace_depths,
    check_declaration_pair,
    parse_declarations,
    strip_comments,
)

PROOF_ROOT = Path("verus/pipe_capture/main.rs")
KERNEL_PATH = Path("crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs")
DECLARATIONS = ("Terminal", "Retention", "RetentionStep")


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


def _single_kernel_import(proof_root: Path) -> str:
    """
    Return the `#[path]` of the proof root's one top-level kernel import.

    Parameters
    ----------
    proof_root : Path
        Proof root file.

    Returns
    -------
    str
        The path declared by the kernel module's `#[path]` attribute.

    Raises
    ------
    BridgeError
        Raised when the import is missing, multiple, conditional, or nested.
    """
    active = strip_comments(proof_root.read_text(encoding="utf-8"))
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", active))
    if len(matches) != 1:
        msg = f"{PROOF_ROOT} must import exactly one kernel module"
        raise BridgeError(msg)
    if brace_depths(active)[matches[0].start()] != 0:
        msg = f"{PROOF_ROOT} imports kernel inside a nested scope"
        raise BridgeError(msg)
    return _kernel_path_attribute(active[: matches[0].start()])


def _kernel_path_attribute(prefix: str) -> str:
    """
    Return the kernel `#[path]` attribute text immediately before an import.

    Parameters
    ----------
    prefix : str
        Comment-free proof-root text before the `mod kernel;` declaration.

    Returns
    -------
    str
        The declared module path.

    Raises
    ------
    BridgeError
        Raised when the attached attribute is absent or not a `#[path]`.
    """
    attr_start = prefix.rfind("#[")
    attribute = "" if attr_start < 0 else prefix[attr_start:].strip()
    match = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
    if match is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return match.group(1)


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
        The resolved production kernel file.

    Raises
    ------
    BridgeError
        Raised when the import names another file or is absent.
    """
    proof_root = root / PROOF_ROOT
    _require_proof_root(proof_root)
    declared_path = _single_kernel_import(proof_root)
    imported = (proof_root.parent / declared_path).resolve()
    expected = (root / KERNEL_PATH).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    return imported


# The exact verified contracts. Matching the complete body rejects tautologies
# and additional clauses that would weaken the verified specification.
_CONTRACTS = {
    "retain": re.compile(
        r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*verus_spec\s*\(\s*"
        r"result\s*=>\s*requires\s+state\.retained_len\s+as\s+int\s*<=\s*"
        r"limit\s+as\s+int\s*,\s*ensures\s+crate::spec::retain_contract\s*\(.*?\)"
        r"\s*,?\s*\)\s*\)\s*\]",
        flags=re.DOTALL,
    ),
    "is_complete": re.compile(
        r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*verus_spec\s*\(\s*"
        r"result\s*=>\s*ensures\s+result\s*==\s*"
        r"crate::spec::is_complete_model\s*\(\s*end\s*,\s*discarded_excess\s*\)"
        r"\s*,?\s*\)\s*\)\s*\]",
        flags=re.DOTALL,
    ),
}


def _unique_kernel_function(active: str, function: str) -> re.Match[str]:
    """
    Return the one top-level definition of *function* in the kernel.

    Parameters
    ----------
    active : str
        Comment-free kernel source.
    function : str
        Kernel function name to locate.

    Returns
    -------
    re.Match[str]
        The single top-level `pub(crate) fn` definition match.

    Raises
    ------
    BridgeError
        Raised when the definition is missing, duplicated, or nested.
    """
    depths = brace_depths(active)
    matches = [
        match
        for match in re.finditer(rf"\bpub\(crate\)\s+fn\s+{function}\b", active)
        if depths[match.start()] == 0
    ]
    if len(matches) != 1:
        msg = f"{KERNEL_PATH} must define {function} exactly once"
        raise BridgeError(msg)
    return matches[0]


def _attached_contract(active: str, position: int) -> str:
    """
    Return the attribute block immediately before *position*, if any.

    Parameters
    ----------
    active : str
        Comment-free kernel source.
    position : int
        Offset of the item the attribute would attach to.

    Returns
    -------
    str
        The attached attribute text, or an empty string when there is none.
    """
    prefix = active[:position].rstrip()
    attr_start = prefix.rfind("#[")
    return "" if attr_start < 0 else prefix[attr_start:]


def _require_kernel_contracts(text: str) -> None:
    """
    Check the verified contracts attached to the shipped kernel functions.

    Parameters
    ----------
    text : str
        The imported kernel file's text.

    Raises
    ------
    BridgeError
        Raised when either function is missing, duplicated, nested, or lacks
        its exact contract attribute.
    """
    active = strip_comments(text)
    for function, contract in _CONTRACTS.items():
        match = _unique_kernel_function(active, function)
        if not contract.fullmatch(_attached_contract(active, match.start())):
            msg = f"{KERNEL_PATH} does not attach the verified contract to {function}"
            raise BridgeError(msg)


def check_bridge(root: Path) -> None:
    """
    Run every pipe-capture bridge and declaration check.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    imported = _require_imported_kernel(root)
    text = imported.read_text(encoding="utf-8")
    _require_kernel_contracts(text)
    declarations: DeclarationSet = parse_declarations(text)
    for name in DECLARATIONS:
        check_declaration_pair(declarations, name)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-verus-pipe-capture-bridge", help=__doc__)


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
        print(f"verus-pipe-capture-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
