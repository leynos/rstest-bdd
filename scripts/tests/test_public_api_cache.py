"""Tests for choosing the published comparison's cache build directory.

The published diff writes a standalone downloader manifest under
``--target-dir``. That directory must stay outside the workspace and must not
depend on a relative or in-workspace cache setting, so these tests control
``XDG_CACHE_HOME`` and the home directory explicitly and exercise the gate's
failure path when no valid cache root exists.
"""

from pathlib import Path

import pytest
from public_api_cache import PublishedTargetDirectoryError
from public_api_commands import CommandError, PublicApiInvocation
from public_api_configuration import GateConfiguration
from public_api_gate_support import build_gate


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
    )


def _target_dir(argv: tuple[str, ...]) -> Path:
    """Return the `--target-dir` value from a diff argv."""
    return Path(argv[argv.index("--target-dir") + 1])


def _set_home(monkeypatch: pytest.MonkeyPatch, home: Path) -> None:
    """Point both POSIX and Windows home resolution at *home*."""
    home.mkdir(parents=True)
    monkeypatch.setenv("HOME", str(home))
    monkeypatch.setenv("USERPROFILE", str(home))


def test_published_diff_separates_feature_selections(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Different feature selections get different directories outside *root*."""
    root = tmp_path / "repository"
    root.mkdir()
    xdg = tmp_path / "xdg-cache"
    monkeypatch.setenv("XDG_CACHE_HOME", str(xdg))
    first_argv = _invocation(root).diff_argv()
    second_argv = _invocation(root, features=("diagnostics",)).diff_argv()
    first = _target_dir(first_argv)
    second = _target_dir(second_argv)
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
    monkeypatch: pytest.MonkeyPatch,
    xdg_mode: str,
) -> None:
    """A relative or in-workspace XDG setting falls back outside the workspace."""
    root = tmp_path / "repository"
    root.mkdir()
    home = tmp_path / "home"
    _set_home(monkeypatch, home)
    match xdg_mode:
        case "inside-workspace":
            monkeypatch.setenv("XDG_CACHE_HOME", str(root / "cache"))
        case "relative":
            monkeypatch.setenv("XDG_CACHE_HOME", "relative-cache")
        case _:
            monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    target = _target_dir(_invocation(root).diff_argv())
    assert target.is_absolute(), "the fallback target directory must be absolute"
    assert target.is_relative_to(home / ".cache" / "rstest-bdd-public-api"), (
        "an unusable XDG cache root must fall back to the home cache"
    )
    assert not target.is_relative_to(root), (
        "the fallback cache must stay outside the workspace"
    )


def test_home_cache_inside_workspace_is_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A home cache inside the workspace is not silently accepted."""
    root = tmp_path / "repository"
    root.mkdir()
    _set_home(monkeypatch, root / "home")
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    invocation = _invocation(root)
    with pytest.raises(PublishedTargetDirectoryError, match="outside the workspace"):
        invocation.published_target_dir()
    with pytest.raises(CommandError) as raised:
        invocation.diff_argv()
    assert raised.value.outcome == "could not choose a published build directory", (
        "the command error must name the cache-directory problem"
    )
    assert "XDG_CACHE_HOME" in raised.value.stderr, (
        "the error must name the environment variable that can fix it"
    )


def test_relative_home_cache_is_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A relative home path cannot yield an absolute cache outside the workspace."""
    root = tmp_path / "repository"
    root.mkdir()
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    monkeypatch.setattr(Path, "home", staticmethod(lambda: Path("relative-home")))
    with pytest.raises(PublishedTargetDirectoryError, match="not an absolute path"):
        _invocation(root).published_target_dir()


def test_xdg_cache_target_inside_workspace_is_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An XDG root whose published leaf lands in the workspace is skipped."""
    root = tmp_path / "rstest-bdd-public-api"
    root.mkdir()
    home = tmp_path / "home"
    _set_home(monkeypatch, home)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    target = _target_dir(_invocation(root).diff_argv())
    assert target.is_relative_to(home / ".cache" / "rstest-bdd-public-api"), (
        "a cache root whose leaf is inside the workspace must not be used"
    )
    assert not target.is_relative_to(root), "the chosen target must stay outside"


def test_home_cache_target_inside_workspace_is_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A home cache whose published leaf lands in the workspace is refused."""
    home = tmp_path / "home"
    _set_home(monkeypatch, home)
    root = home / ".cache" / "rstest-bdd-public-api"
    root.mkdir(parents=True)
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    with pytest.raises(PublishedTargetDirectoryError, match="outside the workspace"):
        _invocation(root).published_target_dir()


def test_a_cache_leaf_symlink_into_the_workspace_is_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A symlinked published leaf resolving into the workspace is refused."""
    workspace = tmp_path / "repository"
    workspace.mkdir()
    home = tmp_path / "home"
    _set_home(monkeypatch, home)
    cache = home / ".cache"
    cache.mkdir()
    try:
        (cache / "rstest-bdd-public-api").symlink_to(
            workspace, target_is_directory=True
        )
    except (OSError, NotImplementedError) as error:
        pytest.skip(f"this platform cannot create directory symlinks: {error}")
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)
    with pytest.raises(PublishedTargetDirectoryError, match="outside the workspace"):
        _invocation(workspace).published_target_dir()


def test_unavailable_home_reports_a_cache_directory_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An unavailable home directory becomes a named gate failure, not a crash."""
    root = tmp_path / "repository"
    root.mkdir()
    monkeypatch.delenv("XDG_CACHE_HOME", raising=False)

    def unavailable_home() -> Path:
        """Simulate an environment with no resolvable home directory."""
        message = "no home directory"
        raise RuntimeError(message)

    monkeypatch.setattr(Path, "home", staticmethod(unavailable_home))
    invocation = _invocation(root)
    with pytest.raises(PublishedTargetDirectoryError, match="home directory is"):
        invocation.published_target_dir()
    with pytest.raises(CommandError) as raised:
        invocation.diff_argv()
    assert raised.value.outcome == "could not choose a published build directory", (
        "an unavailable home must map to the cache-directory outcome"
    )
    assert "XDG_CACHE_HOME" in raised.value.stderr, (
        "the failure must tell the operator to set XDG_CACHE_HOME"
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
