"""Tests for the portable cargo stand-in's launcher escaping.

The gate's real-child tests place the stand-in under a temporary directory,
which can contain characters the shell or `cmd.exe` would otherwise expand.
These tests pin the escaping of both launcher formats on every host and run a
real launcher whose program lives under a directory holding expansion
characters.
"""

import json
import os
import shlex
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs a fixed local launcher; no shell.
import sys
from pathlib import Path

from public_api_cargo_stand_in import (
    posix_launcher,
    windows_launcher,
    write_cargo_stand_in,
)

ARGV_PROGRAM = "import json, sys\nprint(json.dumps(sys.argv[1:]))\n"


def test_posix_launcher_quotes_expansion_characters(tmp_path: Path) -> None:
    """A path with `$` and backticks is single-quoted, and arguments forward."""
    program = tmp_path / "$gate `tick`" / "cargo-stand-in.py"
    executable = "/opt/$python/bin/python"
    template = posix_launcher(executable, program)
    expected = (
        f'#!/bin/sh\nexec {shlex.quote(executable)} {shlex.quote(str(program))} "$@"\n'
    )
    assert template == expected, (
        "the POSIX launcher must quote both paths and forward arguments"
    )


def test_windows_launcher_doubles_percent_signs() -> None:
    """Literal `%` in either Windows path cannot expand as an environment name."""
    template = windows_launcher(
        r"C:\Program%Files\python.exe",
        Path(r"C:\tmp\%NAME%\cargo-stand-in.py"),
    )
    assert template.startswith("@echo off\r\n"), "the batch file disables echo"
    assert r'"C:\Program%%Files\python.exe"' in template, (
        "the interpreter path must have its percent signs doubled"
    )
    assert r'"C:\tmp\%%NAME%%\cargo-stand-in.py"' in template, (
        "the program path must have its percent signs doubled"
    )
    assert template.endswith(" %*\r\n"), (
        "the launcher must keep forwarding the caller's arguments"
    )


def test_launcher_runs_from_a_directory_with_expansion_characters(
    tmp_path: Path,
) -> None:
    """The real launcher reaches the exact program and forwards arguments."""
    directory = tmp_path / "$gate 'quoted' `tick` %NAME% & tests"
    directory.mkdir()
    if os.name == "nt":
        # Starting a `.cmd` from a path containing `%NAME%` lets cmd expand the
        # path before the file opens, so put only the program under it.
        launcher_directory = tmp_path / "launcher"
        launcher_directory.mkdir()
        program = directory / "cargo-stand-in.py"
        program.write_text(ARGV_PROGRAM, encoding="utf-8")
        launcher = launcher_directory / "cargo.cmd"
        launcher.write_text(windows_launcher(sys.executable, program), encoding="utf-8")
    else:
        launcher = write_cargo_stand_in(directory, ARGV_PROGRAM)
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the argv is this test's own launcher.
        [str(launcher), "first", "two words"],
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 0, (
        f"the launcher must start the program; stderr was {result.stderr!r}"
    )
    assert json.loads(result.stdout) == ["first", "two words"], (
        "both paths must be literal and the arguments must reach the program"
    )
