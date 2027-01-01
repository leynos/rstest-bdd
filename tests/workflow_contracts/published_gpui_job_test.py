"""Hold the published-GPUI checks in their own hosted, required job.

The two checks compile a dependency graph no other step shares, so they run in
``published-gpui`` on GitHub-hosted compute, beside the paid ``build-test``
lanes rather than inside them. The contracts keep that arrangement honest: the
job starts as soon as the classifier reports, runs both targets with nothing
that could excuse a failure, and publishes one stable context name whichever
way the classifier decides. A failure in either step fails that context, which
is the one the ruleset requires.

Run with:

    pytest tests/workflow_contracts/published_gpui_job_test.py
"""

import os
import re
import shutil
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the repository's own step script.
import tomllib
import typing as typ

import pytest
from workflow_support import ROOT
from workflow_support import job as _job
from workflow_support import steps as _steps

if typ.TYPE_CHECKING:
    from pathlib import Path

_CHECK = "make check-published-gpui"
_E2E = "make e2e-published-gpui"
_REAL = "published-gpui"
_SHIM = "published-gpui-config-only"
_SETUP_UV = "astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951"


def _run_lines(job_name: str) -> list[str]:
    """Return every ``run`` script of a job, whole, in step order.

    Parameters
    ----------
    job_name : str
        The job in ``ci.yml`` to read.

    Returns
    -------
    list[str]
        The ``run`` scripts of the job's steps.
    """
    return [
        str(step["run"]) for step in _steps(_job("ci.yml", job_name)) if "run" in step
    ]


def _step_running(job_name: str, command: str) -> dict[str, typ.Any]:
    """Return the one step of a job whose whole command is ``command``."""
    found = [
        step
        for step in _steps(_job("ci.yml", job_name))
        if str(step.get("run", "")).strip() == command
    ]
    assert len(found) == 1, f"{job_name} must run {command!r} exactly once: {found}"
    return found[0]


def test_both_checks_leave_the_paid_job() -> None:
    """Keep the paid lane free of the checks that now run hosted."""
    for script in _run_lines("build-test"):
        assert "published-gpui" not in script, (
            f"build-test must not run the published-GPUI targets: {script!r}"
        )


def test_both_checks_run_in_the_hosted_job_with_no_excuse() -> None:
    """Run each target as a step's whole command, unconditioned and untolerated."""
    for command in (_CHECK, _E2E):
        step = _step_running(_REAL, command)
        assert "if" not in step, f"{command!r} must carry no condition"
        assert "continue-on-error" not in step, f"{command!r} must not tolerate failure"
    job = _job("ci.yml", _REAL)
    assert "continue-on-error" not in job, "the job must not tolerate failure"


def test_the_job_is_hosted_and_does_not_wait_for_the_paid_build() -> None:
    """Start in parallel as soon as the classifier allows."""
    job = _job("ci.yml", _REAL)
    assert job["runs-on"] == "ubuntu-24.04", job["runs-on"]
    assert job["needs"] == "changes", (
        "published-gpui may wait for the classifier and for nothing else"
    )


def test_the_job_and_its_shim_split_on_the_classifier() -> None:
    """Publish one name whichever way the classifier decides."""
    real = _job("ci.yml", _REAL)
    shim = _job("ci.yml", _SHIM)
    assert real["name"] == shim["name"] == _REAL, (real["name"], shim["name"])
    real_if = " ".join(str(real["if"]).split())
    shim_if = " ".join(str(shim["if"]).split())
    assert real_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only != 'true' }}"
    ), f"the job must run on the classifier's other side: {real_if}"
    assert shim_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only == 'true' }}"
    ), f"the shim must run on the classifier's side: {shim_if}"
    assert shim["needs"] == "changes", "the shim must wait for the classifier"


def test_the_job_installs_the_pinned_uv_the_staging_step_needs() -> None:
    """Staging resolves the manifest through ``$(PROJECT_PYTHON)``, which needs uv."""
    steps = _steps(_job("ci.yml", _REAL))
    installs = [
        step for step in steps if str(step.get("uses", "")).startswith("astral-sh/")
    ]
    assert len(installs) == 1, (
        f"published-gpui must install uv exactly once: {installs!r}"
    )
    assert installs[0].get("uses") == _SETUP_UV, (
        f"published-gpui must pin setup-uv to {_SETUP_UV!r}"
    )
    inputs = installs[0].get("with")
    assert isinstance(inputs, dict), "Install uv must declare its inputs"
    assert inputs.get("enable-cache") is False, (
        "the published-gpui cache set is the fixture trees only; uv must not cache"
    )
    install_index = next(
        index for index, step in enumerate(steps) if step is installs[0]
    )
    check_index = next(
        index
        for index, step in enumerate(steps)
        if str(step.get("run", "")).strip() == _CHECK
    )
    assert install_index < check_index, (
        "the pinned setup-uv action must precede the staging check, "
        "regardless of step display names"
    )


