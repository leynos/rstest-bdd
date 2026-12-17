"""Contract that ``rstest-bdd-harness`` keeps ``cargo_metadata`` opt-in.

The harness moved ``cargo_metadata`` behind its ``test-support`` feature so a
consumer that never runs the harness test suites does not compile it. That is a
quiet regression risk: re-adding it to the default dependency list, or dropping
``dep:cargo_metadata`` from the feature, would restore the whole
``cargo_metadata``/``cargo-platform``/``semver`` chain to every default build
without any visible edit to the harness's own source.

The probe reads the normal-feature graph twice with ``cargo tree`` — once with
default features, once with ``test-support`` — and asserts the pruned packages
are absent in the first and present in the second. It fails honestly rather than
pass vacuously: a probe that silently found nothing with the feature on could
not tell "correctly pruned" from "the query broke", so the positive half is a
required precondition, not just corroboration.

The feature edge itself is also asserted from ``Cargo.toml``, so the case that
turns ``test-support`` into an empty feature fails even if a stale build cache
hides the graph.

Run via ``make test-workflow-contracts``. When the Cargo toolchain is absent the
graph probes skip, but the manifest assertion always runs.
"""

import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - reads this repository's own Cargo graph.
import tomllib
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
HARNESS_MANIFEST = REPO_ROOT / "crates" / "rstest-bdd-harness" / "Cargo.toml"

#: Packages that ride in only through ``cargo_metadata`` and must be pruned.
OPTIONAL_CHAIN = ("cargo_metadata", "cargo-platform", "semver")


def _normal_graph(*features: str) -> str:
    """Return the harness's normal-feature package list for *features*.

    Parameters
    ----------
    *features : str
        Extra features to enable; empty means the default feature set.

    Returns
    -------
    str
        One ``name version`` line per package, from ``cargo tree``.
    """
    command = [
        "cargo",
        "tree",
        "-p",
        "rstest-bdd-harness",
        "-e",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p}",
    ]
    if features:
        command.append(f"--features={','.join(features)}")
    completed = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        command,
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    return completed.stdout


def _packages(graph: str) -> set[str]:
    """Return the set of package names in a ``cargo tree`` listing."""
    return {line.split(" ", 1)[0] for line in graph.splitlines() if line.strip()}


@pytest.mark.skipif(
    shutil.which("cargo") is None,
    reason="cargo is not on PATH; the graph probe needs it",
)
def test_default_graph_omits_the_optional_chain() -> None:
    """A default build of the harness must not compile ``cargo_metadata``."""
    present = _packages(_normal_graph())
    leaked = sorted(name for name in OPTIONAL_CHAIN if name in present)
    assert not leaked, (
        "the default harness graph must not carry the optional chain; "
        f"found {leaked}. Keep `cargo_metadata` optional and behind "
        '`test-support = ["dep:cargo_metadata"]`.'
    )


@pytest.mark.skipif(
    shutil.which("cargo") is None,
    reason="cargo is not on PATH; the graph probe needs it",
)
def test_feature_graph_carries_the_optional_chain() -> None:
    """The positive half: `test-support` must bring the chain in.

    Without this, the negative assertion could pass because the probe is
    broken rather than because the features are pruned.
    """
    present = _packages(_normal_graph("test-support"))
    missing = sorted(name for name in OPTIONAL_CHAIN if name not in present)
    assert not missing, (
        "enabling `test-support` must pull in the optional chain; "
        f"missing {missing} means the probe cannot certify the default-off case."
    )


def test_feature_still_activates_the_optional_dependency() -> None:
    """`test-support` must keep enabling the dependency, not merely exist."""
    manifest = tomllib.loads(HARNESS_MANIFEST.read_text(encoding="utf-8"))
    feature = manifest["features"]["test-support"]
    assert "dep:cargo_metadata" in feature, (
        "`test-support` must list `dep:cargo_metadata`; an empty feature would "
        f"silently drop the opt-in and leave the modules unbuildable. Got {feature!r}."
    )
