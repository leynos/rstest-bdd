"""Cross-platform unit tests for the gate's subprocess boundary.

`_run` sets the registry/colour environment and translates a non-zero exit or a
start failure into `CommandError`. The shell stand-in tests cover this only on
POSIX, so these tests patch `subprocess.run` and exercise the same branches on
every host, which the Windows coverage measurement needs.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - patches run_bounded to unit-test the boundary.
import typing as typ
from unittest import mock

import public_api_commands
import pytest
from public_api_bounded import TreeSurvivedError
from public_api_commands import CommandError, run_listing
from public_api_configuration import GateConfiguration
from public_api_invocation import PublicApiInvocation

if typ.TYPE_CHECKING:
    from pathlib import Path


def _invocation(
    tmp_path: Path, *, environment: dict[str, str] | None = None
) -> PublicApiInvocation:
    """Build an invocation rooted at *tmp_path* with the given environment."""
    return PublicApiInvocation(
        root=tmp_path,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd", published_version="0.6.0"
        ),
        environment=environment if environment is not None else {},
    )


def _completed(returncode: int, stdout: str = "", stderr: str = "") -> object:
    """Return a CompletedProcess the mocked subprocess.run will hand back."""
    return subprocess.CompletedProcess(
        args=("cargo",), returncode=returncode, stdout=stdout, stderr=stderr
    )


def _patch_run_bounded(fake: object) -> mock._patch:
    """Patch the module's bounded-run seam with *fake*."""
    return mock.patch.object(public_api_commands, "run_bounded", fake)


def _raise_interrupt() -> typ.NoReturn:
    """Raise the interrupt the cleanup fake simulates."""
    raise KeyboardInterrupt


def test_run_sets_the_registry_and_colour_environment(tmp_path: Path) -> None:
    """The child sees CARGO_NET_OFFLINE=false and CARGO_TERM_COLOR=never."""
    seen: dict[str, object] = {}

    def fake(*_: object, **kwargs: object) -> object:
        """Capture the environment and report success."""
        seen["env"] = kwargs["env"]
        return _completed(0, stdout="listing\n")

    with _patch_run_bounded(fake):
        output = run_listing(_invocation(tmp_path))
    assert output == "listing\n", "stdout is returned"
    env = typ.cast("dict[str, str]", seen["env"])
    assert env["CARGO_NET_OFFLINE"] == "false", "the gate enables registry access"
    assert env["CARGO_TERM_COLOR"] == "never", "the gate disables colour"


