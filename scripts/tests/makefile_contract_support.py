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
