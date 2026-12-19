"""In-process tests for the `check_public_api` command-line entry point.

``test_check_public_api`` drives the gate's behaviour through ``main``. These
tests cover what that leaves: the option resolution, the configuration-error
path, the outcome emission, and the Cyclopts command line itself, all called in
this process so every line is measured on every platform.
"""

import typing as typ
from pathlib import Path
from unittest import mock

import check_public_api
import pytest
from public_api_gate_support import CONFIGURATION, LISTING, RECORDED, build_gate
from public_api_outcome import (
    EXIT_GATE_ERROR,
    EXIT_OK,
    EmptyListing,
    GateOutcome,
    MatchingSurface,
    PublishedComparison,
)
from public_api_surface import PublishedDiff

if typ.TYPE_CHECKING:
    from public_api_cache import CacheEnvironment
    from public_api_invocation import PublicApiInvocation

CONFIG_BODY = 'package = "rstest-bdd"\npublished-version = "0.6.0"\n'
MATCHES = GateOutcome(
    EXIT_OK,
    (
        MatchingSurface(
            package="rstest-bdd",
            recorded_path=Path("surface.api"),
            item_count=1,
            baseline="0.6.0",
            published=PublishedComparison(diff=PublishedDiff((), (), ())),
        ),
    ),
)


def _write_configs(root: Path) -> None:
    """Write an agreeing configuration for every default surface."""
    directory = root / "tools" / "public-api"
    directory.mkdir(parents=True)
    for name in check_public_api.CONFIGURATION_PATHS:
        (directory / name).write_text(CONFIG_BODY, encoding="utf-8")


def test_main_passes_when_the_gate_passes(tmp_path: Path) -> None:
    """A passing gate returns the outcome's status and prints to stdout."""
    _write_configs(tmp_path)
    with mock.patch.object(
        check_public_api,
        "acquire_and_decide_gates",
        return_value=MATCHES,
    ):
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


def test_main_with_an_explicit_config_uses_one_surface(tmp_path: Path) -> None:
    """An explicit `--config` resolves against the root and runs one surface."""
    directory = tmp_path / "tools" / "public-api"
    directory.mkdir(parents=True)
    (directory / "gate.toml").write_text(CONFIG_BODY, encoding="utf-8")
    captured: list[tuple[object, ...]] = []

    def fake_run(invocations: tuple[object, ...], **_: object) -> GateOutcome:
        """Record the invocations and report success."""
        captured.append(tuple(invocations))
        return GateOutcome(EXIT_OK, ())

    options = check_public_api.GateOptions(
        root=tmp_path, config=Path("tools/public-api/gate.toml")
    )
    with mock.patch.object(check_public_api, "record_gates", fake_run):
        status = check_public_api.main(
            check_public_api.GateOptions(
                root=options.root, config=options.config, update=True
            )
        )
    assert status == EXIT_OK, "an explicit config must run"
    assert len(captured[0]) == 1, "one explicit config means one surface"
    with mock.patch.object(check_public_api, "acquire_and_decide_gates", fake_run):
        status = check_public_api.main(options)
    assert status == EXIT_OK, "the check path must run the same explicit config"
    assert len(captured[1]) == 1, "the check path must run one surface"


