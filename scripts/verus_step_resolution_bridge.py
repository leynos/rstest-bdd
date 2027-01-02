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
from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    brace_depths,
    check_declaration_pair,
    parse_declarations,
)
from verus_step_resolution_contracts import require_contracts

PROOF_ROOT = Path("verus/step_resolution/main.rs")
SCORE_PATH = Path("crates/rstest-bdd-patterns/src/score.rs")
RESOLUTION_PATH = Path("crates/rstest-bdd-patterns/src/resolution.rs")


def _import_path(structural: str, active: str, module: str, proof_root: Path) -> str:
    """
    Return the declared path of one proof-root module import.

    Parameters
    ----------
    structural : str
        Comment-free, literal-blanked proof root text, so a declaration-shaped
        string literal cannot match.
    active : str
        Comment-free proof root text with literals kept, used to read the
        attached attribute text.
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
    match = _single_module_match(structural, module, proof_root)
    attributes = attached_attributes(
        structural[: match.start()], active[: match.start()]
    )
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{proof_root} imports {module} conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if brace_depths(structural)[match.start()] != 0:
        msg = f"{proof_root} imports {module} inside a nested scope"
        raise BridgeError(msg)
    return _path_attribute(attributes, module, proof_root)


def _single_module_match(
    structural: str, module: str, proof_root: Path
) -> re.Match[str]:
    """Return the unique `mod <module>;` declaration in literal-blanked text."""
    matches = list(re.finditer(rf"\bmod\s+{re.escape(module)}\s*;", structural))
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
    text = proof_root.read_text(encoding="utf-8")
    structural = comment_free_code(text)
    active = strip_comments(text)
    imported = (
        proof_root.parent / _import_path(structural, active, module, PROOF_ROOT)
    ).resolve()
    expected = (root / expected_path).resolve()
    if imported != expected:
        msg = f"{PROOF_ROOT} imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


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
    require_contracts(score_text, SCORE_PATH, resolution_text, RESOLUTION_PATH)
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
