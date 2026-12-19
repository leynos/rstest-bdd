"""Tests for choosing the published comparison's cache build directory.

The published diff writes a standalone downloader manifest under
``--target-dir``. That directory must stay outside the workspace and must not
depend on a relative or in-workspace cache setting, so these tests inject the
cache environment and home directory directly and exercise the gate's failure
path when no valid cache root exists.
"""

from pathlib import Path

import pytest
from public_api_cache import CacheEnvironment, PublishedTargetDirectoryError
from public_api_commands import CommandError, run_published_diff
from public_api_configuration import GateConfiguration
from public_api_gate_support import build_gate, symlink_loop
from public_api_invocation import PublicApiInvocation


def _invocation(root: Path, *, features: tuple[str, ...] = ()) -> PublicApiInvocation:
    """Build an invocation over *root* for a cache-directory check."""
    return PublicApiInvocation(
        root=root,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd",
            published_version="0.6.0",
            all_features=False,
            features=features,
        ),
        environment={},
    )


def _cache(
    *,
    home: Path | None,
    xdg: Path | str | None = None,
) -> CacheEnvironment:
    """Build the cache environment directly from *home* and an optional *xdg*."""
    environment = {} if xdg is None else {"XDG_CACHE_HOME": str(xdg)}
    return CacheEnvironment(environment=environment, home=home)


def _set_home(monkeypatch: pytest.MonkeyPatch, home: Path) -> None:
    """Point both POSIX and Windows home resolution at *home*."""
    home.mkdir(parents=True)
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("USERPROFILE", str(home))


def _assert_unusable_cache(
    invocation: PublicApiInvocation,
    cache: CacheEnvironment,
    *,
    match: str,
) -> None:
    """Assert target selection and the diff both report the unusable cache."""
    with pytest.raises(PublishedTargetDirectoryError, match=match):
        invocation.published_target_dir(cache)
    with pytest.raises(CommandError) as raised:
        run_published_diff(invocation, cache)
    assert raised.value.outcome == "could not choose a published build directory", (
        "the command error must name the cache-directory problem"
    )
    assert "XDG_CACHE_HOME" in raised.value.stderr, (
        "the error must name the environment variable that can fix it"
    )


def test_run_published_diff_separates_feature_selections(tmp_path: Path) -> None:
    """Different feature selections get different directories outside *root*."""
    root = tmp_path / "repository"
    root.mkdir()
    xdg = tmp_path / "xdg-cache"
    cache = _cache(home=tmp_path / "home", xdg=xdg)
    first_invocation = _invocation(root)
    second_invocation = _invocation(root, features=("diagnostics",))
    first_argv = first_invocation.diff_argv(
        first_invocation.published_target_dir(cache)
    )
    second_argv = second_invocation.diff_argv(
        second_invocation.published_target_dir(cache)
    )
    first = Path(first_argv[first_argv.index("--target-dir") + 1])
    second = Path(second_argv[second_argv.index("--target-dir") + 1])
    assert first != second, (
        "a different feature selection must not share a published build directory"
    )
    assert first.is_absolute(), "the selected target directory must be absolute"
    assert first.is_relative_to(xdg), "an external XDG cache root must be used"
    assert not first.is_relative_to(root), (
        "the published build root must stay outside the workspace"
    )
    assert first_argv.index("--target-dir") < first_argv.index("diff"), (
        "the target directory is a global option of the tool"
    )


@pytest.mark.parametrize("xdg_mode", ["inside-workspace", "relative", "unset"])
def test_unusable_xdg_cache_falls_back_to_the_home_cache(
    tmp_path: Path,
    xdg_mode: str,
) -> None:
    """A relative or in-workspace XDG setting falls back outside the workspace."""
    root = tmp_path / "repository"
    root.mkdir()
    home = tmp_path / "home"
    match xdg_mode:
        case "inside-workspace":
            cache = _cache(home=home, xdg=root / "cache")
        case "relative":
            cache = _cache(home=home, xdg="relative-cache")
        case _:
            cache = _cache(home=home)
    target = _invocation(root).published_target_dir(cache)
    assert target.is_absolute(), "the fallback target directory must be absolute"
    assert target.is_relative_to(home / ".cache" / "rstest-bdd-public-api"), (
        "an unusable XDG cache root must fall back to the home cache"
    )
    assert not target.is_relative_to(root), (
        "the fallback cache must stay outside the workspace"
    )


