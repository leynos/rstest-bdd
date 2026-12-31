"""The command-boundary report of the variant-admission cold-path check.

The variant-admission binary appends one marked line per fixture Cargo
invocation to the file named by ``RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT``.
This module defines the parsed shape and the reader; the step module owns
starting the commands and handing them the report path.
"""

import typing as typ

from prepared_fixture_step import VARIANT_ADMISSION_LINE

if typ.TYPE_CHECKING:
    from pathlib import Path

#: The file name inside the isolated target root the reports are appended to.
REPORT_NAME = "variant-admission-commands.txt"


class CommandReport(typ.NamedTuple):
    """One line of the command-boundary report.

    Attributes
    ----------
    step : str
        Which experiment or preparation step filed the line.
    verb : str
        The ``cargo`` subcommand: ``build``, ``clean`` or ``test``.
    compiling : int
        The number of ``Compiling`` lines that command observed.
    """

    step: str
    verb: str
    compiling: int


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


def fixture_builds(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo build`` invocations in *reports*.

    A ``cargo clean`` is counted separately; a ``cargo metadata`` or other
    command is not a build. Only lines written by the fixture helper appear in
    the report, so outer test-binary compilation is never included.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The build invocations among *reports*.
    """
    return [report for report in reports if report.verb == "build"]


def fixture_cleans(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo clean`` invocations in *reports*.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The clean invocations among *reports*.
    """
    return [report for report in reports if report.verb == "clean"]
