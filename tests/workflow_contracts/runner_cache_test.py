"""Verify the archive cache ownership, key, and save-policy contracts.

Ubicloud destroys each runner's disk, so every cache is an archive with
exactly one owner, one explainable key, and one writer on trunk.

Run with:

    pytest tests/workflow_contracts/runner_cache_test.py
"""

import itertools
import re
import typing as typ
from pathlib import PurePosixPath

import pytest
from cache_step_support import CACHE_ACTION_REF
from cache_step_support import is_cache_step as _is_cache_step
from guard_conditions import admits
from workflow_queries import archived_target_paths as _archived_target_paths
from workflow_queries import cache_steps as _cache_steps
from workflow_queries import (
    external_provider_violations as _external_provider_violations,
)
from workflow_queries import iter_steps as _iter_steps
from workflow_queries import owned_paths as _owned_paths
from workflow_queries import shared_cache_owning_steps as _shared_cache_owning_steps
from workflow_support import SCCACHE_DIRECTORY
from workflow_support import job as _job
from workflow_support import step_index as _step_index
from workflow_support import steps as _steps
from workflow_support import workflow as _workflow

if typ.TYPE_CHECKING:
    import collections.abc as cabc

SETUP_RUST_USES_RE = re.compile(
    r"^leynos/shared-actions/\.github/actions/setup-rust@[0-9a-f]{40}$"
)
GITHUB_SCRIPT_USES_RE = re.compile(r"^actions/github-script@[0-9a-f]{40}$")
# One job executes the workspace suite, so one job owns the caches.
CACHING_JOBS = (("ci.yml", "build-test"),)
#: The one path two owners may share. Both compiler-cache families overlay
#: the sccache directory so one server reads both, and
#: `publish_dry_run_cache_test.py` holds each family's writer to restoring
#: only its own, so neither archive carries the other (rstest-bdd#803).
SHARED_PATH_EXCEPTION = (
    frozenset({"compiler cache", "publish dry-run compiler cache"}),
    SCCACHE_DIRECTORY,
)
#: The compiler-cache restore that serves the local-directory fallback.
LOCAL_MODE_RESTORE = "Restore compiler cache (Linux)"
TRUNK_SAVE_GUARD_FRAGMENTS = (
    "github.event_name == 'push'",
    "github.ref == 'refs/heads/main'",
    "matrix.features == ''",
)


def test_ci_publishes_a_trusted_cache_generation_from_trunk() -> None:
    """Without a trunk trigger no run may ever populate the trusted cache."""
    workflow = _workflow("ci.yml")
    triggers = workflow.get(True) or workflow.get("on")
    assert isinstance(triggers, dict), "ci.yml must declare a trigger mapping"
    push = triggers.get("push")
    assert isinstance(push, dict), "ci.yml must run on push so a writer exists"
    assert push.get("branches") == ["main"], (
        "ci.yml must publish its trusted cache generation from main only"
    )
    assert "pull_request" in triggers, "ci.yml must still gate pull requests"


def test_one_pinned_cache_action_serves_every_lane() -> None:
    """Ubicloud's transparent cache intercepts this actions/cache revision."""
    for workflow_name, job_name in CACHING_JOBS:
        refs = _cache_steps(workflow_name, job_name)
        assert refs, f"{workflow_name}:{job_name} must declare cache steps"
        unpinned = [str(ref) for ref in refs if not ref.uses.endswith(CACHE_ACTION_REF)]
        assert not unpinned, (
            f"{unpinned} must pin actions/cache v6.1.0, the revision whose "
            "Linux keys were observed in the Ubicloud cache listing on "
            "2026-09-03"
        )
        forked = [
            str(ref)
            for ref in _iter_steps(workflow_name)
            if ref.job == job_name and "ubicloud/cache" in ref.uses
        ]
        assert not forked, f"{forked} must not use the deprecated ubicloud fork"


