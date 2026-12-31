#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production DocString kernel.

The proof root `verus/docstring_location/main.rs` imports
`crates/rstest-bdd-patterns/src/docstring/kernel.rs` with `#[path]`, so the
functions proved there are the functions the crate ships. This checker closes
that seam mechanically. It verifies that:

* the proof root imports the production kernel unconditionally by `#[path]`;
* each arithmetic function (`clamp_to`, `range_bounds`, `ranges_disjoint`,
  `spliced_len`) carries an unconditional
  `cfg_attr(verus_keep_ghost, verus_spec(..))` contract naming its
  specification; and
* the proof spec module defines those specification functions.

Matching the complete contract body (ignoring whitespace) rejects tautologies
and added clauses that would weaken the proved contract without freezing
formatting.

Usage
-----
python3 scripts/check_docstring_kernel_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge and contracts agree.
1
    A check failed; each failure is reported on standard error.
"""

import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from rust_source_blanking import code_only
from verus_kernel_bridge_declarations import (
    BridgeError,
    attached_attributes,
    brace_depths,
    strip_comments,
)

PROOF_ROOT = Path("verus/docstring_location/main.rs")
KERNEL_PATH = Path("crates/rstest-bdd-patterns/src/docstring/kernel.rs")
SPEC_PATH = Path("verus/docstring_location/spec.rs")

#: Each kernel function, the specification its postcondition names, and the
#: exact verified postcondition body with whitespace removed.
EXPECTED_CONTRACTS: tuple[tuple[str, str, str], ...] = (
    (
        "clamp_to",
        "clamp_nat",
        "result=>ensuresresultasint==crate::spec::clamp_nat(valueasint,limitasint),",
    ),
    (
        "range_bounds",
        "range_end_nat",
        (
            "result=>ensures"
            "result.0asint==crate::spec::clamp_nat(bounds.0asint,source_lenasint),"
            "result.0asint<=result.1asint,"
            "result.1asint<=source_lenasint,"
            "result.1asint==crate::spec::range_end_nat("
            "source_lenasint,bounds.0asint,bounds.1asint,"
            "bounds.2asint,bounds.3asint,),"
        ),
    ),
    (
        "ranges_disjoint",
        "disjoint_spec",
        "result=>ensuresresult==crate::spec::disjoint_spec(pairs@),",
    ),
    (
        "spliced_len",
        "spliced_contract",
        "result=>ensurescrate::spec::spliced_contract(pairs@,source_lenasint,result),",
    ),
)

_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)
_KERNEL_IMPORT = re.compile(r"\bmod\s+kernel\s*;")
_CONDITIONAL_ATTRIBUTE = re.compile(r"#\[\s*cfg(?:_attr)?\s*\(")
_PATH_ATTRIBUTE = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')


def _require(message: str, *, condition: bool) -> None:
    """
    Raise `BridgeError` with `message` when `condition` is false.

    Parameters
    ----------
    message : str
        The diagnostic reported when the requirement does not hold.
    condition : bool
        The requirement that must hold.

    Raises
    ------
    BridgeError
        Raised with `message` when `condition` is false.
    """
    if not condition:
        raise BridgeError(message)


def _kernel_import_match(active: str) -> re.Match[str]:
    """
    Return the one top-level `mod kernel;` declaration in `active`.

    Parameters
    ----------
    active : str
        Comment-stripped proof root text.

    Returns
    -------
    re.Match[str]
        The single kernel module declaration.
    """
    matches = list(_KERNEL_IMPORT.finditer(active))
    _require(
        f"{PROOF_ROOT} does not import a module named kernel by #[path]",
        condition=bool(matches),
    )
    _require(
        f"{PROOF_ROOT} has multiple kernel module declarations",
        condition=len(matches) == 1,
    )
    _require(
        f"{PROOF_ROOT} imports kernel inside a nested scope",
        condition=brace_depths(code_only(active))[matches[0].start()] == 0,
    )
    return matches[0]


def _unconditional_path_attribute(attributes: list[str]) -> Path:
    """
    Return the `#[path]` target of the kernel import's attributes.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached to the kernel module declaration.

    Returns
    -------
    Path
        The relative kernel file path named by the `#[path]` attribute.
    """
    _require(
        f"{PROOF_ROOT} imports kernel conditionally; the proof build "
        "import must be unconditional",
        condition=not any(_CONDITIONAL_ATTRIBUTE.match(a) for a in attributes),
    )
    paths = [
        match.group(1)
        for attribute in attributes
        if (match := _PATH_ATTRIBUTE.fullmatch(attribute)) is not None
    ]
    _require(
        f"{PROOF_ROOT} does not import a module named kernel by #[path]",
        condition=bool(paths),
    )
    return Path(paths[0])


def _declared_kernel_path(root: Path) -> Path:
    """
    Return the kernel file the proof root imports by `#[path]`.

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
    _require(f"proof root does not exist: {PROOF_ROOT}", condition=proof_root.is_file())
    active = strip_comments(proof_root.read_text(encoding="utf-8"))
    declared = _kernel_import_match(active)
    attributes = attached_attributes(active[: declared.start()])
    relative = _unconditional_path_attribute(attributes)
    return (proof_root.parent / relative).resolve()


