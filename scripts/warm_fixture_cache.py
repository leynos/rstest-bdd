#!/usr/bin/env python3
"""Warm sccache for the nested Linux fixture builds from a main push.

The coverage warm-up job already compiles the outer instrumented tests. This
command runs the repository-owned allowlist of build-only recipes that fill
sccache for the nested fixture preparation families, the no-default-features
test graph and the doctest dependency graph. It never runs a test binary, a
fixture binary, a doctest or trybuild diagnostics, and it never writes a
preparation stamp.

Usage: ``uv run python scripts/warm_fixture_cache.py --repository-root PATH``.
Exit code 0 means every recipe succeeded; 1 means a named recipe failed and the
diagnostic was printed to standard error.
"""

import os
import sys
import typing as typ
from pathlib import Path

import cyclopts
from warm_fixture_environment import SHOW_ENV_LEAKS, parse_show_env
from warm_fixture_errors import WarmupError
from warm_fixture_execution import ExecutionEffects, execute_recipes, run_command
from warm_fixture_recipe_model import CommandSpec, WarmupContext
from warm_fixture_recipes import build_recipes
from warm_fixture_stats import parse_stats_json, resolve_sccache

if typ.TYPE_CHECKING:
    import collections.abc as cabc

_SHOW_ENV_TIMEOUT = 300.0
_STATS_TIMEOUT = 120.0

app = cyclopts.App(name="warm-fixture-cache", help=__doc__)


def _read_show_env(root: Path, ambient: dict[str, str]) -> str:
    """Run ``cargo llvm-cov show-env`` and return its output."""
    env = {key: value for key, value in ambient.items() if key not in SHOW_ENV_LEAKS}
    command = CommandSpec(
        argv=(
            "cargo",
            "llvm-cov",
            "show-env",
            "--manifest-path",
            str(root / "Cargo.toml"),
        ),
        cwd=root,
        env=env,
        timeout=_SHOW_ENV_TIMEOUT,
    )
    result = run_command(command)
    parse_show_env(result.stdout)
    return result.stdout


def _stats_reader(
    sccache: str,
    ambient: dict[str, str],
    root: Path,
) -> cabc.Callable[[], dict[str, object]]:
    """Return a callable reading the current sccache statistics."""

    def read() -> dict[str, object]:
        """Read and parse one sccache statistics snapshot."""
        command = CommandSpec(
            argv=(sccache, "--show-stats", "--stats-format=json"),
            cwd=root,
            env=dict(ambient),
            timeout=_STATS_TIMEOUT,
        )
        result = run_command(command)
        return parse_stats_json(result.stdout)

    return read


def _print_line(line: str) -> None:
    """Print one recipe report line."""
    print(line, flush=True)


def run_warmup(
    repository_root: Path,
    *,
    ambient: dict[str, str] | None = None,
    show_env_text: str | None = None,
    print_line: cabc.Callable[[str], None] | None = None,
) -> int:
    """Run the full allowlist and return a process exit status.

    Parameters
    ----------
    repository_root : Path
        Repository root containing the workspace manifest.
    ambient : dict[str, str] | None
        Explicit environment, defaulting to the process environment.
    show_env_text : str | None
        Explicit ``cargo llvm-cov show-env`` output, defaulting to running it.
    print_line : cabc.Callable[[str], None] | None
        Report sink, defaulting to printing each JSON line.

    Returns
    -------
    int
        ``0`` on success, ``1`` after a named failure.
    """
    root = Path(repository_root).resolve()
    env = dict(os.environ if ambient is None else ambient)
    sink = _print_line if print_line is None else print_line
    try:
        show_env = _read_show_env(root, env) if show_env_text is None else show_env_text
        recipes = build_recipes(
            WarmupContext(root=root, ambient=env, show_env_text=show_env)
        )
        sccache = resolve_sccache(env)
        effects = ExecutionEffects(
            read_stats=_stats_reader(sccache, env, root),
            print_line=sink,
        )
        execute_recipes(recipes, effects)
    except WarmupError as error:
        print(f"warm-fixture-cache: {error}", file=sys.stderr, flush=True)
        return 1
    return 0


@app.default
def main(*, repository_root: Path | None = None) -> None:
    """Warm the fixture compiler cache for the workspace at *repository_root*."""
    status = run_warmup(Path.cwd() if repository_root is None else repository_root)
    if status != 0:
        raise SystemExit(status)


if __name__ == "__main__":
    app()
