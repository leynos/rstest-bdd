"""Hold the lint and type check in their own hosted, required job.

``make lint`` and ``make typecheck`` build the workspace under Clippy, rustdoc,
the Whitaker Dylint driver and ``cargo check``, so they run in ``lint`` on
GitHub-hosted compute, beside the paid ``build-test`` lanes rather than inside
them. The contracts keep that arrangement honest: the job starts as soon as the
classifier reports, runs both targets with nothing that could excuse a
failure, and publishes one stable context name whichever way the classifier
decides. A failure in either step fails that context, which is the one the
ruleset requires.

Run with:

    pytest tests/workflow_contracts/lint_job_test.py
"""

import typing as typ

from workflow_support import job as _job
from workflow_support import steps as _steps

_LINT = "make lint"
_TYPECHECK = "make typecheck"
_REAL = "lint"
_SHIM = "lint-config-only"


def _commands(job_name: str) -> list[str]:
    """Return the whole ``run`` command of every command step of a job.

    Parameters
    ----------
    job_name : str
        The job in ``ci.yml`` to read.

    Returns
    -------
    list[str]
        Each ``run`` script, stripped, in step order.
    """
    return [
        str(step["run"]).strip()
        for step in _steps(_job("ci.yml", job_name))
        if "run" in step
    ]


def _step_running(job_name: str, command: str) -> dict[str, typ.Any]:
    """Return the one step of a job whose whole command is ``command``."""
    found = [
        step
        for step in _steps(_job("ci.yml", job_name))
        if str(step.get("run", "")).strip() == command
    ]
    assert len(found) == 1, f"{job_name} must run {command!r} exactly once: {found}"
    return found[0]


def test_both_checks_leave_the_paid_job() -> None:
    """Keep the paid lane free of the lint, the type check and Whitaker."""
    for script in _commands("build-test"):
        assert script not in {_LINT, _TYPECHECK}, (
            f"build-test must not run {script!r}; the lint job owns it"
        )
    assert not any(
        "whitaker" in str(step.get("uses", "")).lower()
        or "whitaker" in str(step.get("name", "")).lower()
        for step in _steps(_job("ci.yml", "build-test"))
    ), "build-test must not install or cache Whitaker; the lint job owns it"


def test_both_checks_run_in_the_hosted_job_with_no_excuse() -> None:
    """Run each target as a step's whole command, unconditioned and untolerated."""
    for command in (_LINT, _TYPECHECK):
        step = _step_running(_REAL, command)
        assert "if" not in step, f"{command!r} must carry no condition"
        assert "continue-on-error" not in step, f"{command!r} must not tolerate failure"
    job = _job("ci.yml", _REAL)
    assert "continue-on-error" not in job, "the job must not tolerate failure"


def test_the_type_check_follows_the_lint() -> None:
    """Keep the type check after the lint, whose check-mode build it can share."""
    commands = _commands(_REAL)
    assert commands.index(_LINT) < commands.index(_TYPECHECK), (
        "the type check's Cargo half can reuse the lint's check-mode build"
    )


def test_the_job_is_hosted_and_does_not_wait_for_the_paid_build() -> None:
    """Start in parallel as soon as the classifier allows."""
    job = _job("ci.yml", _REAL)
    assert job["runs-on"] == "ubuntu-24.04", job["runs-on"]
    assert job["needs"] == "changes", (
        "lint may wait for the classifier and for nothing else"
    )


def test_the_job_and_its_shim_split_on_the_classifier() -> None:
    """Publish one name whichever way the classifier decides."""
    real = _job("ci.yml", _REAL)
    shim = _job("ci.yml", _SHIM)
    assert real["name"] == shim["name"] == _REAL, (real["name"], shim["name"])
    real_if = " ".join(str(real["if"]).split())
    shim_if = " ".join(str(shim["if"]).split())
    assert real_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only != 'true' }}"
    ), f"the job must run on the classifier's other side: {real_if}"
    assert shim_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only == 'true' }}"
    ), f"the shim must run on the classifier's side: {shim_if}"
    assert shim["needs"] == "changes", "the shim must wait for the classifier"


#: The cache families the job owns: the restore step's id, the step names, and
#: the environment variable holding the key both steps must share.
_CACHES = (
    ("cargo-registry", "Restore Cargo registry", "Save Cargo registry"),
    ("whitaker-suite", "Restore Whitaker suite", "Save Whitaker suite"),
)


def _named(job_name: str, name: str) -> dict[str, typ.Any]:
    """Return the one step of a job called ``name``."""
    found = [s for s in _steps(_job("ci.yml", job_name)) if s.get("name") == name]
    assert len(found) == 1, f"{job_name} must have one {name!r} step: {found}"
    return found[0]


def _key(step: dict[str, typ.Any]) -> str:
    """Return the ``key`` input of a cache step."""
    return str(typ.cast("dict[str, object]", step["with"])["key"])


def test_each_cache_is_restored_on_every_run_and_before_its_consumer() -> None:
    """Restore both caches unconditionally, ahead of the steps that use them."""
    names = [str(s.get("name")) for s in _steps(_job("ci.yml", _REAL))]
    for cache_id, restore_name, _save_name in _CACHES:
        restore = _named(_REAL, restore_name)
        assert restore.get("id") == cache_id, f"{restore_name} must expose its hit"
        assert "if" not in restore, f"{restore_name} must run on every run"
        assert str(restore["uses"]).startswith("actions/cache/restore@"), (
            f"{restore_name} must only restore"
        )
    assert names.index("Restore Whitaker suite") < names.index("Install Whitaker"), (
        "the Whitaker suite must be restored before it is installed"
    )
    assert names.index("Restore Cargo registry") < names.index("Lint"), (
        "the Cargo registry must be restored before the lint uses it"
    )


def test_each_cache_is_saved_only_by_trunk_and_only_after_a_miss() -> None:
    """Let a push to main write each key once, and a pull request write nothing."""
    for cache_id, restore_name, save_name in _CACHES:
        save = _named(_REAL, save_name)
        assert str(save["uses"]).startswith("actions/cache/save@"), save_name
        guard = " ".join(str(save.get("if", "")).split())
        for clause in (
            "github.event_name == 'push'",
            "github.ref == 'refs/heads/main'",
            f"steps.{cache_id}.outputs.cache-hit != 'true'",
        ):
            assert clause in guard, f"{save_name} must require {clause}: {guard}"
        assert _key(save) == _key(_named(_REAL, restore_name)), (
            f"{save_name} must write the key {restore_name} reads"
        )