def test_run_uses_the_injected_environment_not_the_ambient_one(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Only the invocation's environment and the gate overrides reach the child."""
    monkeypatch.setenv("PUBLIC_API_AMBIENT_ONLY", "from-process")
    seen: dict[str, object] = {}

    def fake(*_: object, **kwargs: object) -> object:
        """Capture the child environment and report success."""
        seen["env"] = kwargs["env"]
        return _completed(0, stdout="listing\n")

    invocation = _invocation(
        tmp_path, environment={"PUBLIC_API_INJECTED": "from-caller"}
    )
    with _patch_run_bounded(fake):
        output = run_listing(invocation)
    assert output == "listing\n", "stdout is returned"
    env = typ.cast("dict[str, str]", seen["env"])
    assert env["PUBLIC_API_INJECTED"] == "from-caller", (
        "the injected environment must reach the child"
    )
    assert env["CARGO_NET_OFFLINE"] == "false", "the gate override must apply"
    assert "PUBLIC_API_AMBIENT_ONLY" not in env, (
        "the ambient process environment must not be copied into the child"
    )


def test_run_raises_on_a_non_zero_exit(tmp_path: Path) -> None:
    """A non-zero exit becomes CommandError carrying status and stderr."""

    def fake(*_: object, **__: object) -> object:
        """Return a failed CompletedProcess."""
        return _completed(7, stderr="bad")

    with _patch_run_bounded(fake), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.returncode == 7, "the exit status is preserved"
    assert raised.value.outcome == "failed with exit 7", (
        "the outcome must name the exit status"
    )
    assert "bad" in raised.value.stderr, "the stderr is preserved"


def test_run_raises_on_a_start_failure(tmp_path: Path) -> None:
    """An OSError from the spawn becomes CommandError with no status."""

    def boom(*_: object, **__: object) -> object:
        """Simulate a missing or unexecutable command."""
        message = "no such file"
        raise FileNotFoundError(message)

    with _patch_run_bounded(boom), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.returncode is None, "a start failure has no status"
    assert raised.value.outcome == "could not be started", (
        "the outcome must name the start failure"
    )
    assert "could not be started" in str(raised.value), "the message says so"


def test_run_maps_a_timeout_to_the_gate_error(tmp_path: Path) -> None:
    """A bounded-run timeout becomes CommandError named by the bound."""

    def slow(*_: object, **__: object) -> object:
        """Simulate a child that outlived the bound."""
        raise subprocess.TimeoutExpired(["cargo"], 900)

    with _patch_run_bounded(slow), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.returncode is None, "a timeout has no exit status"
    assert raised.value.outcome == "timed out", "the outcome names the timeout"
    assert "timed out" in raised.value.stderr, "the message names the timeout"
    assert "terminated" in raised.value.stderr, "it says the tree was ended"


def test_run_maps_a_survived_tree_to_the_gate_error(tmp_path: Path) -> None:
    """A tree that outlived SIGKILL becomes CommandError, not a bare raise."""

    def stuck(*_: object, **__: object) -> object:
        """Simulate a child whose tree could not be confirmed gone."""
        message = "process group 42 still has a member after SIGKILL"
        raise TreeSurvivedError(message)

    with _patch_run_bounded(stuck), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.returncode is None, "a survived tree has no exit status"
    assert raised.value.outcome == "cleanup could not be confirmed", (
        "the outcome must name unconfirmed cleanup rather than a timeout"
    )
    assert "cleanup could not be confirmed" in raised.value.stderr, (
        "the message must say cleanup was not confirmed"
    )
    assert "process group 42" in raised.value.stderr, "the cleanup detail is preserved"


def test_run_reports_unconfirmed_cleanup_after_an_interrupt(tmp_path: Path) -> None:
    """A cleanup failure after an interrupt must not claim a timeout."""

    def interrupted(*_: object, **__: object) -> object:
        """Simulate cleanup failing while handling a KeyboardInterrupt."""
        try:
            _raise_interrupt()
        except KeyboardInterrupt as interrupt:
            message = "process group 42 still has a member after SIGKILL"
            raise TreeSurvivedError(message) from interrupt

    with _patch_run_bounded(interrupted), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.outcome == "cleanup could not be confirmed", (
        "interrupted cleanup must be reported as unconfirmed cleanup"
    )
    assert "timed out" not in raised.value.stderr, (
        "an interrupted cleanup failure is not a timeout"
    )


def test_run_reports_unconfirmed_cleanup_for_a_stalled_reader(
    tmp_path: Path,
) -> None:
    """A Windows pipe reader outliving the tree is a cleanup failure."""

    def stalled(*_: object, **__: object) -> object:
        """Simulate a pipe reader still draining after the tree ended."""
        message = "the stderr_thread did not finish after the process tree ended"
        raise TreeSurvivedError(message)

    with _patch_run_bounded(stalled), pytest.raises(CommandError) as raised:
        run_listing(_invocation(tmp_path))
    assert raised.value.outcome == "cleanup could not be confirmed", (
        "a stalled reader must be reported as unconfirmed cleanup"
    )
    assert "stderr_thread" in raised.value.stderr, "the reader must be named"
    assert "timed out" not in raised.value.stderr, (
        "a stalled pipe reader is not a timeout"
    )
