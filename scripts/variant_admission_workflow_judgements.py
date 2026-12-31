"""What each step of the variant-admission cold-path validation must mean.

The driver in ``check_variant_admission_workflow`` runs the steps against an
isolated target root; this module judges their outcomes. The split lets every
judgement be unit-tested with plain result objects, without a Cargo build or a
minute-scale wait.

The command-boundary report is the whole point of the check. A step's output
always carries the outer ``cargo`` or ``cargo-nextest`` compilation of the test
binary, which is not fixture compilation; only the variant-admission binary's
fixture command helper writes to the report, so a count of report lines says
what the fixture helper did and nothing about the outer build.
"""

import re
import typing as typ

from prepared_fixture_step import (
    VARIANT_ADMISSION_LINE,
    VARIANT_ADMISSION_MARKER,
)
from variant_admission_workflow_report import (
    CommandReport,
    fixture_builds,
    fixture_cleans,
    read_reports,
)
from variant_admission_workflow_step import (
    FOCUSED_REMEDY,
    PREPARATION_CASE,
)

if typ.TYPE_CHECKING:
    import subprocess
    from pathlib import Path

__all__ = [
    "StepFailureError",
    "expect_assertion_pass_without_commands",
    "expect_preparation_commands",
    "expect_refusal",
    "parse_report_lines",
]


class StepFailureError(Exception):
    """A validation step produced the wrong outcome."""


def parse_report_lines(text: str) -> list[CommandReport]:
    """Parse command-boundary report *text* into typed reports.

    A line that does not match the report grammar is skipped rather than
    guessed at: the grammar is the contract with the Rust writer, and a
    malformed line cannot be counted as a fixture command.

    Parameters
    ----------
    text : str
        The report file's contents.

    Returns
    -------
    list[CommandReport]
        The well-formed report lines, in order.
    """
    reports: list[CommandReport] = []
    for line in text.splitlines():
        match = VARIANT_ADMISSION_LINE.search(line)
        if match is None:
            continue
        reports.append(
            CommandReport(
                step=match.group(1),
                verb=match.group(2),
                compiling=int(match.group(3)),
            )
        )
    return reports


def expect_refusal(
    result: subprocess.CompletedProcess[str],
    *,
    remedy: str = FOCUSED_REMEDY,
) -> None:
    """Require *result* to fail and name *remedy*.

    Parameters
    ----------
    result : subprocess.CompletedProcess[str]
        A run that was expected to refuse.
    remedy : str
        The preparation command the refusal must name.

    Raises
    ------
    StepFailureError
        If the run passed, selected no tests, or failed without the remedy.
    """
    combined = strip_ansi(f"{result.stdout}\n{result.stderr}")
    if "no tests to run" in combined:
        msg = (
            "the filter selected no tests (`no tests to run`), so a drifted "
            f"filter would masquerade as a refusal. Output:\n{combined}"
        )
        raise StepFailureError(msg)
    if result.returncode == 0:
        msg = (
            "an assertion-only run passed against an unprepared or damaged "
            f"preparation, so the gate did not refuse. Output:\n{combined}"
        )
        raise StepFailureError(msg)
    if remedy not in combined:
        msg = (
            f"the run refused, but did not name `{remedy}`, so a reader is "
            f"left without the remedy. Output:\n{combined}"
        )
        raise StepFailureError(msg)


def _reports_since(
    target_dir: Path,
    before: int,
) -> tuple[list[CommandReport], list[CommandReport]]:
    """Split reports into the lines added by this run and earlier lines."""
    reports = read_reports(target_dir)
    return reports[before:], reports[:before]


