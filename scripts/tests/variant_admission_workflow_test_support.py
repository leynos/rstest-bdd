"""Shared stand-ins for the variant-admission workflow tests.

Both the judgement tests and the driver-route tests build completed steps,
report files and passing lines. Keeping those helpers here means a change to
the report shape is made once and neither test module outgrows the line
budget.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - constructs results only.
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step
from variant_admission_workflow_report import CommandReport, report_path


def a_result(
    returncode: int = 0, stderr: str = "", stdout: str = ""
) -> subprocess.CompletedProcess[str]:
    """Return a completed step carrying the given status and streams."""
    return subprocess.CompletedProcess(["step"], returncode, stdout, stderr)


def write_reports(target_dir: Path, reports: list[CommandReport]) -> None:
    """Append *reports* to the command-boundary report under *target_dir*."""
    path = report_path(target_dir)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        handle.write(judge.reports_text(reports))


def passing_lines(names: tuple[str, ...]) -> str:
    """Return nextest-style passing lines for *names*."""
    width = max(len(str(len(names))), 2)
    return "".join(
        f"        PASS [   0.005s] ({str(index).rjust(width)}/{len(names)}) "
        f"rstest-bdd-harness::variant_admission {name}\n"
        for index, name in enumerate(names, start=1)
    )


def cargo_passing_lines(names: tuple[str, ...]) -> str:
    """Return libtest-style passing lines for *names*."""
    return "".join(f"test {name} ... ok\n" for name in names)


def a_passing_preparation() -> list[CommandReport]:
    """Return the six fixture builds, one clean and both compiling rebuilds."""
    return [
        CommandReport("prepare-None", "build", 3),
        CommandReport('prepare-Some("variant-b")', "build", 2),
        CommandReport("first-rebuild", "build", 1),
        CommandReport("prepare-None", "build", 4),
        CommandReport("control-clean", "clean", 0),
        CommandReport("control-rebuild", "build", 2),
        CommandReport("prepare-None", "build", 1),
    ]


PREPARATION_PASSED = passing_lines((step.PREPARATION_CASE,))


def is_assertion_route(argv: list[str]) -> bool:
    """Return whether *argv* selects one of the assertion-only routes."""
    return argv in (
        step.nextest_run_argv(),
        step.default_nextest_argv(),
        step.plain_cargo_argv(),
    )
