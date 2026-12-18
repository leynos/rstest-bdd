"""Command execution, report and failure-naming contracts for recipe warming."""

import json
import os
import sys
import typing as typ
from pathlib import Path

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_execution import (
    CAPTURE_LIMIT,
    ExecutionEffects,
    ProcessOutput,
    execute_recipes,
    run_command,
)
from warm_fixture_recipe_model import CommandSpec, Recipe

if typ.TYPE_CHECKING:
    from cmd_mox import CmdMox

_PREPARE_MESSAGE = "prepare mistake"
_CLEANUP_MESSAGE = "cleanup mistake"
_STAGE_MESSAGE = "cannot stage"


def _env(**extra: str) -> dict[str, str]:
    """Return the current environment plus test-specific overrides."""
    return {**os.environ, **extra}


def _spec(
    argv: tuple[str, ...], cwd: Path, env: dict[str, str], timeout: float = 10.0
) -> CommandSpec:
    """Build a command specification for a test."""
    return CommandSpec(argv=argv, cwd=cwd, env=env, timeout=timeout)


def test_run_command_returns_output_and_forwards_environment(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """A successful mock invocation returns captured output and receives env/cwd."""
    cmd_mox.mock("warm-tool").with_args("alpha", "two words").with_env({
        "WARM_MARKER": "present"
    }).times(1).returns(stdout="done\n", stderr="note\n", exit_code=0)
    spec = _spec(
        ("warm-tool", "alpha", "two words"),
        tmp_path,
        _env(WARM_MARKER="present"),
    )
    result = run_command(spec)
    assert result == ProcessOutput(returncode=0, stdout="done\n", stderr="note\n"), (
        "stdout and stderr must be captured separately"
    )


def test_run_command_names_nonzero_exit(cmd_mox: CmdMox, tmp_path: Path) -> None:
    """A nonzero mock exit fails with argv, cwd and bounded output."""
    cmd_mox.mock("warm-fail").with_args("boom").times(1).returns(
        stderr="bad thing happened", exit_code=4
    )
    spec = _spec(("warm-fail", "boom"), tmp_path, _env())
    with pytest.raises(WarmupError) as raised:
        run_command(spec)
    message = str(raised.value)
    assert raised.value.command == ("warm-fail", "boom"), (
        "the error must carry the failed argv"
    )
    for fragment in (
        "command exited with status 4",
        "warm-fail boom",
        "bad thing happened",
    ):
        assert fragment in message, f"the error must mention {fragment!r}"
    assert str(tmp_path) in message, "the error must name the working directory"


def test_run_command_sets_working_directory(tmp_path: Path) -> None:
    """The child process runs in the command's specified directory."""
    child = tmp_path / "child-dir"
    child.mkdir()
    spec = _spec(
        (sys.executable, "-c", "import os; print(os.getcwd())"),
        child,
        _env(),
    )
    result = run_command(spec)
    assert Path(result.stdout.strip()).resolve() == child.resolve(), (
        "the command must run in its declared cwd"
    )


def test_run_command_timeout_names_command_and_terminates(tmp_path: Path) -> None:
    """A command exceeding its wall-clock bound is killed and named."""
    spec = _spec(
        (sys.executable, "-c", "import time; time.sleep(30)"),
        tmp_path,
        _env(),
        timeout=0.25,
    )
    with pytest.raises(WarmupError, match=r"command timed out after 0\.25s") as raised:
        run_command(spec)
    assert str(tmp_path) in str(raised.value), "the timeout must name its cwd"
    assert "time.sleep(30)" in str(raised.value), (
        "the timeout must name the running argv"
    )


def test_run_command_reports_missing_executable(tmp_path: Path) -> None:
    """A non-existent executable is a named startup failure."""
    spec = _spec(("/nonexistent/warm-tool", "arg"), tmp_path, {"PATH": "/usr/bin"})
    with pytest.raises(WarmupError, match="failed to start command") as raised:
        run_command(spec)
    assert raised.value.command == ("/nonexistent/warm-tool", "arg"), (
        "the startup error must carry the requested argv"
    )
    assert "cwd:" in str(raised.value), "the startup error must include its cwd"


def test_run_command_reports_missing_bare_executable(tmp_path: Path) -> None:
    """An unresolvable command name is a named failure, not a traceback."""
    argv = ("warm-fixture-missing-command", "arg")
    spec = _spec(argv, tmp_path, _env(PATH=str(tmp_path)))
    with pytest.raises(WarmupError, match="command not found") as raised:
        run_command(spec)
    assert raised.value.command == argv, "the failure must carry the requested argv"
    assert argv[0] in str(raised.value), "the failure must name the missing program"
    assert f"cwd: {tmp_path}" in str(raised.value), (
        "the failure must include the working directory"
    )


def test_run_command_bounds_large_output(tmp_path: Path) -> None:
    """Only the trailing bounded output tail is retained."""
    script = "print('x' * 70000)"
    result = run_command(_spec((sys.executable, "-c", script), tmp_path, _env()))
    assert len(result.stdout) == CAPTURE_LIMIT, "captured text must be bounded"
    assert result.stdout.rstrip("\n") == "x" * (CAPTURE_LIMIT - 1), (
        "the trailing output must survive intact"
    )


def _effects(
    snapshots: list[dict[str, object]],
    times: list[float],
    lines: list[str],
) -> ExecutionEffects:
    """Build injected execution effects from scripted snapshots and times."""
    snapshot_iter = iter(snapshots)
    time_iter = iter(times)
    return ExecutionEffects(
        read_stats=lambda: next(snapshot_iter),
        print_line=lines.append,
        clock=lambda: next(time_iter),
    )


def test_execute_recipes_reports_named_timing_and_stats_delta(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """Recipes run serially with prepare, reports and cleanup around commands."""
    cmd_mox.mock("warm-first").with_args("one").times(1).returns(stdout="ok")
    cmd_mox.mock("warm-second").with_args("two").times(1).returns(stdout="ok")
    events: list[str] = []

    def prepare() -> None:
        """Record that recipe preparation ran."""
        events.append("prepare")

    def cleanup() -> None:
        """Record that recipe cleanup ran."""
        events.append("cleanup")

    recipes = [
        Recipe(
            name="first-recipe",
            commands=(_spec(("warm-first", "one"), tmp_path, _env()),),
            prepare=prepare,
            cleanup=cleanup,
        ),
        Recipe(
            name="second-recipe",
            commands=(_spec(("warm-second", "two"), tmp_path, _env()),),
            cleanup=cleanup,
        ),
    ]
    lines: list[str] = []
    snapshots: list[dict[str, object]] = [
        {"cache_hits": 0, "counts": {"Rust": 0}},
        {"cache_hits": 2, "counts": {"Rust": 1}},
        {"cache_hits": 2, "counts": {"Rust": 1}},
        {"cache_hits": 5, "counts": {"Rust": 4}},
    ]
    effects = _effects(snapshots, [1.0, 2.5, 10.0, 14.0], lines)
    execute_recipes(recipes, effects)
    reports = [json.loads(line) for line in lines]
    assert [report["name"] for report in reports] == [
        "first-recipe",
        "second-recipe",
    ], "reports must follow recipe order"
    assert reports[0]["elapsed_seconds"] == pytest.approx(1.5), (
        "the first elapsed time must be reported"
    )
    assert reports[0]["stats_delta"] == {
        "cache_hits": 2,
        "counts": {"Rust": 1},
    }, "the first recipe delta must reflect its snapshots"
    assert reports[1]["elapsed_seconds"] == pytest.approx(4.0), (
        "the second elapsed time must be reported"
    )
    assert reports[1]["stats_delta"] == {
        "cache_hits": 3,
        "counts": {"Rust": 3},
    }, "the second recipe delta must reflect its snapshots"
    assert events == ["prepare", "cleanup", "cleanup"], (
        "prepare runs before commands and cleanup follows every recipe"
    )


def test_execute_recipes_cleans_up_after_command_failure(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """A failing recipe still attempts cleanup and emits no report line."""
    cmd_mox.mock("warm-fail").times(1).returns(stderr="explode", exit_code=9)
    events: list[str] = []
    recipe = Recipe(
        name="broken-recipe",
        commands=(_spec(("warm-fail",), tmp_path, _env()),),
        cleanup=lambda: events.append("cleanup"),
    )
    lines: list[str] = []
    effects = _effects([{"cache_hits": 0}], [0.0], lines)
    with pytest.raises(WarmupError) as raised:
        execute_recipes([recipe], effects)
    assert "command exited with status 9" in str(raised.value), (
        "the failure must report the exit status"
    )
    assert "warm-fail" in str(raised.value), "the failure must name the command"
    assert events == ["cleanup"], "cleanup must run after a failed command"
    assert not lines, "a failed recipe must not print a success report"


def test_failing_cleanup_does_not_mask_command_failure(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """A cleanup failure is noted without replacing the command diagnostic."""
    cmd_mox.mock("warm-fail-cleanup").times(1).returns(stderr="explode", exit_code=7)

    def bad_cleanup() -> None:
        """Raise a cleanup failure."""
        raise OSError(_CLEANUP_MESSAGE)

    recipe = Recipe(
        name="both-fail",
        commands=(_spec(("warm-fail-cleanup",), tmp_path, _env()),),
        cleanup=bad_cleanup,
    )
    with pytest.raises(WarmupError) as raised:
        execute_recipes([recipe], _effects([{"n": 0}], [0.0], []))
    message = str(raised.value)
    assert "command exited with status 7" in message, (
        "the original command failure must remain the raised error"
    )
    assert any(_CLEANUP_MESSAGE in note for note in raised.value.__notes__), (
        "the cleanup failure must be recorded as a note"
    )
    assert "note: recipe cleanup also failed" in message, (
        "the cleanup note must be rendered in the error text printed by the CLI"
    )
    assert f"recipe both-fail cleanup failed: {_CLEANUP_MESSAGE}" in message, (
        "the rendered error must carry the cleanup failure detail"
    )


def test_execute_recipes_names_prepare_and_cleanup_failures(tmp_path: Path) -> None:
    """Prepare and cleanup failures name the recipe and its first command."""
    events: list[str] = []

    def bad_prepare() -> None:
        """Raise a preparation failure."""
        raise ValueError(_PREPARE_MESSAGE)

    recipe = Recipe(
        name="prep-fail",
        commands=(_spec(("unused-tool", "arg"), tmp_path, _env()),),
        prepare=bad_prepare,
        cleanup=lambda: events.append("cleanup"),
    )
    with pytest.raises(
        WarmupError, match="recipe prep-fail prepare failed"
    ) as prepared:
        execute_recipes([recipe], _effects([{"n": 0}], [0.0], []))
    assert events == ["cleanup"], "cleanup must run when prepare fails"
    assert "command: unused-tool arg" in str(prepared.value), (
        "a prepare failure must name the first argument vector"
    )

    def bad_cleanup() -> None:
        """Raise a cleanup failure."""
        raise OSError(_CLEANUP_MESSAGE)

    clean_recipe = Recipe(
        name="clean-fail",
        commands=(
            _spec(
                (sys.executable, "-c", "pass"),
                tmp_path,
                _env(),
            ),
        ),
        cleanup=bad_cleanup,
    )
    with pytest.raises(WarmupError, match="recipe clean-fail cleanup failed") as raised:
        execute_recipes([clean_recipe], _effects([{"n": 0}], [0.0], []))
    assert "command: " + sys.executable in str(raised.value), (
        "a cleanup failure must name the command"
    )


def test_execute_recipes_rejects_bad_prepare_with_named_command(
    tmp_path: Path,
) -> None:
    """A preparation error includes the recipe's first argv."""

    def bad_prepare() -> None:
        """Raise a staging failure."""
        raise OSError(_STAGE_MESSAGE)

    recipe = Recipe(
        name="stage-fail",
        commands=(_spec(("first-tool", "--flag"), tmp_path, _env()),),
        prepare=bad_prepare,
    )
    with pytest.raises(WarmupError) as raised:
        execute_recipes([recipe], _effects([{"n": 0}], [0.0], []))
    text = str(raised.value)
    assert "recipe stage-fail prepare failed: cannot stage" in text, (
        "the failure must name the recipe and preparation error"
    )
    assert "command: first-tool --flag" in text, (
        "the failure must include the first argv"
    )
    assert f"cwd: {tmp_path}" in text, "the failure must include the command cwd"