def test_home_cache_inside_workspace_is_rejected(tmp_path: Path) -> None:
    """A home cache inside the workspace is not silently accepted."""
    root = tmp_path / "repository"
    root.mkdir()
    _assert_unusable_cache(
        _invocation(root),
        _cache(home=root / "home"),
        match="outside the workspace",
    )


def test_relative_home_cache_is_rejected(tmp_path: Path) -> None:
    """A relative home path cannot yield an absolute cache outside the workspace."""
    root = tmp_path / "repository"
    root.mkdir()
    cache = _cache(home=Path("relative-home"))
    with pytest.raises(PublishedTargetDirectoryError, match="not an absolute path"):
        _invocation(root).published_target_dir(cache)


def test_xdg_cache_target_inside_workspace_is_rejected(tmp_path: Path) -> None:
    """An XDG root whose published leaf lands in the workspace is skipped."""
    root = tmp_path / "rstest-bdd-public-api"
    root.mkdir()
    home = tmp_path / "home"
    cache = _cache(home=home, xdg=tmp_path)
    target = _invocation(root).published_target_dir(cache)
    assert target.is_relative_to(home / ".cache" / "rstest-bdd-public-api"), (
        "a cache root whose leaf is inside the workspace must not be used"
    )
    assert not target.is_relative_to(root), "the chosen target must stay outside"


def test_home_cache_target_inside_workspace_is_rejected(tmp_path: Path) -> None:
    """A home cache whose published leaf lands in the workspace is refused."""
    home = tmp_path / "home"
    root = home / ".cache" / "rstest-bdd-public-api"
    root.mkdir(parents=True)
    with pytest.raises(PublishedTargetDirectoryError, match="outside the workspace"):
        _invocation(root).published_target_dir(_cache(home=home))


def test_a_cache_leaf_symlink_into_the_workspace_is_rejected(
    tmp_path: Path,
) -> None:
    """A symlinked published leaf resolving into the workspace is refused."""
    workspace = tmp_path / "repository"
    workspace.mkdir()
    home = tmp_path / "home"
    cache = home / ".cache"
    cache.mkdir(parents=True)
    try:
        (cache / "rstest-bdd-public-api").symlink_to(
            workspace, target_is_directory=True
        )
    except (OSError, NotImplementedError) as error:
        pytest.skip(f"this platform cannot create directory symlinks: {error}")
    with pytest.raises(PublishedTargetDirectoryError, match="outside the workspace"):
        _invocation(workspace).published_target_dir(_cache(home=home))


def test_a_cache_path_that_cannot_be_resolved_is_reported(tmp_path: Path) -> None:
    """A symlink loop in the cache path becomes a named cache failure."""
    workspace = tmp_path / "repository"
    workspace.mkdir()
    loop = symlink_loop(tmp_path)
    _assert_unusable_cache(
        _invocation(workspace),
        _cache(home=tmp_path / "home", xdg=loop),
        match="could not resolve cache path",
    )


def test_unavailable_home_reports_a_cache_directory_failure(
    tmp_path: Path,
) -> None:
    """An unavailable home directory becomes a named gate failure, not a crash."""
    root = tmp_path / "repository"
    root.mkdir()
    _assert_unusable_cache(
        _invocation(root),
        _cache(home=None),
        match="home directory is",
    )


def test_gate_exits_two_when_home_cache_is_inside_the_workspace(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The whole gate exits 2 with a cache message instead of a traceback."""
    gate = build_gate(tmp_path)
    _set_home(monkeypatch, gate.root / "home")
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    result = gate.run()
    assert result.returncode == 2, "an unusable cache root must be a gate error"
    assert (
        "could not diff rstest-bdd against published 0.6.0:"
        " could not choose a published build directory:"
    ) in result.stderr, "the cache failure must be named as the cause"
    assert "outside the workspace" in result.stderr, (
        "the message must explain why the cache root was rejected"
    )
    assert "Traceback (most recent call last)" not in result.stderr, (
        "the failure must not escape as an uncaught exception"
    )
    assert "CARGO_NET_OFFLINE" not in result.stderr, (
        "a cache failure must not be blamed on registry access"
    )