def expect_preparation_commands(
    result: subprocess.CompletedProcess[str],
    *,
    target_dir: Path,
    reports_before: int,
) -> int:
    """Require *result* to be a preparation that ran the real fixture commands.

    The shared-profile experiment contributes two preparation builds and a
    direct rebuild; the clean control contributes a preparation build, a
    ``cargo clean -p`` and a direct rebuild; the stamp refresh after
    invalidation contributes one more preparation build. The two deliberate
    rebuilds must report compiling units, which is what proves the forced
    recompiles happened in the hook rather than being optimized away.

    Parameters
    ----------
    result : subprocess.CompletedProcess[str]
        The focused preparation step.
    target_dir : Path
        The isolated target root holding the report.
    reports_before : int
        How many report lines existed before the step started.

    Returns
    -------
    int
        The number of report lines now present, for the next step's baseline.

    Raises
    ------
    StepFailureError
        If the preparation failed, did not run the expected fixture commands,
        or did not report its preparation case passing.
    """
    combined = f"{result.stdout}\n{result.stderr}"
    if result.returncode != 0:
        msg = f"the preparation step failed:\n{combined}"
        raise StepFailureError(msg)
    unreported = _unreported_cases(combined, (PREPARATION_CASE,))
    if unreported:
        msg = (
            f"the preparation step exited zero but reported no passing line "
            f"for {PREPARATION_CASE}. Output:\n{combined}"
        )
        raise StepFailureError(msg)
    added, _ = _reports_since(target_dir, reports_before)
    _require_preparation_shape(added)
    return reports_before + len(added)


def _require_preparation_shape(added: list[CommandReport]) -> None:
    """Require *added* reports to hold the preparation's fixture commands.

    The shared-profile experiment contributes two preparation builds and a
    direct ``first-rebuild``; the clean control contributes an eviction
    preparation build, one ``cargo clean -p`` and a direct ``control-rebuild``;
    the stamp refresh after invalidation adds one more preparation build, six
    builds in all. Both deliberate rebuilds must report compiling units.

    Raises
    ------
    StepFailureError
        If any required command is missing or carries the wrong count.
    """
    builds = fixture_builds(added)
    cleans = fixture_cleans(added)
    _require_minimum_builds(builds, added)
    _require_single_clean(cleans, added)
    compiling_steps = [report.step for report in builds if report.compiling > 0]
    rebuild_descriptions = {
        "first-rebuild": (
            "the shared-profile experiment must rebuild the evicted variant "
            "and compile units"
        ),
        "control-rebuild": (
            "the clean control must rebuild after `cargo clean -p` and compile units"
        ),
    }
    for step, description in rebuild_descriptions.items():
        if step not in compiling_steps:
            msg = f"{description}; compiling steps were {compiling_steps}"
            raise StepFailureError(msg)
    if not any(report.step.startswith("prepare-") for report in builds):
        msg = (
            "the preparation must record its preparation builds through the "
            f"fixture helper; steps were {[r.step for r in builds]}"
        )
        raise StepFailureError(msg)


def _require_minimum_builds(
    builds: list[CommandReport], added: list[CommandReport]
) -> None:
    """Require at least six fixture builds among *added* reports.

    Five builds would be satisfied by a preparation that skipped the stamp
    refresh after invalidation, which is one of the six documented fixture
    builds.

    Raises
    ------
    StepFailureError
        If fewer than six fixture builds were recorded.
    """
    minimum_builds = 6
    if len(builds) < minimum_builds:
        msg = (
            f"the preparation ran only {len(builds)} fixture build commands, "
            f"expected at least six: {added}"
        )
        raise StepFailureError(msg)


def _require_single_clean(
    cleans: list[CommandReport], added: list[CommandReport]
) -> None:
    """Require exactly one ``cargo clean -p`` among *added* reports."""
    if len(cleans) != 1:
        msg = (
            f"the preparation must run exactly one `cargo clean -p`, got "
            f"{len(cleans)}: {added}"
        )
        raise StepFailureError(msg)


