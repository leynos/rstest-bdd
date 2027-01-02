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

import dataclasses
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
from verus_kernel_bridges import BRIDGES, KernelBridge

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)


@dataclasses.dataclass(frozen=True, slots=True)
class _DeclarationSource:
    """Proof-root source views used to inspect one kernel declaration.

    Attributes
    ----------
    proof_root : Path
        Repository-relative proof root naming this declaration, for errors.
    structural : str
        Comment-free, literal-blanked source text used for attribute scanning.
    active : str
        Comment-free source text with literals kept, used for attribute text.
    depths : list[int]
        Brace depth at each offset, so a nested declaration is refused.
    """

    proof_root: Path
    structural: str
    active: str
    depths: list[int]


def _kernel_declaration_path(
    source: _DeclarationSource,
    declaration: re.Match[str],
) -> str | None:
    """
    Return the `#[path]` of one kernel module declaration.

    Parameters
    ----------
    source : _DeclarationSource
        Proof-root source views for the declaration.
    declaration : re.Match[str]
        The `mod kernel;` declaration match.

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
        source.structural[: declaration.start()],
        source.active[: declaration.start()],
    )
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{source.proof_root} imports kernel conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if source.depths[declaration.start()] != 0:
        msg = f"{source.proof_root} imports kernel inside a nested scope"
        raise BridgeError(msg)
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    return None


def _single_kernel_declaration(proof_root: Path, text: str) -> str:
    """
    Return the declared path of the proof root's one kernel import.

    Parameters
    ----------
    proof_root : Path
        Repository-relative proof root, for error messages.
    text : str
        Raw proof root source text.

    Returns
    -------
    str
        The `#[path]` value of the single top-level kernel declaration.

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
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    source = _DeclarationSource(
        proof_root=proof_root,
        structural=structural,
        active=active,
        depths=brace_depths(structural),
    )
    declared_paths = [_kernel_declaration_path(source, match) for match in matches]
    if len(matches) > 1:
        msg = f"{proof_root} has multiple kernel module declarations"
        raise BridgeError(msg)
    declared_path = declared_paths[0]
    if declared_path is None:
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return declared_path


def proof_module_path(root: Path, bridge: KernelBridge) -> Path:
    """
    Return the kernel file named by one proof root's `#[path]`.

    The kernel module must be a single top-level, unconditional declaration
    that the proof build resolves, and its `#[path]` attribute must name a
    file.

    Parameters
    ----------
    root : Path
        Repository root.
    bridge : KernelBridge
        The bridge whose proof root is inspected.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root is missing or does not import one kernel.
    """
    proof_root = root / bridge.proof_root
    if not proof_root.is_file():
        msg = f"proof root does not exist: {bridge.proof_root}"
        raise BridgeError(msg)
    declared_path = _single_kernel_declaration(
        Path(bridge.proof_root), proof_root.read_text(encoding="utf-8")
    )
    return (proof_root.parent / declared_path).resolve()


def _require_imported_kernel(root: Path, bridge: KernelBridge) -> Path:
    """
    Return the kernel file the proof root imports, after checking it.

    Returns
    -------
    Path
        Absolute path of the verified kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root imports another file or it is missing.
    """
    imported = proof_module_path(root, bridge)
    expected = (root / bridge.kernel_path).resolve()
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


def _normalize(text: str) -> str:
    """Remove whitespace and redundant commas so bodies compare token-for-token."""
    compact = "".join(text.split())
    compact = re.sub(r",([)\]}])", r"\1", compact)
    return compact.rstrip(",")


def _is_contract_attribute(attribute: str, bridge: KernelBridge) -> bool:
    """Return whether `attribute` applies the bridge's verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    if match is None:
        return False
    body = match.group("body").strip()
    return _normalize(body) == _normalize(bridge.contract_body)


def _is_conditional_attribute(attribute: str, bridge: KernelBridge) -> bool:
    """Return whether `attribute` gates the item without carrying the contract."""
    return re.match(
        r"#\[\s*cfg(?:_attr)?\s*\(", attribute
    ) is not None and not _is_contract_attribute(attribute, bridge)


def _function_attributes(structural: str, active: str, function: str) -> list[str]:
    """
    Return the attributes attached to the one named function definition.

    Parameters
    ----------
    structural : str
        Comment-free, literal-blanked kernel text, so a signature inside a
        string literal cannot match the declaration search.
    active : str
        Comment-free kernel text with literals kept, used for attribute text.
    function : str
        Name of the contracted function.

    Returns
    -------
    list[str]
        Attribute texts attached directly before the definition.

    Raises
    ------
    BridgeError
        Raised when the function is absent or defined more than once.
    """
    matches = list(
        re.finditer(rf"\bpub(?:\(\w+\))?\s+fn\s+{re.escape(function)}\b", structural)
    )
    if not matches:
        msg = f"kernel does not declare {function}"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"kernel defines {function} more than once"
        raise BridgeError(msg)
    return attached_attributes(
        structural[: matches[0].start()], active[: matches[0].start()]
    )


def _require_contract_attributes(
    attributes: list[str], bridge: KernelBridge, function: str
) -> None:
    """
    Check that a function carries its contract unconditionally.

    Raises
    ------
    BridgeError
        Raised when the verified contract is absent or the definition is
        conditionally compiled.
    """
    has_contract = any(
        _is_contract_attribute(attribute, bridge) for attribute in attributes
    )
    if not has_contract:
        msg = (
            f"{bridge.kernel_path} does not attach the verified kernel contract "
            f"(verus_spec) to {function}"
        )
        raise BridgeError(msg)
    is_conditional = any(
        _is_conditional_attribute(attribute, bridge) for attribute in attributes
    )
    if is_conditional:
        msg = (
            f"{bridge.kernel_path} conditionally compiles {function}; "
            "the proof contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _require_kernel_contract(text: str, bridge: KernelBridge) -> None:
    """
    Check that the imported file declares every contracted function.

    Parameters
    ----------
    text : str
        The imported kernel file's text.
    bridge : KernelBridge
        The bridge whose contract is expected.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    for function in bridge.contracted_functions:
        attributes = _function_attributes(structural, active, function)
        _require_contract_attributes(attributes, bridge, function)


def check_bridge_for(root: Path, bridge: KernelBridge) -> None:
    """
    Run every bridge and declaration check for one registered root.

    Parameters
    ----------
    root : Path
        Repository root.
    bridge : KernelBridge
        The registered bridge to check.
    """
    imported = _require_imported_kernel(root, bridge)
    text = imported.read_text(encoding="utf-8")
    _require_kernel_contract(text, bridge)
    declarations: DeclarationSet = parse_declarations(text)
    for name in bridge.declaration_names:
        check_declaration_pair(declarations, name)


def _harness_bridge() -> KernelBridge:
    """Return the harness-borrow bridge used by the historical single check."""
    return BRIDGES[0]


def check_bridge(root: Path) -> None:
    """
    Check the harness-borrow bridge for compatibility with existing callers.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    check_bridge_for(root, _harness_bridge())


def check_all_bridges(root: Path) -> None:
    """
    Check every registered proof root.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    for bridge in BRIDGES:
        check_bridge_for(root, bridge)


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
    Check every proof-to-production bridge.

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
        check_all_bridges(root.resolve())
    except BridgeError as error:
        print(f"verus-kernel-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
