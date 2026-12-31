"""Driver-route tests for the variant-admission cold-path validation.

The driver composes the steps; a stand-in runner files fixed reports and
results so the route order, the preparation runs and the refusal positions are
checked without starting a compiler or waiting out a deadline.
"""

import sys
import typing as typ
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import check_variant_admission_workflow as driver
import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step

if typ.TYPE_CHECKING:
    import subprocess

    from variant_admission_workflow_report import CommandReport

from variant_admission_workflow_test_support import (
    PREPARATION_PASSED,
    a_passing_preparation,
    a_result,
    is_assertion_route,
    passing_lines,
    write_reports,
)


class _DriverFakeRunner:
    """A stand-in runner that records argv and files fixed reports."""

    def __init__(self, tmp_path: Path) -> None:
        """Record results under the isolated root *tmp_path*."""
        self.target_dir = tmp_path
        self.seen: list[list[str]] = []
        self.assertion_positions: list[int] = []

    def step(
        self,
        argv: list[str],
        *,
        env_overrides: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """Record *argv* and return a fixed result for the route it names."""
        del env_overrides
        self.seen.append(argv)
        if argv == step.preparation_argv():
            return self._preparation_result(self.seen.count(argv))
        if is_assertion_route(argv):
            return self._assertion_result()
        return a_result()

    def _preparation_result(self, occurrence: int) -> subprocess.CompletedProcess[str]:
        """Return the result for the *occurrence*-th preparation run."""
        if occurrence == 1:
            write_reports(self.target_dir, a_passing_preparation())
            return a_result(stdout=PREPARATION_PASSED)
        if occurrence == 2:
            return a_result(stdout=PREPARATION_PASSED)
        # Step 9 plants an unparsable configuration; the preparation fails
        # after discarding the record and records no command.
        self.target_dir.joinpath("tmp", ".variant-admission-record.json").unlink(
            missing_ok=True
        )
        return a_result(returncode=101, stderr="the key probe failed")

    def _assertion_result(self) -> subprocess.CompletedProcess[str]:
        """Return the assertion-only route's result for the current stage."""
        self.assertion_positions.append(len(self.seen))
        # The first two assertion-only runs precede preparation and must
        # refuse; the later three pass; the corrupt/missing controls at the
        # end must refuse again.
        if self.seen.count(step.preparation_argv()) == 0 or (
            len(self.assertion_positions) >= 6
        ):
            return a_result(returncode=101, stderr=f"run `{step.FOCUSED_REMEDY}`")
        return a_result(stdout=passing_lines(step.ASSERTION_CASES))

    def reports(self) -> list[CommandReport]:
        """Return the reports currently written under the target root."""
        path = step.report_path(self.target_dir)
        return (
            judge.parse_report_lines(path.read_text("utf-8")) if path.exists() else []
        )

    def note(self, message: str) -> None:
        """Discard a progress line the real runner would print."""
        del message


def test_the_driver_runs_every_route_and_requires_clean_refusals(
    tmp_path: Path,
) -> None:
    """The driver asks for nextest, plain Cargo and the focused preparation."""
    # The corrupt/missing step looks for the record; give it one beneath the
    # isolated target root where Cargo's integration-test scratch area lives.
    record_dir = tmp_path / "tmp"
    record_dir.mkdir(parents=True)
    (record_dir / ".variant-admission-record.json").write_text("{}", encoding="utf-8")

    fake = _DriverFakeRunner(tmp_path)
    runner = typ.cast("driver.Runner", fake)
    driver.run_workflow(runner)
    assert fake.seen[0] == step.nextest_run_argv(), (
        "the first step must be nextest-only"
    )
    assert fake.seen[1] == step.plain_cargo_argv(), (
        "the second step must be plain Cargo"
    )
    assert fake.seen[2] == step.preparation_argv(), "the third step must be preparation"
    assert fake.seen.count(step.preparation_argv()) == 3, (
        "preparation must run for the warm-up, the reuse check and the "
        "failed-probe control"
    )
