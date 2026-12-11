"""Verify that no workflow restates the toolchain ``rust-toolchain.toml`` pins.

Workflows take the toolchain from the file, so moving the pin moves every lane
and no dated nightly is repeated in YAML.

Run with:

    pytest tests/workflow_contracts/pinned_toolchain_test.py
"""

import re

from workflow_support import ROOT

WORKFLOWS = sorted((ROOT / ".github" / "workflows").glob("*.yml"))
# Formatting keeps its own dated nightly, for the reason the Makefile gives, and
# the workflows install exactly that one.
FMT_TOOLCHAIN = re.search(
    r"^FMT_TOOLCHAIN \?= (\S+)", (ROOT / "Makefile").read_text("utf-8"), re.MULTILINE
)
DATED_NIGHTLY = re.compile(r"nightly-\d{4}-\d{2}-\d{2}")
TOOLCHAIN_KEYS = re.compile(r"^\s*(rust-toolchain|RUST_TOOLCHAIN):", re.MULTILINE)


def test_no_workflow_restates_a_dated_nightly() -> None:
    """No workflow names a dated nightly; they read ``rust-toolchain.toml``."""
    assert FMT_TOOLCHAIN, "the Makefile must name FMT_TOOLCHAIN"
    allowed = {FMT_TOOLCHAIN.group(1)}
    restated = {
        path.name: sorted(found)
        for path in WORKFLOWS
        if (found := set(DATED_NIGHTLY.findall(path.read_text("utf-8"))) - allowed)
    }
    assert not restated, f"workflows restate a nightly date: {restated}"


def test_ci_and_coverage_workflows_declare_no_toolchain() -> None:
    """The build and coverage lanes leave the toolchain to the pin file."""
    named = [
        path.name
        for path in WORKFLOWS
        if path.name in {"ci.yml", "coverage-main.yml"}
        and TOOLCHAIN_KEYS.search(path.read_text("utf-8"))
    ]
    assert not named, f"toolchain declared in {named}; read rust-toolchain.toml"
