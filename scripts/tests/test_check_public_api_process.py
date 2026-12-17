"""Process-level tests for the gate's genuine subprocess boundary.

``test_check_public_api`` drives the gate's behaviour in process with the
subprocess seam replaced. A few promises belong to the real boundary and cannot
be made there: that the script parses its own command line, that an unparsable
flag exits with the gate-error status rather than the unrecorded-decision
status, and that a real ``cargo`` child inherits the environment the gate set.
Those need a process, so this module runs the script as one.

The stand-in is the same Python program the in-process fake models, written out
by :func:`public_api_cargo_stand_in.write_cargo_stand_in`. Its launcher is a
``.cmd`` file on Windows and an ``sh`` script elsewhere, so the module runs on
every platform.
"""

import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the trusted gate script and a stand-in.
import sys
import typing as typ
from pathlib import Path

import pytest
from public_api_cargo_stand_in import FAKE_CARGO_PROGRAM, write_cargo_stand_in
from public_api_gate_support import LISTING, RECORDED, Gate, build_gate

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
GATE_SCRIPT = REPOSITORY_ROOT / "scripts" / "check_public_api.py"


def _run_gate(
    root: Path,
    *arguments: str,
    environment: cabc.Mapping[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run the real gate script against *root* as a child process."""
    child = os.environ.copy()
    child.pop("CARGO_NET_OFFLINE", None)
    if environment is not None:
        child.update(environment)
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the argv is this test's own command.
        [sys.executable, str(GATE_SCRIPT), "--root", str(root), *arguments],
        cwd=REPOSITORY_ROOT,
        env=child,
        text=True,
        capture_output=True,
        check=False,
    )


@pytest.fixture
def gate(tmp_path: Path) -> tuple[Gate, Path]:
    """Create the isolated repository root, stand-in, and logs this module drives."""
    staged = build_gate(tmp_path)
    return staged, write_cargo_stand_in(tmp_path, FAKE_CARGO_PROGRAM)


def _stand_in_environment(staged: Gate) -> dict[str, str]:
    """Return the settings the stand-in reads for *staged*."""
    return {
        "FAKE_CARGO_LOG": str(staged.cargo_log),
        "FAKE_ENV_LOG": str(staged.environment_log),
        "FAKE_LISTING_FILE": str(staged.listing),
        "FAKE_DIFF_FILE": str(staged.published),
    }


def _run_with_stand_in(
    staged: Gate,
    stand_in: Path,
    *,
    environment: cabc.Mapping[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run the gate as a child with *stand_in* as its `cargo`."""
    settings = _stand_in_environment(staged)
    if environment is not None:
        settings.update(environment)
    return _run_gate(
        staged.root,
        "--cargo",
        str(stand_in),
        "--toolchain",
        "nightly-test",
        "--tool-version",
        "0.53.0",
        environment=settings,
    )


@pytest.mark.parametrize("inherited", [None, "true"])
def test_the_child_receives_the_network_override(
    gate: tuple[Gate, Path], inherited: str | None
) -> None:
    """A real cargo child sees CARGO_NET_OFFLINE=false, whatever it inherited."""
    staged, stand_in = gate
    environment = None if inherited is None else {"CARGO_NET_OFFLINE": inherited}
    result = _run_with_stand_in(staged, stand_in, environment=environment)
    assert result.returncode == 0, result.stderr
    recorded = staged.child_environments()
    assert recorded, "the stand-in must have run"
    assert all(value == "CARGO_NET_OFFLINE=false" for value in recorded), (
        "the real child must receive the registry override"
    )


def test_a_usage_error_exits_two(gate: tuple[Gate, Path]) -> None:
    """A bad flag is a gate error, not the unrecorded-decision status."""
    staged, _ = gate
    result = _run_gate(staged.root, "--bogus")
    assert result.returncode == 2, "a usage error must not read as unrecorded"


def test_a_help_request_succeeds(gate: tuple[Gate, Path]) -> None:
    """`--help` prints the options and exits zero."""
    staged, _ = gate
    result = _run_gate(staged.root, "--help")
    assert result.returncode == 0, "--help must succeed"
    assert "--tool-version" in result.stdout, "the options must be listed"


def test_the_recording_is_untouched_by_a_failed_check(gate: tuple[Gate, Path]) -> None:
    """A real child that reports drift leaves the recording as it found it."""
    staged, stand_in = gate
    staged.listing.write_text(f"{LISTING}pub fn rstest_bdd::third\n", encoding="utf-8")
    result = _run_with_stand_in(staged, stand_in)
    assert result.returncode == 1, "drift must fail the gate"
    recorded = (staged.root / RECORDED).read_text(encoding="utf-8")
    assert recorded == LISTING, "a failed check must not rewrite the recording"


def test_a_stalled_child_times_out_as_a_gate_error(
    gate: tuple[Gate, Path],
) -> None:
    """A real child that outlives `--timeout` is ended and reported, not hung."""
    staged, stand_in = gate
    environment = _stand_in_environment(staged) | {"FAKE_SLEEP": "30"}
    result = _run_gate(
        staged.root,
        "--cargo",
        str(stand_in),
        "--toolchain",
        "nightly-test",
        "--tool-version",
        "0.53.0",
        "--timeout",
        "1",
        environment=environment,
    )
    assert result.returncode == 2, "a timeout is a gate error, not drift or a pass"
    assert "timed out" in result.stderr, "the timeout must be named"


def test_the_published_diff_is_read_from_the_real_child(
    gate: tuple[Gate, Path],
) -> None:
    """The published comparison is reported from what the child printed."""
    staged, stand_in = gate
    result = _run_with_stand_in(staged, stand_in)
    assert result.returncode == 0, result.stderr
    assert "1 added, 0 removed, 0 changed" in result.stdout, (
        "the published delta must be parsed from the child's output"
    )
