"""In-process tests for the `check_public_api` command-line entry point.

The process-level tests in ``test_check_public_api`` run the script as a child,
so coverage never sees the entry module's lines. These tests call ``main`` in
this process, exercising the option resolution, configuration-error path, and
outcome emission directly.
"""

import typing as typ

import check_public_api
from public_api_outcome import EXIT_GATE_ERROR, EXIT_OK, GateOutcome

if typ.TYPE_CHECKING:
    from pathlib import Path

    import pytest

CONFIG_BODY = 'package = "rstest-bdd"\npublished-version = "0.6.0"\n'


def _write_configs(root: Path) -> None:
    """Write an agreeing configuration for every default surface."""
    directory = root / "tools" / "public-api"
    directory.mkdir(parents=True)
    for name in check_public_api.CONFIGURATION_PATHS:
        (directory / name).write_text(CONFIG_BODY, encoding="utf-8")


def test_main_passes_when_the_gate_passes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A passing gate returns the outcome's status and prints to stdout."""
    _write_configs(tmp_path)
    monkeypatch.setattr(
        check_public_api,
        "run_gates",
        lambda *a, **k: GateOutcome(EXIT_OK, ("public API matches",)),
    )
    status = check_public_api.main(check_public_api.GateOptions(root=tmp_path))
    assert status == EXIT_OK, "a passing gate must return success"


def test_main_reports_a_configuration_error(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A missing configuration returns the gate-error status and prints it."""
    status = check_public_api.main(check_public_api.GateOptions(root=tmp_path))
    assert status == EXIT_GATE_ERROR, "a bad configuration is a gate error"
    assert "gate configuration is missing" in capsys.readouterr().err, (
        "the configuration failure must be printed to stderr"
    )


def test_main_with_an_explicit_config_uses_one_surface(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An explicit `--config` resolves against the root and runs one surface."""
    directory = tmp_path / "tools" / "public-api"
    directory.mkdir(parents=True)
    (directory / "gate.toml").write_text(CONFIG_BODY, encoding="utf-8")
    captured: list[tuple[object, ...]] = []

    def fake_run(invocations: tuple[object, ...], **_: object) -> GateOutcome:
        """Record the invocations and report success."""
        captured.append(tuple(invocations))
        return GateOutcome(EXIT_OK, ("ok",))

    monkeypatch.setattr(check_public_api, "run_gates", fake_run)
    options = check_public_api.GateOptions(
        root=tmp_path, config=typ.cast("Path", "tools/public-api/gate.toml")
    )
    status = check_public_api.main(options)
    assert status == EXIT_OK, "an explicit config must run"
    assert len(captured[0]) == 1, "one explicit config means one surface"


def test_main_emits_messages_to_the_right_stream(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Non-zero outcomes print to stderr, zero to stdout."""
    _write_configs(tmp_path)
    monkeypatch.setattr(
        check_public_api,
        "run_gates",
        lambda *a, **k: GateOutcome(1, ("drift",)),
    )
    status = check_public_api.main(check_public_api.GateOptions(root=tmp_path))
    captured = capsys.readouterr()
    assert status == 1, "the outcome status is returned"
    assert "drift" in captured.err, "a non-zero outcome prints to stderr"
    assert not captured.out, "nothing prints to stdout for a failure"
