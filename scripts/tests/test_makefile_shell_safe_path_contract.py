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

import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the trusted repository Makefile with a fixed probe.
from pathlib import Path

from makefile_contract_support import MAKEFILE, make_executable, msys_unix_path

REPO_ROOT = Path(__file__).resolve().parents[2]

#: A probe makefile that includes the repository Makefile and prints the
#: shell-safe rendering of a caller-supplied path or the resolved UV command.
#: The include is relative because the probe runs with the repository root as
#: its working directory, keeping the probe free of drive-qualified paths.
_PROBE = """\
include Makefile
print-path:
\t@printf '%s\\n' '$(call shell_safe_path,$(PROBE_PATH))'
print-uv:
\t@printf '%s\\n' '$(UV)'
"""

#: The POSIX path a drive-qualified path converts to when `cygpath` is absent.
WINDOWS_DRIVE_PATH = r"C:\Tools\uv.exe"
WINDOWS_FORWARD_PATH = "C:/Tools/uv.exe"


def _run_probe(target: str, *assignments: str) -> subprocess.CompletedProcess[str]:
    """Run one probe target against the repository Makefile.

    Parameters
    ----------
    target : str
        The probe target to run.
    *assignments : str
        Command-line variable assignments for Make.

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


def test_uv_and_uvx_resolve_through_the_shell_safe_helper() -> None:
    """Both tool variables pass their resolved command through the helper."""
    makefile = MAKEFILE.read_text(encoding="utf-8")

    assert (
        "UV ?= $(call shell_safe_path,$(or $(shell command -v uv 2>/dev/null),"
        "$(HOME)/.local/bin/uv))"
    ) in makefile, "UV must pass its resolved path through shell_safe_path"
    assert (
        "UVX ?= $(call shell_safe_path,$(or $(shell command -v uvx 2>/dev/null),"
        "$(HOME)/.local/bin/uvx))"
    ) in makefile, "UVX must pass its resolved path through shell_safe_path"


def test_a_command_line_uv_override_still_wins() -> None:
    """An explicit UV= override bypasses discovery without alteration."""
    result = _run_probe("print-uv", "UV=/example/uv")

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == "/example/uv", result.stdout
