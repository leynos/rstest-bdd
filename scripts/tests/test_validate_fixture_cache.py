"""Unit tests for the fixture package-cache validation commands.

``make test`` validates the nine manifests its Nextest children would each
fetch, and hands the children a receipt. These tests pin the two command
modes: ``--validate-all`` must fetch every covered manifest once and write only
complete evidence, and ``--setup-command`` must reuse a matching receipt but
revalidate every other case. The evidence itself is covered by
``test_fixture_cache_receipt.py``; the process boundary and the configured
Nextest command by ``tests/workflow_contracts/fixture_cache_handoff_test.py``.

The tests drive the commands through injected runners and clocks, so no Cargo
runs here and the assertions are about orchestration and reporting rather than
a warm cache on the machine executing the suite.
"""

from pathlib import Path

import pytest
from fixture_cache_receipt import RECEIPT_ENV_VAR
from fixture_cache_receipt_io import write_receipt
from fixture_cache_test_support import (
    RecordingRunner,
    context_for,
    receipt_for,
)
from fixture_lockfile_cargo import cargo_offline_fetch_command
from validate_fixture_cache import main, parse_args, setup_command


def test_a_valid_receipt_skips_the_setup_fetch(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A matching receipt is the only way the setup command skips Cargo."""
    receipt_path = tmp_path / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": cargo_home},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "a reusable receipt must satisfy the setup command"
    assert not runner.calls, "a reusable receipt must not launch Cargo"


def test_no_receipt_revalidates_every_setup_manifest(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A standalone Nextest run keeps its cold-cache guard."""
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 0, "the standalone check must pass on a warm cache"
    assert runner.calls == [manifest], (
        "without a receipt the setup command must run the locked offline fetch"
    )


def test_a_missing_receipt_revalidates_and_explains(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Missing evidence is reported, then the full offline check runs."""
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {
            RECEIPT_ENV_VAR: str(tmp_path / "absent.json"),
            "CARGO_HOME": cargo_home,
        },
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "missing evidence must not skip validation"
    assert "not reused" in capsys.readouterr().err, (
        "the fallback must say why the receipt was not reusable"
    )


def test_a_mismatched_receipt_revalidates(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A receipt recorded for another Cargo home must not be reused."""
    receipt_path = tmp_path / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    other_home = tmp_path / "other-home"
    other_home.mkdir()
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": str(other_home)},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "mismatched evidence must not skip validation"
    assert "Cargo home" in capsys.readouterr().err, (
        "the fallback must name the mismatched input"
    )


@pytest.mark.parametrize("changed", ["manifest", "lockfile"])
def test_a_changed_input_revalidates_through_the_setup_command(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    changed: str,
) -> None:
    """A real edit to the manifest or lockfile invalidates the entry."""
    receipt_path = synthetic_repo.parent / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    edited = synthetic_repo / ("Cargo.toml" if changed == "manifest" else "Cargo.lock")
    edited.write_text(edited.read_text() + "\n# edit\n", encoding="utf-8")
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": cargo_home},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "changed evidence must not skip validation"
    assert changed in capsys.readouterr().err, (
        "the fallback must name the changed input"
    )


@pytest.mark.parametrize("location", ["repository", "ancestor"])
def test_a_changed_cargo_config_revalidates_through_the_setup_command(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    location: str,
) -> None:
    """A configuration edit at either location invalidates the receipt."""
    config = (
        synthetic_repo / ".cargo" / "config.toml"
        if location == "repository"
        else synthetic_repo.parent / ".cargo" / "config.toml"
    )
    config.parent.mkdir()
    config.write_text("[net]\noffline = true\n", encoding="utf-8")
    receipt_path = synthetic_repo.parent / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    config.write_text("[net]\noffline = false\n", encoding="utf-8")
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": cargo_home},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "changed configuration must not skip validation"
    assert "Cargo configuration changed" in capsys.readouterr().err, (
        f"the fallback must name the changed {location} configuration"
    )


def test_a_failing_setup_fetch_is_reported(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A cold cache fails the setup command before any test starts."""
    manifest = synthetic_repo / "Cargo.toml"
    runner = RecordingRunner(frozenset({manifest}))
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 1, "a failed offline fetch must fail the setup command"
    assert "failed to validate" in capsys.readouterr().err, (
        "the failure must name the manifest and keep Cargo's output"
    )


def test_an_unstartable_cargo_fails_the_setup_command(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Cargo that cannot start is a setup failure, not a silent pass."""
    manifest = synthetic_repo / "Cargo.toml"
    runner = RecordingRunner(unstartable=True)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 1, "an unstartable Cargo must fail the run"
    assert "cannot run cargo" in capsys.readouterr().err, (
        "the failure must explain that Cargo could not be launched"
    )


def test_the_offline_fetch_argv_is_locked_and_offline() -> None:
    """The setup command's fetch is the contract's locked, offline fetch."""
    manifest = Path("fixtures/minimal/Cargo.toml")

    assert cargo_offline_fetch_command(manifest) == [
        "cargo",
        "fetch",
        "--locked",
        "--offline",
        "--manifest-path",
        str(manifest),
    ], "fixture cache validation must never fetch unlocked or online"


def test_parse_args_requires_a_receipt() -> None:
    """Validation has nowhere to write its evidence without a path."""
    with pytest.raises(SystemExit):
        parse_args(["--validate-all"])


def test_parse_args_requires_a_manifest() -> None:
    """A setup command must name the manifest it covers."""
    with pytest.raises(SystemExit):
        parse_args(["--setup-command"])


def test_main_routes_validate_all(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """The CLI forwards the receipt and invocation PID to the owner."""
    calls: list[dict[str, object]] = []

    def fake_validate_all(*_args: object, **kwargs: object) -> int:
        """Record the owner call and answer with a sentinel status."""
        calls.append(kwargs)
        return 7

    monkeypatch.setattr("validate_fixture_cache.validate_all", fake_validate_all)
    receipt = tmp_path / "receipt.json"

    status = main([
        "--validate-all",
        "--receipt",
        str(receipt),
        "--invocation-pid",
        "9",
    ])

    assert status == 7, "the owner's status must reach the caller"
    assert calls[0]["invocation_pid"] == 9, (
        "the invocation PID must reach the cleanup watcher"
    )


def test_main_resolves_a_relative_manifest(monkeypatch: pytest.MonkeyPatch) -> None:
    """A setup command resolves its manifest against the repository root."""
    seen: list[Path] = []

    def fake_setup(_context: object, manifest: Path) -> int:
        """Record the manifest and answer success."""
        seen.append(manifest)
        return 0

    monkeypatch.setattr("validate_fixture_cache.setup_command", fake_setup)

    status = main(["--setup-command", "--manifest-path", "Cargo.toml"])

    assert status == 0, "the setup command's status must reach the caller"
    assert seen, "the setup command must run"
    assert seen[0].is_absolute(), (
        "the relative manifest must resolve against the repository root"
    )
    assert seen[0].name == "Cargo.toml", "the resolved manifest must keep its file name"
