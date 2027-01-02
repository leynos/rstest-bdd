"""Shared readers for the Makefile contract tests.

The ``prepare-nested-fixtures`` and ``nextest-run`` contracts both need to
read a target's recipe, and the preparation-routing contract expands the
Makefile with ``--dry-run`` to observe what the recursive calls receive.
Keeping those readers here gives the test modules one definition of "the
recipe" and one bound on the subprocess, rather than a copy each that can
drift apart.

This module is test support: it holds no tests, and the assertion failures it
raises are the diagnostic channel the surrounding tests expect.
"""

import dataclasses as dc
import ntpath
import re
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - invokes the trusted repository Makefile with fixed arguments.
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPO_ROOT / "Makefile"

#: The target that prepares the nested-Cargo fixture trees.
TARGET = "prepare-nested-fixtures"

#: The target that runs the end-to-end workflow driver.
DRIVER = "check-prepared-fixture-workflow"

#: The target whose two timed passes the preparation exists to serve.
SUITE = "test"

#: The environment assignment both halves of the policy must share.
PINNED_FLAGS = 'RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)"'

#: The profile token every timed nextest pass must keep.
LOCAL_PROFILE = "--profile local "

#: The profile token the opt-in warm-up selects.
DEEP_QUEUE_PROFILE = "--profile local-deep-queue "

#: The Make variable that opts the preparation pass into the deeper ceilings.
DEEP_QUEUE_OPT_IN = "DEEP_QUEUE_PREPARE=1"

#: The anchored filter that selects the preparation tests.
PREPARATION_FILTER = "-E 'test(/nested_fixture_preparation$/)'"

#: The command-local marker that activates the variant-admission preparation hook.
PREPARATION_MARKER = "RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1"

#: A target-specific variable assignment, such as
#: ``test: export RECEIPT := path``. It shares the ``target:`` prefix with the
#: rule that follows it, so recipe discovery must skip it.
_TARGET_VARIABLE = re.compile(
    r"^[A-Za-z0-9_./%$-]+:[ \t]+(?:export[ \t]+)?"
    r"[A-Za-z_][A-Za-z0-9_]*[ \t]*(?:::=|::=|:=|\?=|\+=|!=|=)"
)


def _is_target_variable(line: str) -> bool:
    """Return whether *line* assigns a target-specific Make variable."""
    return bool(_TARGET_VARIABLE.match(line))


def make_variable_with_continuations(name: str) -> str:
    """Return a Makefile variable value, joining continuation lines."""
    text = MAKEFILE.read_text(encoding="utf-8")
    match = re.search(
        rf"^{re.escape(name)}\s*(?:\?=|:=|=)\s*(?P<value>(?:.*\\\n)*.*)$",
        text,
        flags=re.MULTILINE,
    )
    assert match is not None, f"{name} should be assigned in the Makefile"
    return " ".join(match.group("value").replace("\\\n", " ").split())


def recipe(target: str) -> list[str]:
    """Return the recipe lines of *target* in the repository Makefile.

    Parameters
    ----------
    target : str
        The Makefile target whose recipe lines are returned.

    Returns
    -------
    list[str]
        The tab-indented recipe lines, without their leading tab. An absent or
        duplicated *target* fails the calling test with a message naming it
        rather than returning.
    """
    lines = MAKEFILE.read_text(encoding="utf-8").splitlines()
    starts = [
        index
        for index, line in enumerate(lines)
        if line.startswith(f"{target}:") and not _is_target_variable(line)
    ]
    assert len(starts) == 1, f"expected exactly one {target} target, got {starts!r}"
    start = starts[0] + 1
    end = start
    while end < len(lines) and lines[end].startswith("\t"):
        end += 1
    return [line.removeprefix("\t") for line in lines[start:end]]