#: ANSI select/erase sequences that colour a runner's output.
_ANSI_SEQUENCE = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def strip_ansi(text: str) -> str:
    """Remove ANSI colour sequences from *text*.

    A runner may colour its output when ``CARGO_TERM_COLOR=always`` is set in
    the ambient environment, which the driver preserves. The passing-line
    patterns are matched against plain text, so a coloured line is normalized
    first rather than treated as missing.

    Parameters
    ----------
    text : str
        Captured output.

    Returns
    -------
    str
        The output with escape sequences removed.
    """
    return _ANSI_SEQUENCE.sub("", text)


def _passing_line_formats(name: str) -> tuple[re.Pattern[str], ...]:
    """Return the nextest and libtest passing-line patterns for *name*.

    Nextest prints ``PASS [   0.1s] ( 1/2) binary_id case``; libtest prints
    ``test case ... ok``. Each pattern anchors the case name and the outcome
    to the end of the line, so a longer or suffixed name cannot satisfy a
    shorter case's check and a ``FAILED`` line never counts.

    Returns
    -------
    tuple[re.Pattern[str], ...]
        The nextest pattern followed by the libtest pattern.
    """
    escaped = re.escape(name)
    return (
        re.compile(rf"\bPASS\b[^\n]*\s{escaped}\s*$", re.MULTILINE),
        re.compile(rf"^test {escaped} \.\.\. ok\s*$", re.MULTILINE),
    )


def _unreported_cases(combined: str, expected_cases: tuple[str, ...]) -> list[str]:
    """Return the cases in *expected_cases* with no passing line in *combined*.

    A case counts as passed when *combined* holds either a nextest ``PASS``
    line or a libtest ``... ok`` line for exactly that name.

    Returns
    -------
    list[str]
        The cases with no passing line, in the order given.
    """
    plain = strip_ansi(combined)
    return [
        name
        for name in expected_cases
        if not any(
            pattern.search(plain) is not None for pattern in _passing_line_formats(name)
        )
    ]


def expect_assertion_pass_without_commands(
    result: subprocess.CompletedProcess[str],
    *,
    target_dir: Path,
    reports_before: int,
    expected_passes: tuple[str, ...] | None = None,
) -> None:
    """Require an assertion-only run to pass without fixture commands.

    Parameters
    ----------
    result : subprocess.CompletedProcess[str]
        The assertion-only run, which must pass.
    target_dir : Path
        The isolated target root holding the report.
    reports_before : int
        How many report lines existed before the run.
    expected_passes : tuple[str, ...] | None
        Cases that must have a passing line in the output. A zero exit only
        shows that some selected test ran, so an assertion route passes this
        tuple and a preparation reuse step, whose output has no passing
        assertion lines, leaves it as None.

    Raises
    ------
    StepFailureError
        If the run failed, appended any fixture build or clean command, or
        produced no passing line for an expected case.
    """
    combined = f"{result.stdout}\n{result.stderr}"
    if result.returncode != 0:
        msg = f"an assertion-only run failed:\n{combined}"
        raise StepFailureError(msg)
    added, _ = _reports_since(target_dir, reports_before)
    if added:
        msg = (
            "an assertion-only run must perform zero fixture builds or "
            f"cleans, but recorded {added}"
        )
        raise StepFailureError(msg)
    if expected_passes is not None:
        missing = _unreported_cases(combined, expected_passes)
        if missing:
            msg = (
                f"the run passed but reported no passing line for {missing}, "
                f"so a missing or renamed assertion case went unnoticed. "
                f"Output:\n{combined}"
            )
            raise StepFailureError(msg)


def reports_text(reports: list[CommandReport]) -> str:
    """Render reports in the on-disk grammar, for tests and diagnostics.

    Parameters
    ----------
    reports : list[CommandReport]
        The reports to render.

    Returns
    -------
    str
        One on-disk report line per report, in order.
    """
    return "".join(
        f"{VARIANT_ADMISSION_MARKER} step={report.step} verb={report.verb} "
        f"compiling={report.compiling}\n"
        for report in reports
    )