#: The two pin files the toolchain step reads, relative to the repository root.
_PINS = (
    "rust-toolchain.toml",
    "tests/fixtures/published-gpui-e2e/rust-toolchain.toml",
)
#: The lockfiles the fixture cache key must cover besides the pins.
_LOCKFILES = (
    "tests/fixtures/published-gpui-api/Cargo.lock",
    "tests/fixtures/published-gpui-e2e/Cargo.lock",
    "Cargo.lock",
)
#: The first-party crate sources the staged fixture compiles. A change to this
#: code invalidates the cached fixture build, so the key must hash it too; a
#: stale build otherwise links an old `rstest-bdd-patterns` against new macros.
_SOURCES = (
    "crates/*/src/**",
    "crates/*/Cargo.toml",
)
_FAKE_RUSTUP = """#!/usr/bin/env bash
printf '%s\\n' "$*" >> "$RUSTUP_LOG"
"""


def _step_named(name: str) -> dict[str, typ.Any]:
    """Return the one step of ``published-gpui`` called ``name``."""
    found = [s for s in _steps(_job("ci.yml", _REAL)) if s.get("name") == name]
    assert len(found) == 1, f"published-gpui must have one {name!r} step: {found}"
    return found[0]


def _install_toolchains(workdir: Path, scratch: Path) -> tuple[int, list[str]]:
    """Run the toolchain step's script in ``workdir`` against a recording rustup.

    Parameters
    ----------
    workdir : Path
        The tree holding the pin files, as the checkout would.
    scratch : Path
        A directory for the fake ``rustup`` and its log.

    Returns
    -------
    tuple[int, list[str]]
        The script's exit status and the arguments of each ``rustup`` call.
    """
    bin_dir = scratch / "bin"
    bin_dir.mkdir()
    rustup = bin_dir / "rustup"
    rustup.write_text(_FAKE_RUSTUP, encoding="utf-8")
    rustup.chmod(rustup.stat().st_mode | stat.S_IXUSR)
    log = scratch / "rustup.log"
    log.write_text("", encoding="utf-8")
    script = str(_step_named("Install pinned toolchains")["run"])
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the script is this repository's own.
        ["bash", "-e", "-o", "pipefail", "-c", script],  # ruff: ignore[start-process-with-partial-path] - bash is resolved from PATH.
        cwd=workdir,
        env={
            **os.environ,
            "PATH": f"{bin_dir}:{os.environ['PATH']}",
            "RUSTUP_LOG": str(log),
        },
        capture_output=True,
        text=True,
        check=False,
    )
    return result.returncode, log.read_text(encoding="utf-8").splitlines()


def _pinned_tree(root: Path, *, malformed: str | None = None) -> Path:
    """Copy the real pin files into ``root``, corrupting ``malformed`` if named."""
    for pin in _PINS:
        target = root / pin
        target.parent.mkdir(parents=True, exist_ok=True)
        if pin == malformed:
            target.write_text("[toolchain]\nchannel = nightly\n", encoding="utf-8")
        else:
            shutil.copy(ROOT / pin, target)
    return root


def test_the_toolchain_step_installs_exactly_the_pinned_channels(
    tmp_path: Path,
) -> None:
    """Install each channel ``tomllib`` reads from the two real pin files."""
    status, calls = _install_toolchains(_pinned_tree(tmp_path / "tree"), tmp_path)
    expected = [
        tomllib.loads((ROOT / pin).read_text("utf-8"))["toolchain"]["channel"]
        for pin in _PINS
    ]
    assert status == 0, "the step must succeed on the repository's own pins"
    installed = [
        call.split()[2] for call in calls if call.startswith("toolchain install ")
    ]
    assert installed == expected, f"installed {installed}, pinned {expected}"


@pytest.mark.parametrize("pin", _PINS)
def test_the_toolchain_step_fails_on_a_pin_without_a_channel(
    pin: str, tmp_path: Path
) -> None:
    """A malformed pin stops the step rather than installing an empty channel.

    Parameters
    ----------
    pin : str
        The pin file to corrupt.
    """
    tree = _pinned_tree(tmp_path / "tree", malformed=pin)
    status, calls = _install_toolchains(tree, tmp_path)
    assert status != 0, "a pin with no quoted channel must fail the step"
    empty = [call for call in calls if len(call.split()) < 3]
    assert not empty, f"rustup was asked to install no channel: {empty}"


def test_the_fixture_cache_key_covers_both_pins_and_the_three_lockfiles() -> None:
    """Re-key the cache whenever a pin, lockfile or source input moves."""
    step = _step_named("Restore fixture caches")
    key = str(typ.cast("dict[str, object]", step["with"])["key"])
    call = re.search(r"hashFiles\(([^)]*)\)", key)
    assert call, f"the key must call hashFiles: {key}"
    hashed = set(re.findall(r"'([^']+)'", call.group(1)))
    wanted = set(_PINS) | set(_LOCKFILES) | set(_SOURCES)
    assert wanted <= hashed, (
        f"the key must hash {sorted(wanted)}; it hashes {sorted(hashed)}"
    )
    assert "published-gpui-v3" in key, f"the key needs its schema generation: {key}"
    assert "runner.os" in key, f"the key needs the operating system: {key}"
