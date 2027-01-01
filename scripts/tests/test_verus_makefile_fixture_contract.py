"""Fixture coverage for registry-driven Make checks and proof execution."""

import hashlib
import json
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

import pytest
from verus_makefile_contract_support import (
    MakeInvocation,
    MakeOptions,
    recorded_runs,
    run_make,
)
from verus_proof_fixtures import (
    PROOF_MAIN,
    first_root,
    minimal_registry,
    write_file,
    write_registry,
)

EXPECTED_RUN = (
    "verus",
    "run",
    "--repo-root",
    ".",
    "--z3",
    "pinned",
    "--no-install-missing",
    "--proof-file",
    "verus/demo/main.rs",
)


def _fixture(tmp_path: Path) -> Path:
    """Create a linked minimal proof tree and registry under a fresh root."""
    root = tmp_path / "fixture"
    write_registry(root, minimal_registry(root))
    return root


def _run_check(tmp_path: Path, root: Path) -> MakeInvocation:
    """Invoke the Make linkage target against the fixture repository."""
    return run_make(
        "verus-check",
        tmp_path,
        MakeOptions(make_args=(f"VERUS_REPO_ROOT={root.as_posix()}",)),
    )


def _proof_tree_digest(root: Path) -> str:
    """Return a digest of every file in the fixture's proof tree."""
    digest = hashlib.sha256()
    for path in sorted((root / "verus").rglob("*")):
        if path.is_file():
            digest.update(path.relative_to(root).as_posix().encode())
            digest.update(path.read_bytes())
    return digest.hexdigest()


def _registry_document(root: Path) -> dict[str, object]:
    """Load the fixture's registry JSON document."""
    path = root / "tools/verus/roots.json"
    document = json.loads(path.read_text(encoding="utf-8"))
    assert isinstance(document, dict), document
    return document


def _mutate_missing(root: Path) -> None:
    """Delete a registered proof input while leaving it in the registry."""
    (root / "verus/demo/witnesses.rs").unlink()


def _mutate_duplicate(root: Path) -> None:
    """Duplicate a registered control entry and id."""
    document = _registry_document(root)
    root_entry = first_root(document)
    controls = root_entry["controls"]
    assert isinstance(controls, list), controls
    assert controls, "fixture registry should have a control"
    controls.append(dict(controls[0]))
    write_registry(root, document)


def _mutate_disconnected(root: Path) -> None:
    """Leave a registered proof file unreachable from its proof root."""
    write_file(root, "verus/demo/main.rs", PROOF_MAIN.replace("mod spec;\n", ""))


def _mutate_misrouted(root: Path) -> None:
    """Route a control's diagnostic region to a file it does not import."""
    document = _registry_document(root)
    root_entry = first_root(document)
    controls = root_entry["controls"]
    assert isinstance(controls, list), controls
    assert controls, "fixture registry should have a control"
    control = controls[0]
    assert isinstance(control, dict), control
    control["region"] = "verus/demo/witnesses.rs:1-2"
    write_registry(root, document)


def _mutate_copied_implementation(root: Path) -> None:
    """Redefine a production item inside a proof input."""
    write_file(
        root,
        "verus/demo/spec.rs",
        "pub fn first_harness_conflict(requests: &[u8]) -> bool {\n"
        "    let _ = requests;\n"
        "    true\n"
        "}\n",
    )


@pytest.mark.parametrize(
    ("mutation", "expected"),
    [
        (_mutate_missing, "does not exist"),
        (_mutate_duplicate, "duplicate control id"),
        (_mutate_disconnected, "disconnected proof file"),
        (_mutate_misrouted, "diagnostic region"),
        (_mutate_copied_implementation, "redefines production item"),
    ],
)
def test_fixture_registry_faults_fail_the_make_check(
    tmp_path: Path,
    mutation: cabc.Callable[[Path], None],
    expected: str,
) -> None:
    """Missing, duplicate, disconnected, copied and misrouted entries fail."""
    root = _fixture(tmp_path)
    mutation(root)
    invocation = _run_check(tmp_path, root)

    assert invocation.result.returncode != 0, invocation.result.stdout
    assert expected in invocation.result.stdout, invocation.result.stdout
    assert not invocation.records, "a failed linkage check must not run prover-tools"


def test_fixture_linked_tree_passes_the_make_check(tmp_path: Path) -> None:
    """A complete linked fixture passes before mutation."""
    root = _fixture(tmp_path)
    invocation = _run_check(tmp_path, root)

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert not invocation.records, "linkage check must not invoke prover-tools"


def test_production_only_change_still_runs_the_unchanged_proof(
    tmp_path: Path,
) -> None:
    """Editing only production input runs the registered proof root unchanged."""
    root = _fixture(tmp_path)
    before = _proof_tree_digest(root)
    production = root / "crates/demo/src/kernel.rs"
    production.write_text(
        production.read_text(encoding="utf-8") + "\n// production-only edit\n",
        encoding="utf-8",
    )

    invocation = run_make(
        "verus",
        tmp_path,
        MakeOptions(make_args=(f"VERUS_REPO_ROOT={root.as_posix()}",)),
    )

    assert invocation.result.returncode == 0, invocation.result.stdout
    assert recorded_runs(invocation) == [EXPECTED_RUN], invocation.records
    assert _proof_tree_digest(root) == before, "the proof tree must be unchanged"
    evidence = list((tmp_path / "verus-run").glob("positive-*"))
    assert len(evidence) == 1, evidence
    assert (evidence[0] / "demo/positive.log").is_file(), "missing positive log"
    assert (evidence[0] / "demo/positive-analysis.json").is_file(), (
        "missing positive analysis"
    )
