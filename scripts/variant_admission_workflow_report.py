"""The command-boundary report of the variant-admission cold-path check.

The variant-admission binary appends one marked line per fixture Cargo
invocation to the file named by ``RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT``.
This module defines the parsed shape and the reader; the step module owns
starting the commands and handing them the report path.

Each fixture command files a ``started`` line before the bounded wait and a
``finished`` line carrying its observed ``Compiling`` count once the command
returns. An interrupted command therefore leaves its attempt behind without a
completion, so a report showing no started line proves no command was even
attempted.
"""

import typing as typ

from prepared_fixture_step import VARIANT_ADMISSION_LINE, VARIANT_ADMISSION_MARKER

if typ.TYPE_CHECKING:
    from pathlib import Path

#: The file name inside the isolated target root the reports are appended to.
REPORT_NAME = "variant-admission-commands.txt"

#: A fixture command was about to be spawned; filed before the bounded wait.
PHASE_STARTED = "started"

#: The fixture command returned; a ``Compiling`` count is present.
PHASE_FINISHED = "finished"


class CommandReport(typ.NamedTuple):
    """One line of the command-boundary report.

    Attributes
    ----------
    step : str
        Which experiment or preparation step filed the line.
    verb : str
        The ``cargo`` subcommand: ``build``, ``clean`` or ``test``.
    phase : str
        ``started`` for an attempt, ``finished`` for a returned command.
    compiling : int | None
        The number of ``Compiling`` lines the command observed, present only on
        a ``finished`` line.
    """

    step: str
    verb: str
    phase: str
    compiling: int | None


def report_path(target_dir: Path) -> Path:
    """Return the file the variant-admission command reports are appended to.

    Parameters
    ----------
    target_dir : Path
        The isolated target root shared by every step.

    Returns
    -------
    Path
        The report path inside *target_dir*, removed with the tree.
    """
    return target_dir / REPORT_NAME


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
                step=match.group("step"),
                verb=match.group("verb"),
                phase=PHASE_STARTED if match.group("started") else PHASE_FINISHED,
                compiling=(
                    int(match.group("compiling")) if match.group("compiling") else None
                ),
            )
        )
    return reports


def read_reports(target_dir: Path) -> list[CommandReport]:
    """Return the command reports recorded so far, in write order.

    Parameters
    ----------
    target_dir : Path
        The isolated target root.

    Returns
    -------
    list[CommandReport]
        Every valid line; a missing file yields an empty list.
    """
    try:
        text = report_path(target_dir).read_text(encoding="utf-8")
    except FileNotFoundError:
        return []
    return parse_report_lines(text)


def started_attempts(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture-command attempts in *reports*.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The ``started`` lines among *reports*, which an interrupted command
        leaves behind without a matching finish.
    """
    return [report for report in reports if report.phase == PHASE_STARTED]


def fixture_builds(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo build`` invocations in *reports*.

    A ``cargo clean`` is counted separately; a ``cargo metadata`` or other
    command is not a build. Only lines written by the fixture helper appear in
    the report, so outer test-binary compilation is never included. Builds are
    the ``finished`` reports of the verb: a ``started`` attempt has not
    committed any ``cargo build``, and only a finished build carries the count.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The finished build invocations among *reports*.
    """
    return [
        report
        for report in reports
        if report.verb == "build" and report.phase == PHASE_FINISHED
    ]


def fixture_cleans(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo clean`` invocations in *reports*.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The finished clean invocations among *reports*.
    """
    return [
        report
        for report in reports
        if report.verb == "clean" and report.phase == PHASE_FINISHED
    ]


def _report_line(report: CommandReport) -> str:
    """Render one report in the on-disk grammar."""
    head = (
        f"{VARIANT_ADMISSION_MARKER} step={report.step} verb={report.verb} "
        f"phase={report.phase}"
    )
    if report.phase == PHASE_STARTED:
        return f"{head}\n"
    return f"{head} compiling={report.compiling}\n"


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
    return "".join(_report_line(report) for report in reports)
