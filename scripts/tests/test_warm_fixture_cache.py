"""Command-line and orchestration contract tests for the warm-up driver."""

import json
import os
import typing as typ
from unittest import mock

import pytest
import warm_fixture_cache
from warm_fixture_cache import _read_show_env, _stats_reader, main, run_warmup
from warm_fixture_errors import WarmupError, fail
from warm_fixture_recipe_model import CommandSpec, Recipe, WarmupContext

if typ.TYPE_CHECKING:
    from pathlib import Path

    from cmd_mox import CmdMox, Invocation

_SHOW_ENV = "\n".join([
    "LLVM_PROFILE_FILE='/tmp/target/cov-%p.profraw'",
    "CARGO_LLVM_COV=1",
    "CARGO_LLVM_COV_TARGET_DIR=/tmp/target",
    "CARGO_LLVM_COV_BUILD_DIR=/tmp/target",
])


def _ambient(**extra: str) -> dict[str, str]:
    """Return the current environment plus overrides."""
    return {**os.environ, **extra}


def test_read_show_env_invokes_cargo_and_strips_leak_variables(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """Show-env runs through Cargo with leak variables removed."""
    captured: dict[str, str] = {}
    manifest = tmp_path / "Cargo.toml"
    manifest.parent.mkdir(parents=True, exist_ok=True)
    manifest.write_text("[workspace]\n", encoding="utf-8")

    def respond(invocation: Invocation) -> tuple[str, str, int]:
        """Capture the child environment and return fixed show-env output."""
        captured.update(invocation.env)
        return _SHOW_ENV, "", 0

    cmd_mox.mock("cargo").with_args(
        "llvm-cov", "show-env", "--manifest-path", str(manifest)
    ).times(1).runs(respond)
    ambient = _ambient(
        KEEP_ME="yes",
        CARGO_LLVM_COV_SHOW_ENV="1",
        CARGO_LLVM_COV_TARGET_DIR="/stale",
        CARGO_LLVM_COV_BUILD_DIR="/stale-b",
    )
    output = _read_show_env(tmp_path, ambient)
    assert output == _SHOW_ENV, "show-env output must be returned verbatim"
    assert captured["KEEP_ME"] == "yes", "unrelated environment must pass to show-env"
    assert "CARGO_LLVM_COV_SHOW_ENV" not in captured, (
        "the show-env leak flag must be removed"
    )
    assert "CARGO_LLVM_COV_TARGET_DIR" not in captured, (
        "the target leak variable must be removed"
    )
    assert "CARGO_LLVM_COV_BUILD_DIR" not in captured, (
        "the build leak variable must be removed"
    )


def test_read_show_env_rejects_malformed_output(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """Malformed show-env output is a named warm-up failure."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text("[workspace]\n", encoding="utf-8")
    cmd_mox.mock("cargo").with_args(
        "llvm-cov", "show-env", "--manifest-path", str(manifest)
    ).times(1).returns(stdout="not a valid assignment")
    with pytest.raises(WarmupError, match="invalid cargo llvm-cov show-env line"):
        _read_show_env(tmp_path, _ambient())


def test_stats_reader_queries_configured_sccache(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """The stats reader parses JSON from the configured executable."""
    payload = json.dumps({"stats": {"cache_hits": 4, "cache_misses": 1}})
    cmd_mox.stub("fake-sccache").with_args(
        "--show-stats", "--stats-format=json"
    ).with_env({"KEEP": "1"}).returns(stdout=payload)
    reader = _stats_reader("fake-sccache", _ambient(KEEP="1"), tmp_path)
    assert reader() == {"cache_hits": 4, "cache_misses": 1}, (
        "the reader must unwrap the stats object"
    )


def test_run_warmup_executes_recipe_and_prints_report(
    cmd_mox: CmdMox, tmp_path: Path
) -> None:
    """A successful warm-up reports per-recipe timing and stats delta."""
    ambient = _ambient(RUSTC_WRAPPER="sccache")
    cmd_mox.stub("warm-tool").with_args("go").returns(stdout="ok")
    stats_counter = {"calls": 0}

    def stats(_invocation: object) -> tuple[str, str, int]:
        """Return a stats snapshot whose hit count advances per call."""
        stats_counter["calls"] += 1
        return (
            json.dumps({"stats": {"cache_hits": stats_counter["calls"]}}),
            "",
            0,
        )

    cmd_mox.stub("sccache").with_args("--show-stats", "--stats-format=json").runs(stats)
    seen_context: list[WarmupContext] = []

    def build(context: WarmupContext) -> tuple[Recipe, ...]:
        """Return one recipe and record the construction context."""
        seen_context.append(context)
        return (
            Recipe(
                name="integration-recipe",
                commands=(
                    CommandSpec(
                        argv=("warm-tool", "go"),
                        cwd=tmp_path,
                        env=dict(ambient),
                    ),
                ),
            ),
        )

    lines: list[str] = []
    with mock.patch.object(warm_fixture_cache, "build_recipes", build):
        status = run_warmup(
            tmp_path,
            ambient=ambient,
            show_env_text=_SHOW_ENV,
            print_line=lines.append,
        )
    assert status == 0, "a successful warm-up must return zero"
    assert seen_context[0].root == tmp_path.resolve(), (
        "the context root must be resolved"
    )
    assert seen_context[0].show_env_text == _SHOW_ENV, (
        "the explicit show-env output must reach recipe construction"
    )
    assert len(lines) == 1, "one report line per recipe is expected"
    report = json.loads(lines[0])
    assert report["name"] == "integration-recipe", "the report must name the recipe"
    assert report["stats_delta"] == {"cache_hits": 1}, (
        "the report must carry the stats delta"
    )
    assert report["elapsed_seconds"] >= 0.0, "elapsed seconds must be non-negative"
    assert stats_counter["calls"] == 2, "stats are read before and after the recipe"


def test_run_warmup_returns_one_and_names_failing_recipe(
    cmd_mox: CmdMox,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failing recipe exits one with its command named on stderr."""
    ambient = _ambient(RUSTC_WRAPPER="sccache")
    cmd_mox.stub("sccache").with_args("--show-stats", "--stats-format=json").returns(
        stdout=json.dumps({"stats": {"cache_hits": 0}})
    )
    cmd_mox.stub("warm-failing").with_args("boom").returns(
        stderr="recipe exploded", exit_code=5
    )

    def build(_context: WarmupContext) -> tuple[Recipe, ...]:
        """Return a recipe whose command fails."""
        return (
            Recipe(
                name="broken-recipe",
                commands=(
                    CommandSpec(
                        argv=("warm-failing", "boom"),
                        cwd=tmp_path,
                        env=dict(ambient),
                    ),
                ),
            ),
        )

    lines: list[str] = []
    with mock.patch.object(warm_fixture_cache, "build_recipes", build):
        status = run_warmup(
            tmp_path,
            ambient=ambient,
            show_env_text=_SHOW_ENV,
            print_line=lines.append,
        )
    assert status == 1, "a failed warm-up must return one"
    captured = capsys.readouterr()
    fragments = (
        ("warm-fixture-cache:", "the CLI diagnostic prefix"),
        ("command exited with status 5", "the nonzero status"),
        ("warm-failing boom", "the failed argv"),
        ("recipe exploded", "the child stderr tail"),
        (str(tmp_path), "the command directory"),
    )
    for fragment, detail in fragments:
        assert fragment in captured.err, f"stderr must include {detail}"
    assert not lines, "the failed recipe must not print a report line"


def test_run_warmup_reports_recipe_build_and_show_env_errors(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Recipe construction or show-env failures return one with stderr detail."""

    def broken(_context: WarmupContext) -> tuple[Recipe, ...]:
        """Raise a named recipe-construction failure."""
        fail("cannot build recipes")

    with mock.patch.object(warm_fixture_cache, "build_recipes", broken):
        status = run_warmup(tmp_path, ambient=_ambient(), show_env_text=_SHOW_ENV)
    assert status == 1, "a recipe build failure must return one"
    assert "warm-fixture-cache: cannot build recipes" in capsys.readouterr().err, (
        "stderr must include the wrapped error"
    )

    with mock.patch.object(warm_fixture_cache, "build_recipes", return_value=()):
        status = run_warmup(tmp_path, ambient=_ambient(), show_env_text="bad line")
    assert status == 0, "explicit show-env text is not re-parsed by the runner"
    assert not capsys.readouterr().err, "a successful empty run writes no stderr"


def test_main_uses_cyclopts_default_and_exits_on_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The CLI default passes the repository root and maps failure to exit 1."""
    seen: list[Path] = []

    def fake_run(root: Path) -> int:
        """Record the root and report success."""
        seen.append(root)
        return 0

    assert warm_fixture_cache.app.name == ("warm-fixture-cache",), (
        "the Cyclopts app name must match the CLI"
    )
    with mock.patch.object(warm_fixture_cache, "run_warmup", fake_run):
        main(repository_root=tmp_path)
    assert seen == [tmp_path], "an explicit root reaches run_warmup"
    monkeypatch.chdir(tmp_path)
    with mock.patch.object(warm_fixture_cache, "run_warmup", fake_run):
        main()
    assert seen[-1] == tmp_path, "the default root is the current directory"

    with (
        mock.patch.object(warm_fixture_cache, "run_warmup", return_value=1),
        pytest.raises(SystemExit) as exited,
    ):
        main(repository_root=tmp_path)
    assert exited.value.code == 1, "failure must exit with status one"
