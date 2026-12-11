"""Verify that every workflow names the toolchain ``rust-toolchain.toml`` pins.

The expectations are derived from the file, and the values compared are read
out of the workflows, so moving the pin without moving a lane fails here.

Run with:

    pytest tests/workflow_contracts/pinned_toolchain_test.py
"""

import tomllib

import yaml
from workflow_support import ROOT
from workflow_support import (
    job as _job,
)

PINNED_CHANNEL = tomllib.loads(
    (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8")
)["toolchain"]["channel"]
WINDOWS_TOOLCHAIN = f"{PINNED_CHANNEL}-x86_64-pc-windows-msvc"


def test_every_workflow_toolchain_follows_rust_toolchain_toml() -> None:
    """Every toolchain a workflow names comes from ``rust-toolchain.toml``.

    The expectations are derived from the file, and the values compared are read
    out of the workflows, so moving the pin without moving a lane fails here.
    """
    strategy = _job("ci.yml", "build-test").get("strategy")
    assert isinstance(strategy, dict), "ci.yml:build-test must declare strategy"
    matrix = strategy.get("matrix")
    assert isinstance(matrix, dict), "ci.yml:build-test must declare a matrix"
    include = matrix.get("include")
    assert isinstance(include, list), "ci.yml:build-test matrix must declare include"
    in_ci = {row["rust-toolchain"] for row in include if isinstance(row, dict)}
    assert in_ci == {PINNED_CHANNEL, WINDOWS_TOOLCHAIN}, (
        f"ci.yml:build-test names {sorted(in_ci)}; rust-toolchain.toml pins "
        f"{PINNED_CHANNEL}"
    )
    coverage = yaml.safe_load(
        (ROOT / ".github" / "workflows" / "coverage-main.yml").read_text(
            encoding="utf-8"
        )
    )
    assert isinstance(coverage, dict), "coverage-main.yml must parse to a mapping"
    jobs = coverage.get("jobs")
    assert isinstance(jobs, dict), "coverage-main.yml must declare jobs"
    named = {
        job["env"]["RUST_TOOLCHAIN"]
        for job in jobs.values()
        if isinstance(job, dict)
        and isinstance(job.get("env"), dict)
        and "RUST_TOOLCHAIN" in job["env"]
    }
    assert named, "coverage-main.yml must name its toolchain through RUST_TOOLCHAIN"
    assert named <= {PINNED_CHANNEL, WINDOWS_TOOLCHAIN}, (
        f"coverage-main.yml names {sorted(named)}; rust-toolchain.toml pins "
        f"{PINNED_CHANNEL}"
    )