def test_no_job_archives_a_target_tree() -> None:
    """One compiler cache owns every compiler output and build shape."""
    archived = [
        f"{ref} archives {path!r}"
        for workflow_name, job_name in CACHING_JOBS
        for ref, path in _archived_target_paths(workflow_name, job_name)
    ]
    assert not archived, (
        f"{archived}: a target component at any depth is a build tree, and "
        "sccache owns the debug, cranelift, and instrumented objects in one "
        "store keyed by flags"
    )


def test_shared_actions_never_own_a_second_cache() -> None:
    """The caller owns caching in every workflow that calls a shared action."""
    assert _shared_cache_owning_steps(), (
        "the workflows must still call the shared Rust and coverage actions"
    )
    violations = _external_provider_violations()
    assert not violations, (
        f"{violations} must set cache-provider: external so the action's own "
        "Cargo and target archives stay disabled"
    )


def _paths_collide(left: str, right: str) -> bool:
    """Report whether one cached path is the other, or contains it."""
    first, second = PurePosixPath(left), PurePosixPath(right)
    return first == second or first in second.parents or second in first.parents


def _is_shared_path_exception(owners: frozenset[str], left: str, right: str) -> bool:
    """Report whether a collision is the recorded compiler-cache overlay."""
    exception_owners, exception_path = SHARED_PATH_EXCEPTION
    return owners == exception_owners and left == right == exception_path


def test_every_cached_path_has_exactly_one_owner() -> None:
    """Two cache steps must never contend for the same directory.

    The two compiler-cache families are the one recorded exception, and only
    on the exact directory they share; any other path either of them claimed
    would still be a contention.
    """
    owners = _owned_paths("ci.yml", "build-test")
    assert owners, "ci.yml:build-test must declare cache owners"
    contentions = [
        f"{left_name!r} and {right_name!r} both claim {left_path!r} and {right_path!r}"
        for (left_name, left), (right_name, right) in itertools.combinations(
            owners.items(), 2
        )
        for left_path, right_path in itertools.product(sorted(left), sorted(right))
        if _paths_collide(left_path, right_path)
        and not _is_shared_path_exception(
            frozenset({left_name, right_name}), left_path, right_path
        )
    ]
    assert not contentions, f"each cached path needs one owner; {contentions}"


def test_cache_restores_precede_every_install_and_build() -> None:
    """A cache that lands after its installer saves nothing."""
    steps = _steps(_job("ci.yml", "build-test"))
    checkout_index = _step_index(steps, "Checkout")
    setup_rust_index = _step_index(steps, "Setup Rust")
    restore_indices = [
        index
        for index, step in enumerate(steps)
        if _is_cache_step(step)
        and str(step.get("uses")).endswith(f"restore{CACHE_ACTION_REF}")
    ]
    assert restore_indices, "ci.yml:build-test must restore its caches"
    assert min(restore_indices) > checkout_index, (
        "cache restores must follow checkout so lockfile hashes are available"
    )
    assert max(restore_indices) < setup_rust_index, (
        "every cache restore must precede toolchain and tool installation"
    )


def test_cache_saves_are_restricted_to_one_writer_on_trunk() -> None:
    """Pull requests read the trusted generation and never publish one."""
    steps = _steps(_job("ci.yml", "build-test"))
    save_steps = [
        step
        for step in steps
        if _is_cache_step(step)
        and str(step.get("uses")).endswith(f"save{CACHE_ACTION_REF}")
    ]
    assert save_steps, "ci.yml:build-test must save its caches from trunk"
    for step in save_steps:
        guard = str(step.get("if", ""))
        for fragment in TRUNK_SAVE_GUARD_FRAGMENTS:
            assert fragment in guard, (
                f"{step.get('name')!r} must restrict saving with {fragment!r} so "
                "one lane on trunk owns each key"
            )
        assert "outputs.cache-hit != 'true'" in guard, (
            f"{step.get('name')!r} must skip saving when the restore already hit"
        )


