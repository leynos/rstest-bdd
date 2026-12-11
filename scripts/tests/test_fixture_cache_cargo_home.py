"""Tests for resolving the Cargo home the receipt records.

Cargo resolves ``CARGO_HOME`` against the directory it runs in and treats a
leading ``~`` literally. The owner runs Cargo at the repository root, so the
receipt's recorded path and the configuration discovery must use that same
directory.
"""

import typing as typ

from fixture_cache_receipt import resolve_cargo_home

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_the_cargo_home_defaults_under_home(tmp_path: Path) -> None:
    """Without CARGO_HOME, Cargo uses $HOME/.cargo."""
    home = tmp_path / "home"
    home.mkdir()

    resolved = resolve_cargo_home({"HOME": str(home)}, tmp_path)

    assert resolved == (home / ".cargo").resolve(), (
        "the default Cargo home must resolve under HOME"
    )


def test_windows_uses_userprofile_for_the_default_home(tmp_path: Path) -> None:
    r"""Cargo's Windows default is `%USERPROFILE%\.cargo`, not HOME."""
    env = {
        "HOME": str(tmp_path / "home"),
        "USERPROFILE": str(tmp_path / "profile"),
    }

    resolved = resolve_cargo_home(env, tmp_path, is_windows=True)

    assert resolved == (tmp_path / "profile" / ".cargo").resolve(), (
        "Windows must prefer USERPROFILE over HOME"
    )


def test_a_relative_cargo_home_resolves_under_the_working_directory(
    tmp_path: Path,
) -> None:
    """A relative CARGO_HOME resolves against the directory Cargo runs in."""
    resolved = resolve_cargo_home({"CARGO_HOME": "cache"}, tmp_path)

    assert resolved == (tmp_path / "cache").resolve(), (
        "a relative Cargo home must resolve under the repository root"
    )


def test_a_tilde_cargo_home_is_a_literal_directory(tmp_path: Path) -> None:
    """Cargo does not expand `~`, so the home is a literal directory name."""
    resolved = resolve_cargo_home({"CARGO_HOME": "~/cache"}, tmp_path)

    assert resolved == (tmp_path / "~" / "cache").resolve(), (
        "a leading tilde must stay literal, as Cargo treats it"
    )