def test_main_injects_the_captured_environment_into_invocations_and_cache(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The CLI edge captures one environment and passes it to every child path."""
    _write_configs(tmp_path)
    monkeypatch.setenv("PUBLIC_API_TEST_SENTINEL", "captured")
    seen: list[tuple[tuple[PublicApiInvocation, ...], str, CacheEnvironment]] = []

    def fake_run(
        invocations: tuple[PublicApiInvocation, ...],
        *,
        tool_version: str,
        cache: CacheEnvironment,
    ) -> GateOutcome:
        """Record the captured invocations and cache, then report success."""
        seen.append((invocations, tool_version, cache))
        return GateOutcome(EXIT_OK, ())

    with mock.patch.object(check_public_api, "acquire_and_decide_gates", fake_run):
        status = check_public_api.main(check_public_api.GateOptions(root=tmp_path))
    assert status == EXIT_OK, "the check path must succeed"
    invocations, _, cache = seen[0]
    for invocation in invocations:
        assert invocation.environment["PUBLIC_API_TEST_SENTINEL"] == "captured", (
            "each invocation must carry the captured process environment"
        )
    assert cache.environment["PUBLIC_API_TEST_SENTINEL"] == "captured", (
        "the cache environment must be the same captured mapping"
    )


def test_main_emits_messages_to_the_right_stream(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Non-zero outcomes print to stderr, zero to stdout."""
    _write_configs(tmp_path)
    with mock.patch.object(
        check_public_api,
        "acquire_and_decide_gates",
        return_value=GateOutcome(1, (EmptyListing(),)),
    ):
        status = check_public_api.main(check_public_api.GateOptions(root=tmp_path))
    captured = capsys.readouterr()
    assert status == 1, "the outcome status is returned"
    assert "no public items" in captured.err, "a non-zero outcome prints to stderr"
    assert not captured.out, "nothing prints to stdout for a failure"


def test_the_cli_parses_every_documented_option(tmp_path: Path) -> None:
    """The Cyclopts surface resolves to the option object `main` takes."""
    seen: list[check_public_api.GateOptions] = []

    def capture(options: check_public_api.GateOptions) -> int:
        """Record the resolved options and report success."""
        seen.append(options)
        return EXIT_OK

    # Cyclopts turns a successful `main` return into `SystemExit(0)`; the
    # caught code is the gate's status.
    with (
        mock.patch.object(check_public_api, "main", capture),
        pytest.raises(SystemExit) as raised,
    ):
        check_public_api._run_cli([
            "--tool-version",
            "9.9.9",
            "--root",
            str(tmp_path),
            "--config",
            "tools/public-api/gate.toml",
            "--cargo",
            "cargo-next",
            "--toolchain",
            "nightly-x",
            "--timeout",
            "12.5",
            "--update",
        ])
    assert raised.value.code == EXIT_OK, "the CLI must exit with the gate's status"
    (options,) = seen
    assert options.tool_version == "9.9.9", "every option must reach the gate"
    assert options.root == tmp_path, "the root option must reach the gate"
    assert options.config == Path("tools/public-api/gate.toml"), (
        "the config option must reach the gate, to resolve against the root"
    )
    assert options.cargo == "cargo-next", "the cargo option must reach the gate"
    assert options.toolchain == "nightly-x", "the toolchain must reach the gate"
    assert options.timeout == pytest.approx(12.5), (
        "the timeout option must reach the gate"
    )
    assert options.update is True, "the update flag must reach the gate"


def test_the_cli_rejects_an_unknown_flag(capsys: pytest.CaptureFixture[str]) -> None:
    """A usage error is the gate-error status, not the unrecorded status."""
    status = check_public_api._run_cli(["--not-an-option"])
    assert status == EXIT_GATE_ERROR, "a parse failure must be a gate error"
    assert capsys.readouterr().err, "the parse failure must be reported"


def test_the_cli_help_succeeds(capsys: pytest.CaptureFixture[str]) -> None:
    """`--help` prints the options and exits zero.

    Cyclopts answers a help request with `SystemExit(0)` rather than a return
    value, so the exit is what proves the request succeeded.
    """
    with pytest.raises(SystemExit) as raised:
        check_public_api._run_cli(["--help"])
    assert raised.value.code == 0, "--help must exit zero"
    assert "--tool-version" in capsys.readouterr().out, "the options must be listed"


@pytest.mark.parametrize(
    "timeout",
    [float("inf"), float("-inf"), float("nan"), 0.0, -1.0, 86_401.0, 1e9],
    ids=[
        "infinity",
        "negative-infinity",
        "nan",
        "zero",
        "negative",
        "above-maximum",
        "huge-finite",
    ],
)
def test_main_rejects_a_timeout_that_cannot_bound_a_child(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    timeout: float,
) -> None:
    """A non-finite or non-positive bound is a gate error before any child runs."""
    ran: list[object] = []

    def record_run(*_: object, **__: object) -> None:
        """Record that a gate unexpectedly ran."""
        ran.append(True)

    with mock.patch.object(
        check_public_api,
        "acquire_and_decide_gates",
        side_effect=record_run,
    ):
        status = check_public_api.main(
            check_public_api.GateOptions(root=tmp_path, timeout=timeout)
        )
    assert status == EXIT_GATE_ERROR, "an unusable timeout must be a gate error"
    assert not ran, "no gate may run under a timeout that cannot bound it"
    message = capsys.readouterr().err
    assert "positive finite" in message, "the rejected bound must be reported as such"
    assert "86400" in message, "the message must state the supported maximum"


@pytest.mark.parametrize("timeout", ["inf", "nan", "0", "-1", "86401", "1e9"])
def test_the_cli_rejects_an_unusable_timeout(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    timeout: str,
) -> None:
    """The CLI passes the value through and exits with the gate-error status."""
    with pytest.raises(SystemExit) as raised:
        check_public_api._run_cli(["--root", str(tmp_path), "--timeout", timeout])
    assert raised.value.code == EXIT_GATE_ERROR, (
        "an unusable timeout must exit with the gate-error status"
    )
    message = capsys.readouterr().err
    assert "positive finite" in message, (
        "the CLI must report why the timeout was rejected"
    )
    assert "86400" in message, "the CLI must state the supported maximum"


@pytest.mark.parametrize("arguments", [(), ("--update",)], ids=["check", "update"])
def test_an_invalid_configuration_never_runs_cargo_or_records(
    tmp_path: Path, arguments: tuple[str, ...]
) -> None:
    """An invalid version stops both modes before a child or a write."""
    gate = build_gate(tmp_path)
    config = gate.root / CONFIGURATION
    config.write_text(
        config.read_text(encoding="utf-8").replace("0.6.0", "1\u0660.6.0"),
        encoding="utf-8",
    )
    result = gate.run(*arguments)
    assert result.returncode == EXIT_GATE_ERROR, "an invalid version is a gate error"
    assert "explicit release" in result.stderr, "the invalid version must be named"
    assert gate.invocations() == [], "no cargo child may run for an invalid config"
    recorded = (gate.root / RECORDED).read_text(encoding="utf-8")
    assert recorded == LISTING, "an invalid config must not rewrite the recording"