def test_build_matrix_reports_cache_and_compiler_cache_state() -> None:
    """Expose every rendered key, hit result, and compiler-cache counter."""
    steps = _steps(_job("ci.yml", "build-test"))
    observations = steps[_step_index(steps, "Record cache observations")]
    assert observations.get("if") == "${{ always() }}", (
        "cache observations must be recorded even when the job fails"
    )
    observation_script = str(observations.get("run"))
    for key_name in (
        "CARGO_CACHE_KEY",
        "CI_TOOLS_CACHE_KEY",
        "SCCACHE_CACHE_KEY",
        "SCCACHE_PUBLISH_CACHE_KEY",
    ):
        assert key_name in observation_script, (
            f"the cache observation summary must render {key_name}"
        )
    assert "GITHUB_STEP_SUMMARY" in observation_script, (
        "the cache observation summary must reach the job summary"
    )
    effectiveness = steps[_step_index(steps, "Report compiler-cache effectiveness")]
    effectiveness_script = str(effectiveness.get("run"))
    assert effectiveness.get("if") == "${{ always() }}", (
        "compiler-cache statistics must be reported even when the job fails"
    )
    for required_fragment in ("sccache --show-stats", "--stats-format json"):
        assert required_fragment in effectiveness_script, (
            f"ci.yml must publish {required_fragment!r} for the run ledger"
        )


def test_shared_actions_leave_cache_ownership_to_the_caller() -> None:
    """Only the workflow may own the cached Cargo, uv, and tool paths."""
    build_test = _job("ci.yml", "build-test")
    steps = _steps(build_test)
    setup_step = steps[_step_index(steps, "Setup Rust")]
    assert SETUP_RUST_USES_RE.fullmatch(str(setup_step.get("uses") or "")), (
        "ci.yml:Setup Rust must use setup-rust pinned to a full lowercase "
        "40-character SHA"
    )
    declared = setup_step.get("with")
    assert isinstance(declared, dict), "ci.yml:Setup Rust must declare its inputs"
    assert declared.get("install-mold") == "true", (
        "ci.yml:Setup Rust must install the mold linker that "
        ".cargo/config.toml selects on Linux"
    )
    setup_inputs = {k: v for k, v in declared.items() if k != "install-mold"}
    assert setup_inputs == {
        "cache-provider": "external",
        "use-sccache": "false",
    }, "ci.yml:Setup Rust must leave cache and sccache ownership to the caller"
    coverage_steps = [
        step
        for step in steps
        if str(step.get("uses", "")).startswith(
            "leynos/shared-actions/.github/actions/generate-coverage@"
        )
    ]
    assert coverage_steps, "ci.yml:build-test must generate coverage"
    for step in coverage_steps:
        inputs = step.get("with")
        assert isinstance(inputs, dict), "a coverage step must declare inputs"
        assert inputs.get("cache-provider") == "external", (
            "the coverage action must not become a second cache owner"
        )
        assert not inputs.get("pytest-workers"), (
            "the Python coverage suite must use an explicit worker count, "
            "never an unconstrained -n auto"
        )


_CREDENTIAL_LOOP = re.compile(
    r"for\s*\(\s*const\s+(?P<variable>\w+)\s+of\s*\[(?P<names>[^\]]*)\]\s*\)\s*\{"
)
_QUOTED = re.compile(r"""['"]([^'"]+)['"]""")


