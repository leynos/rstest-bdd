#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production step-resolution code.

The proof root `verus/step_resolution/main.rs` imports the shipped
`crates/rstest-bdd-patterns/src/score.rs` and
`crates/rstest-bdd-patterns/src/resolution.rs` with `#[path]`. Their contracts
and the `verus!` type twins sit behind `cfg(verus_keep_ghost)`, so ordinary
builds never compile the twins and the two declarations of each type can drift
apart silently. This checker closes that seam mechanically.

It verifies that:

* the proof root's `#[path]` imports name the production files under the
  repository root;
* `cmp_score`, `cmp_rank` and `resolve_candidates` carry their exact verified
  postcondition attributes unconditionally;
* the `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))` declarations of
  `SpecificityScore`, `CandidateResolution` and `CandidateRank` agree on their
  derives, variants, and fields.

Usage
-----
python3 scripts/verus_step_resolution_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge, contracts, and declaration pairs agree.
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
    attached_attributes,
    brace_depths,
    check_declaration_pair,
    parse_declarations,
    strip_comments,
)

PROOF_ROOT = Path("verus/step_resolution/main.rs")
SCORE_PATH = Path("crates/rstest-bdd-patterns/src/score.rs")
RESOLUTION_PATH = Path("crates/rstest-bdd-patterns/src/resolution.rs")

# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `is_resolution_of(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)


def _import_path(active: str, module: str, proof_root: Path) -> str:
    """
    Return the declared path of one proof-root module import.

    Parameters
    ----------
    active : str
        Comment-free proof root text.
    module : str
        Module name the root must import.
    proof_root : Path
        Proof root containing the declaration, for error messages.

    Returns
    -------
    str
        The path declared by the module's `#[path]` attribute.

    Raises
    ------
    BridgeError
        Raised when the declaration is absent, repeated, conditional, nested,
        or lacks a `#[path]` attribute.
    """
    match = _single_module_match(active, module, proof_root)
    attributes = attached_attributes(active[: match.start()])
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{proof_root} imports {module} conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if brace_depths(active)[match.start()] != 0:
        msg = f"{proof_root} imports {module} inside a nested scope"
        raise BridgeError(msg)
    return _path_attribute(attributes, module, proof_root)


def _single_module_match(active: str, module: str, proof_root: Path) -> re.Match[str]:
    """Return the unique `mod <module>;` declaration in comment-free text."""
    matches = list(re.finditer(rf"\bmod\s+{re.escape(module)}\s*;", active))
    if not matches:
        msg = f"{proof_root} does not import a module named {module} by #[path]"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{proof_root} has multiple {module} module declarations"
        raise BridgeError(msg)
    return matches[0]


def _path_attribute(attributes: list[str], module: str, proof_root: Path) -> str:
    """Return the declared `#[path = "..."]` value attached to a module."""
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    msg = f"{proof_root} does not import a module named {module} by #[path]"
    raise BridgeError(msg)


