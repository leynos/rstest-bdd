"""Verify that every local sccache mode site follows the runner toggle.

`UBICLOUD_RUNNERS=off` selects the local sccache directory. These contracts
evaluate each expression that chooses between that directory and the GitHub
Actions cache backend, rather than searching a guard for a phrase.

Run with `make test-workflow-contracts`.
"""

import pytest
from guard_conditions import admits
from workflow_queries import iter_steps
from workflow_support import job, step_index, steps

EXPORT_STEP = "Export Actions cache credentials"


def _warmup_guard(name: str) -> str:
    """Return the guard of one Linux trunk warm-up step."""
    job_steps = steps(job("coverage-main.yml", "coverage-warmup"))
    return str(job_steps[step_index(job_steps, name)].get("if", ""))


@pytest.mark.parametrize("toggle", ["", "on", "off"], ids=["unset", "on", "off"])
def test_every_local_mode_site_follows_the_runner_toggle(toggle: str) -> None:
    """Evaluate each expression that chooses between the backend and the archive."""
    local = toggle == "off"
    context = {
        "vars.UBICLOUD_RUNNERS": toggle,
        "runner.environment": "self-hosted",
        "github.event_name": "push",
        "github.ref": "refs/heads/main",
        "steps.sccache-linux.outputs.cache-hit": "",
    }
    hosted = context | {"runner.environment": "github-hosted"}
    modes = [
        (reference.workflow, reference.job, str(env["SCCACHE_LOCAL_MODE"]))
        for reference in iter_steps()
        if isinstance(env := reference.step.get("env"), dict)
        and "SCCACHE_LOCAL_MODE" in env
    ]

    covered = {workflow for workflow, _, _ in modes}
    assert covered == {"ci.yml", "coverage-main.yml"}, f"sites found in {covered}"
    wrong = [site for site in modes if admits(site[2], context) is not local]
    assert not wrong, f"UBICLOUD_RUNNERS={toggle!r} must select local={local}: {wrong}"
    for name, values, runs in (
        (EXPORT_STEP, context, not local),
        (EXPORT_STEP, hosted, False),
        ("Restore compiler cache", context, local),
        ("Save compiler cache", context, local),
    ):
        assert admits(_warmup_guard(name), values) is runs, (
            f"{name!r} on a {values['runner.environment']} runner must "
            f"{'run' if runs else 'be skipped'} when UBICLOUD_RUNNERS={toggle!r}"
        )
