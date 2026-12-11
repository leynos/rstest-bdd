"""Trace the fixture package-cache hand-off across the process boundary.

``make test`` validates the nine manifests its setup scripts cover once, then
runs four Nextest invocations that each inherit those scripts. The contract is
about what those configured commands *do*, so this module executes the exact
argv from ``.config/nextest.toml`` against a recording ``cargo`` stand-in and a
``uv`` stand-in that reaches the real validator. Reading the Makefile or the
configuration alone cannot show that the children skip the repeated fetches or
that a standalone run still performs them.

The two paths under test:

- With the receipt ``make test`` writes, the owner validates every manifest
  once and the four simulated Nextest passes launch no Cargo at all.
- Without a receipt, every setup command runs the same locked, offline fetch
  as before. A failing fetch fails the command before any test starts, and a
  tampered receipt revalidates instead of skipping.

Run via ``make test-workflow-contracts``. The stand-ins are POSIX shell
scripts, so the module is skipped on Windows, where the repository does not
run Nextest (see the CI matrix's ``use-nextest`` note).
"""

import importlib
import json
import os
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the configured setup commands and a stand-in, never foreign input.
import sys
import tomllib
import typing as typ
from pathlib import Path

import pytest
from workflow_support import ROOT, repository_file

if typ.TYPE_CHECKING:
    import types

SCRIPTS_DIR = ROOT / "scripts"
CHECKER = SCRIPTS_DIR / "validate_fixture_cache.py"

#: Mirrors ``validate_fixture_cache.RECEIPT_ENV_VAR`` without importing the
#: module at collection time; the trace asserts the configured commands honour
#: this exact name.
RECEIPT_ENV_VAR = "RSTEST_BDD_FIXTURE_CACHE_RECEIPT"

#: The per-invocation token the receipt records and every setup command checks.
INVOCATION_TAG_ENV_VAR = "RSTEST_BDD_FIXTURE_CACHE_TOKEN"

#: A ``cargo`` stand-in that records every argument vector, newline-separated
#: with NUL-separated parts, and fails only for ``FAKE_CARGO_FAIL_MATCH``.
FAKE_CARGO = """\
#!/usr/bin/env sh
status=0
for argument in "$@"; do
    printf "%s\\0" "$argument" >> "$FAKE_CARGO_LOG"
    if [ -n "$FAKE_CARGO_FAIL_MATCH" ] &&
        [ "$argument" = "$FAKE_CARGO_FAIL_MATCH" ]; then
        printf "error: failed to download a locked package\\n" >&2
        status=101
    fi
done
printf "\\n" >> "$FAKE_CARGO_LOG"
exit "$status"
"""

#: A ``uv`` stand-in that drops the selecting options and runs the interpreter
#: the configured command names. The suite runs under the pinned Python, so the
#: commands reach the real validator without a uv installation in the test.
FAKE_UV = """\
#!/usr/bin/env sh
while [ "$#" -gt 0 ] && [ "$1" != "python" ]; do
    shift
done
if [ "$#" -gt 0 ]; then
    shift
fi
exec "$FAKE_UV_PYTHON" "$@"
"""


def _scripts_module(name: str) -> types.ModuleType:
    """Import *name* from ``scripts/``, following the path change at runtime.

    Returns
    -------
    types.ModuleType
        The imported module.
    """
    if str(SCRIPTS_DIR) not in sys.path:
        sys.path.insert(0, str(SCRIPTS_DIR))
    return importlib.import_module(name)


@pytest.fixture(scope="module")
def setup_commands() -> list[list[str]]:
    """Return the configured setup commands in execution order.

    Nextest runs setup scripts in the order they are defined, not the order a
    rule lists them, so the parsed table's order is the trace's order.

    Returns
    -------
    list[list[str]]
        One argv per declared setup script.
    """
    configuration = tomllib.loads(repository_file(".config", "nextest.toml"))
    scripts = configuration["scripts"]["setup"]
    return [script["command"] for script in scripts.values()]


