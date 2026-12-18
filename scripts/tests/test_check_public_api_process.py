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
every platform. A stalled child and its descendant are also checked here:
POSIX ends their process group, and Windows ends the Job Object that owns the
tree, including the descendant holding the captured pipes.
"""

import time
import typing as typ

import pytest
from public_api_cargo_stand_in import (
    FAKE_CARGO_PROGRAM,
    kill_leftover,
    kill_process,
    run_gate_process,
    stand_in_settings,
    wait_until_gone,
    write_cargo_stand_in,
)
from public_api_gate_support import LISTING, RECORDED, Gate, build_gate

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess
    from pathlib import Path

#: The longest the stalled gate may take to report the timeout and exit two.
GATE_PROMPT_SECONDS = 30.0


@pytest.fixture
def gate(tmp_path: Path) -> tuple[Gate, Path]:
    """Create the isolated repository root, stand-in, and logs this module drives."""
    staged = build_gate(tmp_path)
    return staged, write_cargo_stand_in(tmp_path, FAKE_CARGO_PROGRAM)


def _run_with_stand_in(
    staged: Gate,
    stand_in: Path,
    *,
    environment: cabc.Mapping[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run the gate as a child with *stand_in* as its `cargo`."""
    settings = stand_in_settings(staged, environment=environment)
    return run_gate_process(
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
    result = run_gate_process(staged.root, "--bogus")
    assert result.returncode == 2, "a usage error must not read as unrecorded"


def test_a_help_request_succeeds(gate: tuple[Gate, Path]) -> None:
    """`--help` prints the options and exits zero."""
    staged, _ = gate
    result = run_gate_process(staged.root, "--help")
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
    environment = stand_in_settings(staged, environment={"FAKE_SLEEP": "30"})
    result = run_gate_process(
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
        timeout=GATE_PROMPT_SECONDS,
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
    diff_invocations = [
        invocation.split()[-2:]
        for invocation in staged.invocations()
        if " diff " in f" {invocation} "
    ]
    assert diff_invocations, "the real child must receive a diff invocation"
    assert all(pair == ["diff", "0.6.0"] for pair in diff_invocations), (
        "the real child must diff the configured published version"
    )


def test_the_gate_ends_a_stalled_child_and_its_descendant(
    gate: tuple[Gate, Path], tmp_path: Path
) -> None:
    """A real gate timeout kills the stand-in and the descendant holding its pipes."""
    staged, stand_in = gate
    child_file = tmp_path / "child.pid"
    descendant_file = tmp_path / "descendant.pid"
    environment = stand_in_settings(
        staged,
        environment={
            "FAKE_SLEEP": "30",
            "FAKE_PID_FILE": str(child_file),
            "FAKE_DESCENDANT_PID_FILE": str(descendant_file),
        },
    )
    started = time.monotonic()
    try:
        result = run_gate_process(
            staged.root,
            "--cargo",
            str(stand_in),
            "--toolchain",
            "nightly-test",
            "--tool-version",
            "0.53.0",
            "--timeout",
            "2",
            environment=environment,
            timeout=GATE_PROMPT_SECONDS,
        )
        elapsed = time.monotonic() - started
        assert result.returncode == 2, "a stalled child is a gate error"
        assert "timed out" in result.stderr, "the timeout must be named"
        assert elapsed < GATE_PROMPT_SECONDS, (
            f"the gate waited {elapsed:.1f} s to report the timeout"
        )
        child = int(child_file.read_text(encoding="utf-8"))
        descendant = int(descendant_file.read_text(encoding="utf-8"))
        assert wait_until_gone(child), f"the timed-out child {child} still runs"
        assert wait_until_gone(descendant), f"the descendant {descendant} still runs"
    finally:
        kill_leftover(child_file)
        kill_process(descendant_file)
