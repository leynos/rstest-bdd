"""Hold every sccache install site to one contract.

Three jobs install sccache: the pull-request build, the publisher's warmup
and the publisher's Windows baseline. Each installs the executable through the
shared `install-tool` action and configures it in the step that follows, and
the checks below run over all three rather than over the one that was
written first. They read the parsed workflow and the order of its commands,
not the exact text of a script.
"""

import re

import pytest
from workflow_support import job as _job
from workflow_support import step_index as _step_index
from workflow_support import steps as _steps
from workflow_support import workflow as _workflow

INSTALL_STEP = "Install sccache"
CONFIGURE_STEP = "Configure sccache"
#: Every job that installs sccache, and the one place each is defined.
SITES = (
    ("ci.yml", "build-test"),
    ("coverage-main.yml", "coverage-warmup"),
    ("coverage-main.yml", "coverage-baseline-windows"),
)
#: Workflows that compute the tool cache key, and how many definitions each
#: carries: one per job that restores the cache.
TOOL_CACHE_KEY_DEFINITIONS = {"ci.yml": 1, "coverage-main.yml": 3}
#: The generation raised when the sccache installer changed, so that entries an
#: earlier installer wrote are never restored and trusted by a version probe.
TOOL_CACHE_KEY_PREFIX = "ci-tools-v2-"
SHARED_INSTALL_TOOL_RE = re.compile(
    r"^leynos/shared-actions/\.github/actions/install-tool@[0-9a-f]{40}$"
)
#: Steps that put variables into the environment the sccache server inherits
#: when the configure step starts it. Each must come earlier, because a
#: variable a later step sets never reaches that server.
SERVER_ENVIRONMENT_WRITERS = (
    "Configure runner parallelism and compiler cache",
    "Export Actions cache credentials",
)


def _steps_of(site: tuple[str, str]) -> list[dict]:
    """Return the steps of the job at ``site``."""
    workflow_name, job_name = site
    return _steps(_job(workflow_name, job_name))


@pytest.mark.parametrize("site", SITES, ids=lambda site: f"{site[0]}:{site[1]}")
class TestSccacheInstallSite:
    """What every install site must do, identically."""

    def test_the_executable_comes_from_the_pinned_shared_action(
        self, site: tuple[str, str]
    ) -> None:
        """Pin by full SHA and pass exactly the tool, version and directory."""
        installer = _steps_of(site)[_step_index(_steps_of(site), INSTALL_STEP)]

        assert SHARED_INSTALL_TOOL_RE.fullmatch(str(installer.get("uses") or "")), (
            f"{site}: {INSTALL_STEP} must use install-tool pinned to a full "
            "lowercase 40-character SHA"
        )
        assert installer.get("id") == "sccache", f"{site}: the outputs are read by id"
        assert installer.get("with") == {
            "tool": "sccache",
            "version": "${{ env.SCCACHE_VERSION }}",
            "bin-dir": "${{ github.workspace }}/.ci-tools",
        }, f"{site}: {INSTALL_STEP} must pass exactly tool, version and bin-dir"

    def test_the_native_path_feeds_the_wrapper_and_the_posix_path_bash(
        self, site: tuple[str, str]
    ) -> None:
        """Cargo executes the wrapper, so it must not receive the `/c/...` form."""
        configure = _steps_of(site)[_step_index(_steps_of(site), CONFIGURE_STEP)]
        script = str(configure.get("run"))

        assert configure.get("env") == {
            "SCCACHE_NATIVE_PATH": "${{ steps.sccache.outputs.path }}",
            "SCCACHE_POSIX_PATH": "${{ steps.sccache.outputs.posix-path }}",
        }, f"{site}: the two output forms must be bound to their own variables"
        assert re.search(r"RUSTC_WRAPPER=%s.*\$SCCACHE_NATIVE_PATH", script), (
            f"{site}: RUSTC_WRAPPER must be written from the native path"
        )
        assert re.search(r'"\$SCCACHE_POSIX_PATH" --zero-stats', script), (
            f"{site}: Bash must run sccache through the POSIX path"
        )

    def test_the_installer_runs_before_the_configuration(
        self, site: tuple[str, str]
    ) -> None:
        """The configure step reads the installer's outputs."""
        steps = _steps_of(site)

        assert _step_index(steps, INSTALL_STEP) < _step_index(steps, CONFIGURE_STEP), (
            f"{site}: the executable must be installed before it is configured"
        )

    def test_nothing_downloads_sccache_by_hand(self, site: tuple[str, str]) -> None:
        """Acquisition belongs to the shared action, whatever step it hides in."""
        for step in _steps_of(site):
            assert "mozilla/sccache" not in str(step.get("run", "")), (
                f"{site}: {step.get('name')!r} must not download sccache itself"
            )

    def test_the_socket_is_exported_before_the_counters_are_reset(
        self, site: tuple[str, str]
    ) -> None:
        """The reset starts the server, and the server must inherit the socket.

        `GITHUB_ENV` reaches later steps only, so the variable has to be
        exported in the step's own shell ahead of `--zero-stats`, or the
        reset starts a TCP server the build and the report never talk to.
        """
        configure = _steps_of(site)[_step_index(_steps_of(site), CONFIGURE_STEP)]
        script = str(configure.get("run"))
        exported = re.search(r"^\s*export SCCACHE_SERVER_UDS=", script, re.MULTILINE)
        reset = script.find("--zero-stats")

        assert exported, f"{site}: SCCACHE_SERVER_UDS must be exported in the step"
        assert 0 <= exported.start() < reset, (
            f"{site}: the socket must be exported before the counter reset"
        )
        assert "SCCACHE_SERVER_UDS=%s" in script, (
            f"{site}: later steps still need the socket through GITHUB_ENV"
        )

    def test_the_server_environment_is_complete_before_the_reset(
        self, site: tuple[str, str]
    ) -> None:
        """Variables the server needs are written by earlier steps, never later."""
        steps = _steps_of(site)
        configure_index = _step_index(steps, CONFIGURE_STEP)
        present = [name for name in SERVER_ENVIRONMENT_WRITERS if _has(steps, name)]

        assert "Configure runner parallelism and compiler cache" in present, (
            f"{site}: the backend selection step is missing"
        )
        for name in present:
            assert _step_index(steps, name) < configure_index, (
                f"{site}: {name!r} must run before {CONFIGURE_STEP!r}, or the "
                "server the reset starts never sees what it sets"
            )


def _has(steps: list[dict], name: str) -> bool:
    """Return whether a step called ``name`` exists."""
    return any(step.get("name") == name for step in steps)


@pytest.mark.parametrize(
    ("workflow_name", "expected"), sorted(TOOL_CACHE_KEY_DEFINITIONS.items())
)
def test_every_tool_cache_key_is_at_the_raised_generation(
    workflow_name: str, expected: int
) -> None:
    """All four key definitions move together, or an old entry is restored."""
    keys = [
        line.strip()
        for job in _workflow(workflow_name)["jobs"].values()
        for step in job.get("steps", [])
        for line in str(step.get("run", "")).splitlines()
        if "CI_TOOLS_CACHE_KEY=" in line
    ]

    assert len(keys) == expected, f"{workflow_name}: found {keys}"
    for key in keys:
        assert f"CI_TOOLS_CACHE_KEY={TOOL_CACHE_KEY_PREFIX}" in key, (
            f"{workflow_name}: {key} is not at {TOOL_CACHE_KEY_PREFIX}"
        )
