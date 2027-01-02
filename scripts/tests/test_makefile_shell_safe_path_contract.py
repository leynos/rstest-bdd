r"""Contract tests for the Makefile's shell-safe UV executable resolution.

Make recipes run under a POSIX shell, which cannot read a drive-qualified
Windows path. When ``setup-uv`` prepends a native Windows directory to
``PATH``, ``command -v uv`` returns a path such as
``C:\\hostedtoolcache\\windows\\uv\\uv.exe``, and the recipe shell strips the
backslashes and reports the command not found. ``shell_safe_path`` converts
only drive-qualified paths, through ``cygpath`` when present and the MSYS
``/drive/...`` namespace otherwise, leaving POSIX paths untouched.

Run via the ``scripts/tests`` suite that ``make test`` executes.
"""

import os
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the trusted repository Makefile with a fixed probe.
from pathlib import Path

from hypothesis import given, settings
from hypothesis import strategies as st
from makefile_contract_support import (
    is_native_windows_path,
    make_executable,
    msys_unix_path,
)

REPO_ROOT = Path(__file__).resolve().parents[2]

#: A probe makefile that includes the repository Makefile and prints the
#: shell-safe rendering of a caller-supplied path or the resolved tool command.
#: The include is relative because the probe runs with the repository root as
#: its working directory, keeping the probe free of drive-qualified paths.
_PROBE = """\
include Makefile
print-path:
\t@printf '%s\\n' '$(call shell_safe_path,$(PROBE_PATH))'
print-uv:
\t@printf '%s\\n' '$(UV)'
print-uvx:
\t@printf '%s\\n' '$(UVX)'
print-paths:
\t@printf '%s\\n' $(foreach entry,$(PROBE_PATHS),'$(call shell_safe_path,$(entry))')
"""

#: The POSIX path a drive-qualified path converts to when `cygpath` is absent.
WINDOWS_DRIVE_PATH = r"C:\Tools\uv.exe"
WINDOWS_FORWARD_PATH = "C:/Tools/uv.exe"

#: Generated drive-qualified paths, and paths that are not drive-qualified.
#: Both alphabets exclude spaces, quotes, commas, and Make metacharacters so the
#: batched probe command line stays a single shell word per path.
DRIVE_QUALIFIED_PATH = st.from_regex(
    r"[A-Za-z]:[\\/][A-Za-z0-9._-]+(?:[\\/][A-Za-z0-9._-]+)*", fullmatch=True
)
POSIX_PATH = st.from_regex(r"[A-Za-z0-9._-][A-Za-z0-9._/-]*", fullmatch=True)