def _function_attributes(active: str, name: str) -> list[str]:
    """
    Return the attributes attached to the one `pub fn <name>` definition.

    Parameters
    ----------
    active : str
        Comment-free kernel text.
    name : str
        Function name to locate.

    Returns
    -------
    list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the function is absent or defined more than once.
    """
    matches = list(re.finditer(rf"\bpub\s+fn\s+{re.escape(name)}\b", active))
    if not matches:
        msg = f"{KERNEL_PATH} does not declare {name}"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{KERNEL_PATH} defines {name} more than once"
        raise BridgeError(msg)
    # Blank literals before counting braces so a `{` inside a string or
    # character literal does not read as an open scope; `code_only` keeps
    # offsets, so the match start still indexes the depth list.
    depth = brace_depths(code_only(active))[matches[0].start()]
    if depth != 0:
        msg = f"{KERNEL_PATH} defines {name} inside a nested scope"
        raise BridgeError(msg)
    return attached_attributes(active[: matches[0].start()])


def _is_contract_attribute(attribute: str, expected: str) -> bool:
    """Return whether `attribute` applies the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and re.sub(r"\s+", "", match.group("body")) == expected


def _check_contract(active: str, name: str, spec_name: str, expected: str) -> None:
    """
    Check that `name` carries its unconditional verified contract.

    Parameters
    ----------
    active : str
        Comment-free kernel text.
    name : str
        Function name.
    spec_name : str
        Specification function the postcondition must name.
    expected : str
        Exact verified postcondition body with whitespace removed.

    Raises
    ------
    BridgeError
        Raised when the contract is absent, diverges from the proved body, or
        the definition is conditionally compiled.
    """
    attributes = _function_attributes(active, name)
    has_contract = any(
        _is_contract_attribute(attribute, expected) for attribute in attributes
    )
    if not has_contract:
        msg = (
            f"{KERNEL_PATH} does not attach the verified contract "
            f"(verus_spec naming {spec_name}) to {name}"
        )
        raise BridgeError(msg)
    is_conditional = any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute)
        and not _is_contract_attribute(attribute, expected)
        for attribute in attributes
    )
    if is_conditional:
        msg = (
            f"{KERNEL_PATH} conditionally compiles {name}; the proof contract "
            "must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _check_spec(root: Path) -> None:
    """
    Check that the proof spec module defines every expected specification.

    Parameters
    ----------
    root : Path
        Repository root.

    Raises
    ------
    BridgeError
        Raised when the spec module or a specification function is absent.
    """
    spec_file = root / SPEC_PATH
    if not spec_file.is_file():
        msg = f"spec module does not exist: {SPEC_PATH}"
        raise BridgeError(msg)
    active = strip_comments(spec_file.read_text(encoding="utf-8"))
    for _, spec_name, _ in EXPECTED_CONTRACTS:
        if not re.search(rf"\b(?:spec|proof)\s+fn\s+{re.escape(spec_name)}\b", active):
            msg = f"{SPEC_PATH} does not define {spec_name}"
            raise BridgeError(msg)


def check_bridge(root: Path) -> None:
    """
    Run every bridge check.

    Parameters
    ----------
    root : Path
        Repository root.

    Raises
    ------
    BridgeError
        Raised by the individual checks.
    """
    imported = _declared_kernel_path(root)
    expected_path = (root / KERNEL_PATH).resolve()
    if imported != expected_path:
        msg = f"proof root imports {imported}, expected {expected_path}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported kernel file does not exist: {imported}"
        raise BridgeError(msg)
    active = strip_comments(imported.read_text(encoding="utf-8"))
    for name, spec_name, expected_body in EXPECTED_CONTRACTS:
        _check_contract(active, name, spec_name, expected_body)
    _check_spec(root)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-docstring-kernel-bridge", help=__doc__)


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
        print(f"docstring-kernel-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
