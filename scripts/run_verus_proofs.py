#!/usr/bin/env python3
"""Run one registry-driven Verus proof gate through the pinned tool.

The Make targets delegate here so they carry no root list, control list, or
trust-audit list of their own. The gate name selects positive verification,
seeded negative controls, or the trust audit; the trailing arguments are the
pinned prover-tools command assembled by the Makefile. Evidence is written to
a fresh directory beneath ``--run-dir``.

Usage
-----
python scripts/run_verus_proofs.py positive --repo-root . -- $(PROVER_TOOLS)
"""

import dataclasses as dc
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from verus_proof_command import GateRequest
from verus_proof_registry import RegistryError
from verus_proof_runner import (
    RunnerError,
    resolve_prover_tools,
    run_negative,
    run_positive,
    run_trust_audit,
)

type GateName = typ.Literal["positive", "negative", "trust-audit"]

#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="run-verus-proofs", help=__doc__)


@dc.dataclass(frozen=True, slots=True)
class ProofGateOptions:
    """Command-line options shared by every proof gate.

    Attributes
    ----------
    repo_root : pathlib.Path
        Repository root whose registry and proof files are used.
    verus_flag : list[str] | None
        Optional flags appended to each positive ``verus run``.
    run_dir : pathlib.Path | None
        Parent directory for fresh evidence.
    timeout : float
        Timeout in seconds for each child process tree.
    """

    repo_root: typ.Annotated[Path, Parameter(env_var="RSTEST_BDD_REPO_ROOT")] = Path()
    verus_flag: typ.Annotated[
        list[str] | None,
        Parameter(allow_leading_hyphen=True, consume_multiple=False),
    ] = None
    run_dir: Path | None = None
    timeout: float = 900.0


DEFAULT_OPTIONS = ProofGateOptions()


@app.default
def main(
    gate: GateName,
    prover_tools: typ.Annotated[list[str], Parameter(allow_leading_hyphen=True)],
    options: typ.Annotated[ProofGateOptions, Parameter(name="*")] = DEFAULT_OPTIONS,
) -> None:
    """Run the selected proof gate and report attributable failures.

    Parameters
    ----------
    gate : Literal["positive", "negative", "trust-audit"]
        The gate to run across every registered root.
    prover_tools : list[str]
        Structured argv for the pinned prover-tools command, including optional
        leading ``NAME=VALUE`` environment assignments.
    options : ProofGateOptions
        Repository root, optional Verus flags, evidence directory parent and
        per-child timeout.

    Raises
    ------
    SystemExit
        Raised with status 1 when a gate fails, or 2 when the command or
        evidence directory is unusable.
    """
    try:
        command = resolve_prover_tools(prover_tools)
        request = GateRequest(
            root=options.repo_root.resolve(),
            prover_tools=command,
            verus_flags=tuple(options.verus_flag or ()),
            run_dir=options.run_dir,
            timeout=options.timeout,
        )
        match gate:
            case "positive":
                evidence = run_positive(request)
            case "negative":
                evidence = run_negative(request)
            case "trust-audit":
                evidence = run_trust_audit(request)
    except (RegistryError, RunnerError) as error:
        print(f"verus-{gate}: {error}", file=sys.stderr)
        raise SystemExit(1) from error
    print(f"verus-{gate}: evidence in {evidence.directory}")


if __name__ == "__main__":
    app()