def _run_probe(
    target: str,
    *assignments: str,
    environment: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run one probe target against the repository Makefile.

    Parameters
    ----------
    target : str
        The probe target to run.
    *assignments : str
        Command-line variable assignments for Make.
    environment : dict[str, str] | None
        The child environment, or ``None`` to inherit the ambient one.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The completed make run with captured output.
    """
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed probe against the trusted Makefile.
        [
            make_executable(),
            "--no-print-directory",
            "-f",
            "-",
            target,
            *assignments,
        ],
        cwd=REPO_ROOT,
        env=environment,
        input=_PROBE,
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )


def _expected_posix(path: str) -> str:
    """Return the POSIX path the recipe shell must receive for *path*."""
    cygpath = shutil.which("cygpath")
    if cygpath is None:
        return msys_unix_path(path)
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - cygpath comes from the active shell environment.
        [cygpath, "--unix", path],
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 0, result.stderr
    return result.stdout.strip()


def _tool_environment() -> dict[str, str]:
    """Return the ambient environment without inherited tool overrides."""
    environment = os.environ.copy()
    for key in ("UV", "UVX", "MAKEFLAGS", "MAKEOVERRIDES"):
        environment.pop(key, None)
    return environment


def _expected_tool_path(name: str) -> str:
    """Return the path Make's default resolution yields *name* on this host."""
    resolved = shutil.which(name)
    candidate = resolved or str(Path.home() / ".local" / "bin" / name)
    if is_native_windows_path(candidate):
        return _expected_posix(candidate)
    return candidate


def _normalize_tool_path(path: str) -> str:
    """Return *path* without Windows' case-insensitive `.exe` suffix."""
    # `shutil.which` keeps the suffix PATHEXT supplies, while the MSYS shell
    # resolves the same executable without it; compare through the stem. Do not
    # route the path through `Path`: on Windows it would rewrite the POSIX-style
    # `/c/...` path the recipe shell receives into backslashes.
    if path.lower().endswith(".exe"):
        return path[: -len(".exe")]
    return path


def _expected_probe_path(path: str) -> str:
    """Return the path the Makefile's helper makes *path* on this host."""
    return _expected_posix(path) if is_native_windows_path(path) else path


def test_posix_paths_pass_through_unchanged() -> None:
    """A POSIX path is handed to the recipe shell exactly as given."""
    result = _run_probe("print-path", "PROBE_PATH=/usr/bin/uv")

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "/usr/bin/uv", result.stdout


def test_drive_qualified_paths_are_converted_for_the_recipe_shell() -> None:
    """Drive-qualified paths become readable by the POSIX recipe shell."""
    for path in (WINDOWS_DRIVE_PATH, WINDOWS_FORWARD_PATH):
        result = _run_probe("print-path", f"PROBE_PATH={path}")

        assert result.returncode == 0, result.stderr
        assert result.stdout.strip() == _expected_posix(path), result.stdout


def test_uv_and_uvx_defaults_resolve_through_the_shell_safe_helper() -> None:
    """Automatic resolution of both tool variables yields a POSIX-shell path."""
    environment = _tool_environment()
    for target, name in (("print-uv", "uv"), ("print-uvx", "uvx")):
        result = _run_probe(target, environment=environment)

        assert result.returncode == 0, result.stderr
        expected = _expected_tool_path(name)
        assert _normalize_tool_path(result.stdout.strip()) == _normalize_tool_path(
            expected
        ), f"{name} should resolve to the shell-safe tool path, got {result.stdout!r}"


def test_a_command_line_uv_override_still_wins() -> None:
    """An explicit UV= override bypasses discovery without alteration."""
    result = _run_probe("print-uv", "UV=/example/uv")

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "/example/uv", result.stdout


def test_an_inherited_uv_value_is_made_shell_safe() -> None:
    """A UV supplied by the environment still reaches the shell POSIX-safe."""
    for name, target in (("UV", "print-uv"), ("UVX", "print-uvx")):
        environment = _tool_environment()
        environment[name] = WINDOWS_DRIVE_PATH
        result = _run_probe(target, environment=environment)

        assert result.returncode == 0, result.stderr
        assert result.stdout.strip() == _expected_probe_path(WINDOWS_DRIVE_PATH), (
            f"an inherited {name} must be converted for the recipe shell, "
            f"got {result.stdout!r}"
        )


@given(path=DRIVE_QUALIFIED_PATH)
@settings(deadline=None, max_examples=25)
def test_generated_drive_qualified_paths_are_converted(path: str) -> None:
    """Every generated drive-qualified path becomes POSIX-shell safe."""
    rendered = _run_probe(
        "print-paths",
        environment={**_tool_environment(), "PROBE_PATHS": path},
    )

    assert rendered.returncode == 0, rendered.stderr
    assert rendered.stdout.strip() == _expected_posix(path), (
        f"{path!r} should convert to {_expected_posix(path)!r}"
    )


@given(path=POSIX_PATH)
@settings(deadline=None, max_examples=25)
def test_generated_posix_paths_pass_through_unchanged(path: str) -> None:
    """Every generated non-drive path reaches the recipe shell unchanged."""
    rendered = _run_probe(
        "print-paths",
        environment={**_tool_environment(), "PROBE_PATHS": path},
    )

    assert rendered.returncode == 0, rendered.stderr
    assert rendered.stdout.strip() == path, (
        f"{path!r} must pass through unchanged, got {rendered.stdout!r}"
    )