def dry_run(target: str, *assignments: str) -> list[str]:
    """Return the recipe lines Make would run for *target*.

    Parameters
    ----------
    target : str
        The Makefile target to expand.
    *assignments : str
        Command-line variable assignments, such as ``DEEP_QUEUE_PREPARE=1``.
        They are passed verbatim, so the recursive calls ``make test`` makes
        receive them through ``MAKEFLAGS`` exactly as a real run would.

    Returns
    -------
    list[str]
        The expanded recipe, one line per output line. ``--dry-run`` reaches
        recursive ``$(MAKE)`` invocations, so a target that prepares fixtures
        twice prints both substitutions.

    Notes
    -----
    A nonzero status fails the calling test: a dry run that cannot parse the
    Makefile must be reported rather than read as an empty routing table. The
    subprocess is bounded so a pathological Makefile cannot hang the suite.
    """
    executable = shutil.which("make")
    assert executable is not None, "make must be available to expand the recipes"
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Make executable is trusted and the argv is fixed.
        [executable, "--no-print-directory", "--dry-run", target, *assignments],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
        timeout=120,
    )
    assert result.returncode == 0, (
        f"make --dry-run {target} {' '.join(assignments)} failed with "
        f"{result.returncode}: {result.stderr}"
    )
    return result.stdout.splitlines()


@dc.dataclass(frozen=True, slots=True)
class RecipeShellEnvironment:
    """The Make executable and shell that evaluate a target recipe."""

    make_executable: str
    recipe_shell: str
    cygpath: str | None


def make_executable() -> str:
    """Return the absolute Make executable used by integration tests."""
    executable = shutil.which("make")
    assert executable is not None, "make executable should be available"
    return executable


def recipe_shell_environment() -> RecipeShellEnvironment:
    """Discover the shell that the selected Make uses for its recipes."""
    executable = make_executable()
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Make executable is trusted.
        [executable, "--no-print-directory", "-f", "-", "print-recipe-shell"],
        cwd=REPO_ROOT,
        input='print-recipe-shell:\n\t@printf "%s\\n" "$(SHELL)"\n',
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 0, result.stderr
    return RecipeShellEnvironment(
        make_executable=executable,
        recipe_shell=result.stdout.strip(),
        cygpath=shutil.which("cygpath"),
    )


def is_posix_hosted_windows_shell(environment: RecipeShellEnvironment) -> bool:
    """Return whether MinGW/MSYS Make delegates recipes to a POSIX shell."""
    return environment.make_executable.lower().endswith(
        ".exe"
    ) and environment.recipe_shell.startswith("/")


def is_native_windows_path(path: str) -> bool:
    """Return whether *path* uses a drive-qualified Windows path syntax."""
    drive, _ = ntpath.splitdrive(path)
    return bool(drive)


def cygpath_unix(path: str, cygpath: str) -> str:
    """Convert a Windows path to the active POSIX shell namespace."""
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - cygpath comes from the active shell environment.
        [cygpath, "--unix", path],
        text=True,
        capture_output=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 0, result.stderr
    converted = result.stdout.strip()
    assert converted, "cygpath should return a POSIX path"
    return converted


def msys_unix_path(path: str) -> str:
    """Map a drive-qualified Windows path to MSYS/MinGW's `/drive` namespace."""
    drive, tail = ntpath.splitdrive(path)
    assert drive, f"expected a drive-qualified Windows path, got {path!r}"
    unix_tail = tail.replace("\\", "/").lstrip("/")
    return f"/{drive[0].lower()}/{unix_tail}"


def shell_safe_executable_reference(
    path: Path | str,
    environment: RecipeShellEnvironment,
) -> str:
    """Return the unquoted executable reference understood by Make's shell."""
    native_path = str(path)
    if not (
        is_posix_hosted_windows_shell(environment)
        and is_native_windows_path(native_path)
    ):
        return native_path
    if environment.cygpath is not None:
        return cygpath_unix(native_path, environment.cygpath)
    return msys_unix_path(native_path)
