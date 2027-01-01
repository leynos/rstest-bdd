#!/usr/bin/env python3
"""Run registry-driven bridge and linkage checks for every Verus proof root.

The registry in ``tools/verus/roots.json`` names each root, production source,
contract-check implementation, proof input, witness symbol, and negative
control. This entry point validates that mapping, runs the root-specific bridge
check, and verifies the generic module, import, witness, and control linkage.

Usage
-----
python3 scripts/check_verus_proofs.py [--repo-root PATH]
"""

import sys
import typing as typ
from pathlib import Path

from check_verus_kernel_bridge import check_bridge
from cyclopts import App, Parameter
from verus_kernel_bridge_declarations import BridgeError
from verus_proof_linkage import check_root_linkage
from verus_proof_registry import ProofRoot, RegistryError, VerusRegistry, load_registry
from verus_step_resolution_bridge import check_step_resolution_bridge

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def _check_harness_borrow(root: Path, entry: ProofRoot) -> None:
    """Run the harness-borrow handler with registry-provided paths."""
    if len(entry.production_sources) != 1:
        msg = (
            f"root {entry.id} must register exactly one production source for "
            "the harness_borrow bridge check"
        )
        raise BridgeError(msg)
    check_bridge(
        root,
        proof_root=Path(entry.proof_root),
        kernel_path=Path(entry.production_sources[0]),
    )


def _check_step_resolution(root: Path, entry: ProofRoot) -> None:
    """Run the step-resolution handler with registry-provided paths."""
    sources = {Path(item).name: Path(item) for item in entry.production_sources}
    missing = [name for name in ("score.rs", "resolution.rs") if name not in sources]
    if missing:
        msg = (
            f"root {entry.id} is missing the step-resolution production "
            f"sources: {missing}"
        )
        raise BridgeError(msg)
    check_step_resolution_bridge(
        root,
        proof_root=Path(entry.proof_root),
        score_path=sources["score.rs"],
        resolution_path=sources["resolution.rs"],
    )


BRIDGE_CHECKS: typ.Final[dict[str, cabc.Callable[[Path, ProofRoot], None]]] = {
    "harness_borrow": _check_harness_borrow,
    "step_resolution": _check_step_resolution,
}


def check_proofs(root: Path) -> VerusRegistry:
    """Validate the registry and every registered root's bridge and linkage.

    Parameters
    ----------
    root : pathlib.Path
        Repository root containing the registry and proof trees.

    Returns
    -------
    VerusRegistry
        The validated registry whose roots passed their checks.

    Notes
    -----
    Registry or bridge failures surface as ``RegistryError`` or
    ``BridgeError`` from the helpers.
    """
    registry = load_registry(root)
    for entry in registry.roots:
        check_root_linkage(root, entry)
        BRIDGE_CHECKS[entry.bridge_check](root, entry)
    return registry


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-verus-proofs", help=__doc__)


@app.default
def main(
    *,
    repo_root: typ.Annotated[
        Path | None, Parameter(env_var="RSTEST_BDD_REPO_ROOT")
    ] = None,
) -> None:
    """
    Check every registered Verus proof bridge and linkage constraint.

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
        check_proofs(root.resolve())
    except (RegistryError, BridgeError) as error:
        print(f"verus-proofs: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
