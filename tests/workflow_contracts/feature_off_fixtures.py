"""Synthetic steps shared by the feature-off lane's positive and negative tests.

The real ``ci.yml`` contains one correct instance of the lane, so a detector
that matched nothing would pass every positive contract silently. The negative
contracts drive the same helpers over the script and step fixtures here, each
case changing one property so a failure names that property rather than a
coincidence of the whole text.

Keeping the fixtures apart from both test modules lets the positive module
read the repository's workflow and the negative module own the synthetic
cases, without either growing past the 400-line ceiling.

See Also
--------
feature_off_commands : The command-shape validator driven by these fixtures.
feature_off_lane : The step locator driven by these fixtures.
feature_off_lane_test : The contracts over the repository's real workflow.
feature_off_lane_negative_test : The contracts over these synthetic steps.
"""

from feature_off_commands import feature_off_command_violations
from feature_off_lane import FEATURE_OFF_STEP, feature_off_step

#: The lane's script, in the shape the contracts require. Each negative test
#: changes one part of it.
VALID_SCRIPT = """\
set -euo pipefail
with_default="$(
  cargo tree -p rstest-bdd --depth 0 --format '{f}'
)"
grep -qF 'diagnostics' <<<"$with_default"
without_default="$(
  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
)"
if grep -qF 'diagnostics' <<<"$without_default"; then
  exit 1
fi
cargo test -p rstest-bdd --all-targets --no-default-features \\
  nested_fixture_preparation
cargo test -p rstest-bdd --all-targets --no-default-features
"""
#: The lane's pull-request guard, in the shape the contracts require.
VALID_GUARD = "${{ runner.os == 'Linux' && github.event_name == 'pull_request' }}"


def lane_step(guard: str = VALID_GUARD, **overrides: object) -> dict[str, object]:
    """Return a synthetic feature-off step with *overrides* applied.

    Parameters
    ----------
    guard : str
        The step's ``if`` expression.
    **overrides : object
        Fields that replace the defaults.

    Returns
    -------
    dict[str, object]
        The synthetic step.
    """
    return {
        "name": FEATURE_OFF_STEP,
        "if": guard,
        "run": VALID_SCRIPT,
        "timeout-minutes": 90,
        **overrides,
    }


def job_steps_with(*steps_: dict[str, object]) -> list[dict[str, object]]:
    """Return a synthetic job step list with a leading unrelated step.

    Parameters
    ----------
    *steps_ : dict[str, object]
        The steps after the leading checkout.

    Returns
    -------
    list[dict[str, object]]
        The synthetic job's steps.
    """
    return [{"name": "Checkout", "uses": "actions/checkout@abc"}, *steps_]


def violations_for(script: str) -> list[str]:
    """Return the command violations for a synthetic step carrying *script*.

    Parameters
    ----------
    script : str
        The lane's ``run`` script.

    Returns
    -------
    list[str]
        The violations the command contract reports.
    """
    return feature_off_command_violations(
        feature_off_step(job_steps_with(lane_step(run=script)))
    )


def without_block(script: str, start_prefix: str, end_marker: str) -> str:
    """Return *script* with the block from *start_prefix* through *end_marker*.

    Parameters
    ----------
    script : str
        The lane's ``run`` script.
    start_prefix : str
        The prefix of the block's first line.
    end_marker : str
        The block's closing line.

    Returns
    -------
    str
        The script with that block removed.
    """
    lines = script.splitlines()
    start = next(
        index for index, line in enumerate(lines) if line.startswith(start_prefix)
    )
    end = next(
        index for index in range(start, len(lines)) if lines[index] == end_marker
    )
    del lines[start : end + 1]
    return "\n".join(lines)


class ReportedViolationError(AssertionError):
    """A script did not produce the expected violation.

    Parameters
    ----------
    marker : str
        The substring the expected violation had to contain.
    violations : list[str]
        The violations the contract reported instead.
    """

    def __init__(self, marker: str, violations: list[str]) -> None:
        """Build the message from the parameters documented on the class."""
        super().__init__(f"{marker!r} must be reported, got {violations}")


def assert_reported(script: str, marker: str) -> None:
    """Assert that the command contract reports *marker* for *script*.

    Parameters
    ----------
    script : str
        The lane's ``run`` script.
    marker : str
        The substring the expected violation must contain.

    Raises
    ------
    ReportedViolationError
        If no reported violation contains *marker*.
    """
    violations = violations_for(script)
    if not any(marker in violation for violation in violations):
        raise ReportedViolationError(marker, violations)
