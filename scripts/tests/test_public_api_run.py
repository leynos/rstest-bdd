"""Cross-platform unit tests for the gate's subprocess boundary.

`_run` sets the registry/colour environment and translates a non-zero exit or a
start failure into `CommandError`. The shell stand-in tests cover this only on
POSIX, so these tests patch `subprocess.run` and exercise the same branches on
every host, which the Windows coverage measurement needs.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - patches subprocess.run to unit-test the boundary.
import typing as typ
from unittest import mock

import pytest
from public_api_commands import (
    CommandError,
    GateConfiguration,
    PublicApiInvocation,
    current_listing,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def _invocation(tmp_path: Path) -> PublicApiInvocation:
    """Build an invocation rooted at *tmp_path*."""
    return PublicApiInvocation(
        root=tmp_path,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd", published_version="0.6.0"
        ),
    )


def _completed(returncode: int, stdout: str = "", stderr: str = "") -> object:
    """Return a CompletedProcess the mocked subprocess.run will hand back."""
    return subprocess.CompletedProcess(
        args=("cargo",), returncode=returncode, stdout=stdout, stderr=stderr
    )


def test_run_sets_the_registry_and_colour_environment(tmp_path: Path) -> None:
    """The child sees CARGO_NET_OFFLINE=false and CARGO_TERM_COLOR=never."""
    seen: dict[str, object] = {}

    def fake(*_: object, **kwargs: object) -> object:
        """Capture the environment and report success."""
        seen["env"] = kwargs["env"]
        return _completed(0, stdout="listing\n")

    with mock.patch.object(subprocess, "run", fake):
        output = current_listing(_invocation(tmp_path))
    assert output == "listing\n", "stdout is returned"
    env = typ.cast("dict[str, str]", seen["env"])
    assert env["CARGO_NET_OFFLINE"] == "false", "the gate enables registry access"
    assert env["CARGO_TERM_COLOR"] == "never", "the gate disables colour"


def test_run_raises_on_a_non_zero_exit(tmp_path: Path) -> None:
    """A non-zero exit becomes CommandError carrying status and stderr."""

    def fake(*_: object, **__: object) -> object:
        """Return a failed CompletedProcess."""
        return _completed(7, stderr="bad")

    with (
        mock.patch.object(subprocess, "run", fake),
        pytest.raises(CommandError) as raised,
    ):
        current_listing(_invocation(tmp_path))
    assert raised.value.returncode == 7, "the exit status is preserved"
    assert "bad" in raised.value.stderr, "the stderr is preserved"


def test_run_raises_on_a_start_failure(tmp_path: Path) -> None:
    """An OSError from the spawn becomes CommandError with no status."""

    def boom(*_: object, **__: object) -> object:
        """Simulate a missing or unexecutable command."""
        message = "no such file"
        raise FileNotFoundError(message)

    with (
        mock.patch.object(subprocess, "run", boom),
        pytest.raises(CommandError) as raised,
    ):
        current_listing(_invocation(tmp_path))
    assert raised.value.returncode is None, "a start failure has no status"
    assert "could not be started" in str(raised.value), "the message says so"
