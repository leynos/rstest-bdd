"""Verify that no workflow restates the toolchain ``rust-toolchain.toml`` pins.

Workflows take the toolchain from the file, so moving the pin moves every lane
and no dated nightly is repeated in YAML.

Run with:

    pytest tests/workflow_contracts/pinned_toolchain_test.py
"""

import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the repository's own script text.
import tomllib
import typing as typ

import pytest
import yaml
from workflow_support import ROOT

if typ.TYPE_CHECKING:
    from pathlib import Path

WORKFLOWS = sorted((ROOT / ".github" / "workflows").glob("*.yml"))
# Formatting keeps its own dated nightly, for the reason the Makefile gives, and
# the workflows install exactly that one.
FMT_TOOLCHAIN = re.search(
    r"^FMT_TOOLCHAIN \?= (\S+)", (ROOT / "Makefile").read_text("utf-8"), re.MULTILINE
)
DATED_NIGHTLY = re.compile(r"nightly-\d{4}-\d{2}-\d{2}")
TOOLCHAIN_KEYS = re.compile(r"^\s*(rust-toolchain|RUST_TOOLCHAIN):", re.MULTILINE)
BUILD_WORKFLOWS = ("ci.yml", "coverage-main.yml")
# The MSRV job names an explicit stable on purpose: it is the one lane that
# checks the declared minimum rather than the pin.
MSRV_JOBS = frozenset({"msrv"})
CACHE_KEY_STEPS = frozenset({"Compute cache keys", "Compute publish dry-run cache key"})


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


def test_build_and_coverage_workflows_declare_no_toolchain_key() -> None:
    """The build and coverage lanes leave the toolchain to the pin file."""
    named = [
        path.name
        for path in WORKFLOWS
        if path.name in BUILD_WORKFLOWS
        and TOOLCHAIN_KEYS.search(path.read_text("utf-8"))
    ]
    assert not named, f"toolchain declared in {named}; read rust-toolchain.toml"


def test_no_workflow_names_a_host_qualified_toolchain() -> None:
    """The Windows lanes take the default MSVC host; no string forces one.

    The coverage step on those lanes is the tracked check that the default is
    MSVC, because a GNU host lacks the profiler runtime coverage needs.
    """
    qualified = [
        path.name
        for path in WORKFLOWS
        if "-x86_64-pc-windows" in path.read_text("utf-8")
    ]
    assert not qualified, f"host-qualified toolchain named in {qualified}"


def _setup_rust_toolchain_inputs(workflow: str) -> list[tuple[str, str]]:
    """Return ``(job, step)`` for every setup-rust step that sets ``toolchain``."""
    document = yaml.safe_load((WORKFLOWS[0].parent / workflow).read_text("utf-8"))
    return [
        (job_id, str(step.get("name")))
        for job_id, body in document["jobs"].items()
        if job_id not in MSRV_JOBS
        for step in body.get("steps", [])
        if "setup-rust" in str(step.get("uses", ""))
        and "toolchain" in (step.get("with") or {})
    ]


@pytest.mark.parametrize("workflow", BUILD_WORKFLOWS)
def test_no_setup_rust_step_outside_msrv_sets_a_toolchain(workflow: str) -> None:
    """Every ``setup-rust`` step outside the MSRV job reads the pin file."""
    named = _setup_rust_toolchain_inputs(workflow)
    assert not named, f"{workflow} sets a toolchain input on {named}"


def _cache_key_scripts(workflow: str) -> list[str]:
    """Return the ``run`` script of each cache-key step in ``workflow``."""
    document = yaml.safe_load((WORKFLOWS[0].parent / workflow).read_text("utf-8"))
    return [
        str(step["run"])
        for body in document["jobs"].values()
        for step in body.get("steps", [])
        if step.get("name") in CACHE_KEY_STEPS
    ]


def _derived_toolchain(script: str, workdir: str) -> subprocess.CompletedProcess[str]:
    """Run the script's ``TOOLCHAIN`` derivation in ``workdir`` and print it."""
    lines = script.splitlines()
    start = next(i for i, line in enumerate(lines) if line.startswith("TOOLCHAIN="))
    end = next(i for i in range(start, len(lines)) if lines[i].strip() == "fi")
    body = "\n".join(["set -euo pipefail", *lines[start : end + 1]])
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the script is this repository's own.
        ["bash", "-c", body + '\nprintf "%s" "$TOOLCHAIN"'],  # ruff: ignore[start-process-with-partial-path] - bash is resolved from PATH.
        cwd=workdir,
        capture_output=True,
        text=True,
        check=False,
    )


@pytest.mark.parametrize("workflow", BUILD_WORKFLOWS)
def test_cache_keys_derive_the_channel_from_the_pin_file(workflow: str) -> None:
    """Each cache-key step extracts exactly the channel ``tomllib`` reads."""
    channel = tomllib.loads((ROOT / "rust-toolchain.toml").read_text("utf-8"))[
        "toolchain"
    ]["channel"]
    scripts = _cache_key_scripts(workflow)
    assert scripts, f"{workflow} must compute its cache keys"
    for script in scripts:
        result = _derived_toolchain(script, str(ROOT))
        assert result.returncode == 0, result.stderr
        assert result.stdout == channel, f"derived {result.stdout!r}, not {channel!r}"


@pytest.mark.parametrize("workflow", BUILD_WORKFLOWS)
@pytest.mark.parametrize(
    "contents",
    ["[toolchain]\nchannel = nightly\n", "[toolchain]\n", ""],
    ids=["unquoted", "no-channel", "empty"],
)
def test_cache_keys_fail_on_a_pin_file_without_a_channel(
    workflow: str, contents: str, tmp_path: Path
) -> None:
    """A malformed pin file stops the step rather than yielding an empty key."""
    (tmp_path / "rust-toolchain.toml").write_text(contents, encoding="utf-8")
    for script in _cache_key_scripts(workflow):
        result = _derived_toolchain(script, str(tmp_path))
        assert result.returncode != 0, "an empty channel must fail the step"