def expected_fetches() -> list[list[str]]:
    """Return the locked, offline fetch the validator owes each manifest.

    The stand-in is invoked by name, so its shell ``$@`` starts after the
    program name; the expected argv is compared without ``cargo`` itself.

    Returns
    -------
    list[list[str]]
        One locked, offline fetch argv per covered manifest, root first.
    """
    discovery = _scripts_module("fixture_lockfile_discovery")
    cargo = _scripts_module("fixture_lockfile_cargo")
    return [
        cargo.cargo_offline_fetch_command(manifest)[1:]
        for manifest in discovery.discover_prefetched_manifests(ROOT)
    ]


@pytest.fixture
def stand_in_environment(tmp_path: Path) -> dict[str, str]:
    """Return an environment whose ``uv`` and ``cargo`` are recording fakes."""
    if os.name == "nt":
        pytest.skip("the recording stand-ins are POSIX shell scripts")
    bin_directory = tmp_path / "bin"
    bin_directory.mkdir()
    _write_stand_in(bin_directory / "uv", FAKE_UV)
    _write_stand_in(bin_directory / "cargo", FAKE_CARGO)
    cargo_home = tmp_path / "cargo-home"
    cargo_home.mkdir()
    environment = os.environ.copy()
    environment["PATH"] = f"{bin_directory}{os.pathsep}{environment['PATH']}"
    environment["FAKE_UV_PYTHON"] = sys.executable
    environment["FAKE_CARGO_LOG"] = str(tmp_path / "cargo-invocations.log")
    environment["FAKE_CARGO_FAIL_MATCH"] = ""
    environment["CARGO_HOME"] = str(cargo_home)
    environment[RECEIPT_ENV_VAR] = str(tmp_path / "receipt.json")
    environment[INVOCATION_TAG_ENV_VAR] = "trace-invocation-token"
    return environment


def _write_stand_in(path: Path, source: str) -> None:
    """Write an executable shell stand-in at *path*."""
    path.write_text(source, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


def _run(
    argv: list[str], environment: dict[str, str]
) -> subprocess.CompletedProcess[str]:
    """Run one configured command at the repository root.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The command's completed run with captured output.
    """
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - argv comes from the repository's own configuration.
        argv,
        cwd=ROOT,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
        timeout=120,
    )


def _cargo_invocations(environment: dict[str, str]) -> list[list[str]]:
    """Return every Cargo argv the stand-in has recorded so far.

    Returns
    -------
    list[list[str]]
        The recorded argument vectors, in invocation order.
    """
    log = Path(environment["FAKE_CARGO_LOG"])
    if not log.exists():
        return []
    return [
        line.rstrip("\0").split("\0")
        for line in log.read_text(encoding="utf-8").splitlines()
        if line
    ]


def _clear_cargo_log(environment: dict[str, str]) -> None:
    """Remove the recorded invocations before the next phase of a trace."""
    Path(environment["FAKE_CARGO_LOG"]).unlink(missing_ok=True)


def _validate_once(
    environment: dict[str, str], receipt_path: Path
) -> subprocess.CompletedProcess[str]:
    """Run the owner's validation mode against the stand-in Cargo."""
    return _run(
        [
            sys.executable,
            str(CHECKER),
            "--validate-all",
            "--receipt",
            str(receipt_path),
        ],
        environment,
    )


def test_one_validation_serves_four_nextest_setup_passes(
    setup_commands: list[list[str]], stand_in_environment: dict[str, str]
) -> None:
    """The owner fetches once; four passes of nine commands launch no Cargo."""
    receipt_path = Path(stand_in_environment[RECEIPT_ENV_VAR])

    owner = _validate_once(stand_in_environment, receipt_path)
    assert owner.returncode == 0, (
        f"the owner validation must pass on a warm fake cache: {owner.stderr}"
    )
    assert _cargo_invocations(stand_in_environment) == expected_fetches(), (
        "the owner must validate each covered manifest once, root first"
    )
    _clear_cargo_log(stand_in_environment)

    for attempt in range(4):
        for argv in setup_commands:
            result = _run(argv, stand_in_environment)
            assert result.returncode == 0, (
                f"Nextest pass {attempt + 1} setup command {argv} failed: "
                f"{result.stderr}"
            )
    assert _cargo_invocations(stand_in_environment) == [], (
        "the four Nextest passes must reuse the owner's receipt instead of "
        "repeating the nine setup fetches"
    )


