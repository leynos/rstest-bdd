#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production step-resolution code.

The proof root imports the shipped `score.rs` and `resolution.rs` files with
`#[path]`. Their contracts and the `verus!` type twins sit behind
`cfg(verus_keep_ghost)`, so ordinary builds never compile the twins and the two
declarations of each type can drift apart silently. This checker closes that
seam mechanically: the proof imports the registered production files, the
verified functions carry their exact contracts unconditionally, and both
configuration-selected declarations agree.

Usage
-----
python3 scripts/verus_step_resolution_bridge.py [--repo-root PATH]
"""

import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from verus_bridge_common import require_imported
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    check_declaration_pair,
    parse_declarations,
)
from verus_step_resolution_contracts import require_contracts

PROOF_ROOT = Path("verus/step_resolution/main.rs")
SCORE_PATH = Path("crates/rstest-bdd-patterns/src/score.rs")
RESOLUTION_PATH = Path("crates/rstest-bdd-patterns/src/resolution.rs")


def check_step_resolution_bridge(
    root: Path,
    *,
    proof_root: Path = PROOF_ROOT,
    score_path: Path = SCORE_PATH,
    resolution_path: Path = RESOLUTION_PATH,
) -> None:
    """
    Run every step-resolution bridge and declaration check.

    Parameters
    ----------
    root : Path
        Repository root. Failures surface as `BridgeError` from the helpers.
    proof_root : Path
        Registered proof root to inspect.
    score_path : Path
        Registered production score module the proof must import.
    resolution_path : Path
        Registered production resolution module the proof must import.
    """
    score_file = require_imported(root, proof_root, "score", score_path)
    resolution_file = require_imported(root, proof_root, "resolution", resolution_path)
    score_text = score_file.read_text(encoding="utf-8")
    resolution_text = resolution_file.read_text(encoding="utf-8")
    require_contracts(score_text, score_path, resolution_text, resolution_path)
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