def _require_imported(root: Path, module: str, expected_path: Path) -> Path:
    """
    Return the production file a proof-root module imports.

    Parameters
    ----------
    root : Path
        Repository root.
    module : str
        Module name the proof root imports.
    expected_path : Path
        Production file the module must name.

    Returns
    -------
    Path
        The imported production file.

    Raises
    ------
    BridgeError
        Raised when the proof root is absent, imports another file, or the
        imported file is missing.
    """
    proof_root = root / PROOF_ROOT
    if not proof_root.is_file():
        msg = f"proof root does not exist: {PROOF_ROOT}"
        raise BridgeError(msg)
    active = strip_comments(proof_root.read_text(encoding="utf-8"))
    imported = (proof_root.parent / _import_path(active, module, PROOF_ROOT)).resolve()
    expected = (root / expected_path).resolve()
    if imported != expected:
        msg = f"{PROOF_ROOT} imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def _is_contract(attribute: str, body_pattern: re.Pattern[str]) -> bool:
    """Return whether `attribute` applies the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return match is not None and body_pattern.fullmatch(match.group("body")) is not None


def _find_unique_definition(active: str, path: Path, signature: str) -> re.Match[str]:
    """
    Return the unique definition matching `signature` in comment-free text.

    Parameters
    ----------
    active : str
        Comment-free file contents.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.

    Returns
    -------
    re.Match[str]
        The matched definition.

    Raises
    ------
    BridgeError
        Raised when the definition is missing or repeated.
    """
    matches = list(re.finditer(signature, active))
    if not matches:
        msg = f"{path} does not declare the verified function: {signature}"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{path} defines the verified function more than once: {signature}"
        raise BridgeError(msg)
    return matches[0]


def _check_contract_attributes(
    attributes: list[str],
    path: Path,
    signature: str,
    body_pattern: re.Pattern[str],
) -> None:
    """
    Check that the definition's attributes carry the unconditional contract.

    Parameters
    ----------
    attributes : list[str]
        Attributes attached to the definition.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.
    body_pattern : re.Pattern[str]
        Regular expression matching the required postcondition body.

    Raises
    ------
    BridgeError
        Raised when the contract is absent or altered, or the definition is
        conditionally compiled.
    """
    if not any(_is_contract(attribute, body_pattern) for attribute in attributes):
        msg = f"{path} does not attach the verified contract to {signature}"
        raise BridgeError(msg)
    for attribute in attributes:
        if re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) is None:
            continue
        if _is_contract(attribute, body_pattern):
            continue
        msg = (
            f"{path} conditionally compiles {signature}; the proof "
            "contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def _enclosing_item_attributes(active: str, offset: int) -> list[list[str]]:
    """
    Return the attached attributes of every block enclosing `offset`.

    Parameters
    ----------
    active : str
        Comment-free source text.
    offset : int
        Offset of the verified definition inside `active`.

    Returns
    -------
    list[list[str]]
        Attribute blocks attached to each enclosing item header, outermost
        last. Each entry is the attribute list of one enclosing block.
    """
    depths = brace_depths(active)
    depth = depths[offset] if offset < len(depths) else 0
    enclosing: list[list[str]] = []
    limit = offset
    while depth > 0:
        depth -= 1
        open_index = -1
        for index in range(limit - 1, -1, -1):
            if active[index] == "{" and depths[index] == depth:
                open_index = index
                break
        if open_index < 0:
            break
        line_start = active.rfind("\n", 0, open_index) + 1
        enclosing.append(attached_attributes(active[:line_start]))
        limit = open_index
    return enclosing


def _check_enclosing_guards(
    active: str, offset: int, path: Path, signature: str
) -> None:
    """
    Reject a verified definition inside a conditionally compiled item.

    Parameters
    ----------
    active : str
        Comment-free source text.
    offset : int
        Offset of the verified definition inside `active`.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.

    Raises
    ------
    BridgeError
        Raised when an enclosing item carries a `cfg` or `cfg_attr` guard.
    """
    for attributes in _enclosing_item_attributes(active, offset):
        if any(
            re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
        ):
            msg = (
                f"{path} conditionally compiles enclosing item around {signature}; "
                "the proof contract must attach to an unconditional definition"
            )
            raise BridgeError(msg)


def _require_contract(
    text: str, path: Path, signature: str, body_pattern: re.Pattern[str]
) -> None:
    """
    Check that one definition carries its verified contract unconditionally.

    Parameters
    ----------
    text : str
        File contents.
    path : Path
        File declaring the function, for error messages.
    signature : str
        Regular expression matching the definition's opening.
    body_pattern : re.Pattern[str]
        Regular expression matching the required postcondition body.

    Raises
    ------
    BridgeError
        Raised when the definition is missing or repeated, the contract is
        absent or altered, or the definition is conditionally compiled.
    """
    active = strip_comments(text)
    match = _find_unique_definition(active, path, signature)
    attributes = attached_attributes(active[: match.start()])
    _check_contract_attributes(attributes, path, signature, body_pattern)
    _check_enclosing_guards(active, match.start(), path, signature)


def _require_contracts(score_text: str, resolution_text: str) -> None:
    """
    Check the pattern files declare the verified functions and their contracts.

    Parameters
    ----------
    score_text : str
        Contents of the production `score.rs`.
    resolution_text : str
        Contents of the production `resolution.rs`.
    """
    _require_contract(
        score_text,
        SCORE_PATH,
        r"\bpub\s+fn\s+cmp_score\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+result\s*==\s*"
            r"crate::spec::score_cmp\s*\(\s*\*self\s*,\s*\*other\s*\)\s*,?\s*"
        ),
    )
    _require_contract(
        resolution_text,
        RESOLUTION_PATH,
        r"\bpub\s+fn\s+cmp_rank\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+"
            r"crate::spec::cmp_contract\s*\(\s*\*self\s*,\s*\*other\s*,\s*result\s*\)\s*,?\s*"
        ),
    )
    _require_contract(
        resolution_text,
        RESOLUTION_PATH,
        r"\bpub\s+fn\s+resolve_candidates\b",
        re.compile(
            r"\s*result\s*=>\s*ensures\s+"
            r"crate::spec::is_resolution_of\s*\(\s*rows@\s*,\s*result\s*\)\s*,?\s*"
        ),
    )


def check_step_resolution_bridge(root: Path) -> None:
    """
    Run every step-resolution bridge and declaration check.

    Parameters
    ----------
    root : Path
        Repository root. Failures surface as `BridgeError` from the helpers.
    """
    score_file = _require_imported(root, "score", SCORE_PATH)
    resolution_file = _require_imported(root, "resolution", RESOLUTION_PATH)
    score_text = score_file.read_text(encoding="utf-8")
    resolution_text = resolution_file.read_text(encoding="utf-8")
    _require_contracts(score_text, resolution_text)
    score_declarations: DeclarationSet = parse_declarations(score_text)
    check_declaration_pair(score_declarations, "SpecificityScore")
    resolution_declarations: DeclarationSet = parse_declarations(resolution_text)
    for name in ("CandidateResolution", "CandidateRank"):
        check_declaration_pair(resolution_declarations, name)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-verus-step-resolution-bridge", help=__doc__)


@app.default
def main(
    *,
    repo_root: typ.Annotated[
        Path | None, Parameter(env_var="RSTEST_BDD_REPO_ROOT")
    ] = None,
) -> None:
    """
    Check the step-resolution proof-to-production bridge.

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
        check_step_resolution_bridge(root.resolve())
    except BridgeError as error:
        print(f"verus-step-resolution-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