def test_standalone_setup_commands_validate_each_manifest_offline(
    setup_commands: list[list[str]], stand_in_environment: dict[str, str]
) -> None:
    """Without a receipt every setup command keeps the cold-cache guard."""
    del stand_in_environment[RECEIPT_ENV_VAR]

    for argv in setup_commands:
        result = _run(argv, stand_in_environment)
        assert result.returncode == 0, f"setup command {argv} failed: {result.stderr}"

    invocations = _cargo_invocations(stand_in_environment)
    assert sorted(invocations) == sorted(expected_fetches()), (
        "a standalone run must validate every covered manifest, one fetch each; "
        "the setup scripts run in configuration order, not discovery order"
    )
    for invocation in invocations:
        assert invocation[:3] == ["fetch", "--locked", "--offline"], (
            f"a test-time fetch must stay locked and offline, got {invocation}"
        )


def test_a_missing_dependency_fails_the_setup_command(
    setup_commands: list[list[str]], stand_in_environment: dict[str, str]
) -> None:
    """A cold cache stops the run at setup, naming the failing manifest."""
    del stand_in_environment[RECEIPT_ENV_VAR]
    expected = expected_fetches()
    failing_manifest = expected[1][-1]
    relative_manifest = Path(failing_manifest).relative_to(ROOT).as_posix()
    stand_in_environment["FAKE_CARGO_FAIL_MATCH"] = failing_manifest
    failing_command = next(
        argv for argv in setup_commands if argv[-1] == relative_manifest
    )

    result = _run(failing_command, stand_in_environment)

    assert result.returncode != 0, "a failed fetch must fail the setup command"
    assert "failed to validate fixture package cache" in result.stderr, (
        "the failure must name the validation, not masquerade as a test failure"
    )
    assert _cargo_invocations(stand_in_environment) == [expected[1]], (
        "the failing command must have launched the manifest's offline fetch"
    )


@pytest.mark.parametrize(
    "tamper",
    [
        "cargo_home",
        "manifest_digest",
        "lockfile_digest",
        "manifest_set",
        "invocation_token",
    ],
)
def test_mismatched_evidence_revalidates_instead_of_skipping(
    setup_commands: list[list[str]],
    stand_in_environment: dict[str, str],
    tamper: str,
    tmp_path: Path,
) -> None:
    """Every changed input invalidates the receipt and revalidates offline."""
    receipt_path = Path(stand_in_environment[RECEIPT_ENV_VAR])
    owner = _validate_once(stand_in_environment, receipt_path)
    assert owner.returncode == 0, f"the owner validation must pass: {owner.stderr}"
    _clear_cargo_log(stand_in_environment)
    _apply_tamper(tamper, receipt_path, stand_in_environment, tmp_path)

    result = _run(setup_commands[0], stand_in_environment)

    assert result.returncode == 0, (
        f"a mismatched receipt must revalidate, not fail: {result.stderr}"
    )
    assert "not reused" in result.stderr, (
        "the fallback must say that the evidence was not reusable"
    )
    assert _cargo_invocations(stand_in_environment) == [expected_fetches()[0]], (
        "a mismatched receipt must run the requested manifest's offline fetch"
    )


def _apply_tamper(
    tamper: str,
    receipt_path: Path,
    environment: dict[str, str],
    tmp_path: Path,
) -> None:
    """Make one recorded input disagree with the current environment."""
    if tamper == "cargo_home":
        other_home = tmp_path / "other-cargo-home"
        other_home.mkdir()
        environment["CARGO_HOME"] = str(other_home)
        return
    if tamper == "invocation_token":
        environment[INVOCATION_TAG_ENV_VAR] = "another-invocation"
        return
    document = json.loads(receipt_path.read_text(encoding="utf-8"))
    match tamper:
        case "manifest_digest":
            document["manifests"][0]["manifest_sha256"] = "0" * 64
        case "lockfile_digest":
            document["manifests"][0]["lockfile_sha256"] = "0" * 64
        case _:
            document["manifests"].pop(0)
    receipt_path.write_text(json.dumps(document), encoding="utf-8")