def _braced_body(script: str, opening: int) -> str:
    """Return the block that starts at the opening brace at ``opening``."""
    depth = 0
    for index in range(opening, len(script)):
        match script[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return script[opening + 1 : index]
    return script[opening + 1 :]


def _exported_credential_names(script: str) -> frozenset[str]:
    """Return the names a loop both iterates and exports from its own body."""
    exported: set[str] = set()
    for loop in _CREDENTIAL_LOOP.finditer(script):
        body = _braced_body(script, loop.end() - 1)
        if f"core.exportVariable({loop['variable']}" not in body:
            continue
        exported.update(_QUOTED.findall(loop["names"]))
    return frozenset(exported)


def _assert_one_cache_route(
    workflow_name: str,
    export: cabc.Mapping[str, object],
    archive: cabc.Mapping[str, object],
) -> None:
    """Require the backend or the local archive, as the runner toggle decides."""
    for toggle in ("", "on", "off"):
        context = {
            "runner.os": "Linux",
            "runner.environment": "self-hosted",
            "vars.UBICLOUD_RUNNERS": toggle,
        }
        local = toggle == "off"
        assert admits(str(export.get("if", "")), context) is not local, (
            f"{workflow_name} must re-export the credentials exactly when the "
            f"backend is in use; UBICLOUD_RUNNERS={toggle!r}"
        )
        assert admits(str(archive.get("if", "")), context) is local, (
            f"{workflow_name} must own the compiler directory only on the lanes "
            "that use it, so the backend and the archive never both claim it; "
            f"UBICLOUD_RUNNERS={toggle!r}"
        )


def test_compiler_cache_backend_has_credentials_and_one_fallback() -> None:
    """The GitHub Actions backend needs credentials a run step cannot see."""
    for workflow_name, job_name in CACHING_JOBS:
        job_steps = _steps(_job(workflow_name, job_name))
        export = job_steps[_step_index(job_steps, "Export Actions cache credentials")]
        assert GITHUB_SCRIPT_USES_RE.fullmatch(str(export.get("uses") or "")), (
            f"{workflow_name} must use actions/github-script pinned to a full "
            "lowercase 40-character SHA"
        )
        export_inputs = export.get("with")
        assert isinstance(export_inputs, dict), (
            f"{workflow_name} credential re-export must declare a script"
        )
        script = str(export_inputs.get("script", ""))
        # Naming a variable is not exporting it, and exporting something
        # elsewhere in the script does not export these: require one loop
        # that iterates both names and exports its own loop variable.
        exported = _exported_credential_names(script)
        for variable in ("ACTIONS_CACHE_URL", "ACTIONS_RUNTIME_TOKEN"):
            assert variable in exported, (
                f"{workflow_name} must re-export {variable} before sccache "
                f"starts; the exporting loops carry {sorted(exported)}. A name "
                "in a comment, in unreachable code, or in a loop whose body "
                "never calls core.exportVariable reaches sccache as nothing"
            )
        assert "core.exportVariable('ACTIONS_CACHE_SERVICE_V2', '')" in script, (
            f"{workflow_name} must clear ACTIONS_CACHE_SERVICE_V2 so sccache "
            "uses the v1 API that Ubicloud's cache proxy serves"
        )
        assert "ACTIONS_RESULTS_URL" not in script, (
            f"{workflow_name} must not export ACTIONS_RESULTS_URL: it addresses "
            "GitHub's results service, which the proxy does not serve, and "
            "every sccache write failed against it"
        )
        install_index = _step_index(job_steps, "Configure sccache")
        export_index = _step_index(job_steps, "Export Actions cache credentials")
        assert export_index < install_index, (
            f"{workflow_name} must re-export the credentials before the sccache "
            "server starts, because --zero-stats starts it"
        )
        sccache_cache = job_steps[_step_index(job_steps, LOCAL_MODE_RESTORE)]
        _assert_one_cache_route(workflow_name, export, sccache_cache)


def _warmup_guard(name: str) -> str:
    """Return the guard of one Linux trunk warm-up step."""
    job_steps = _steps(_job("coverage-main.yml", "coverage-warmup"))
    return str(job_steps[_step_index(job_steps, name)].get("if", ""))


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
    modes = [
        (reference.workflow, reference.job, str(env["SCCACHE_LOCAL_MODE"]))
        for reference in _iter_steps()
        if isinstance(env := reference.step.get("env"), dict)
        and "SCCACHE_LOCAL_MODE" in env
    ]
    covered = {workflow for workflow, _, _ in modes}
    assert covered == {"ci.yml", "coverage-main.yml"}, f"sites found in {covered}"
    wrong = [site for site in modes if admits(site[2], context) is not local]
    assert not wrong, f"UBICLOUD_RUNNERS={toggle!r} must select local={local}: {wrong}"
    for name, runs in (
        ("Export Actions cache credentials", not local),
        ("Restore compiler cache", local),
        ("Save compiler cache", local),
    ):
        assert admits(_warmup_guard(name), context) is runs, (
            f"{name!r} must {'run' if runs else 'be skipped'} when "
            f"UBICLOUD_RUNNERS={toggle!r}"
        )
