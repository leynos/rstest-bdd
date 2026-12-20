"""Contract tests that keep CI and Makefile tool pins in step.

The values are deliberately not asserted here: upgrades should need only a
single paired configuration change. The contract is that the CI job owning
each pinned tool runs with exactly the version the Makefile resolves for it.

Run via ``make test-workflow-contracts``.
"""

import re
from pathlib import Path

import pytest
import yaml

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE_PATH = REPOSITORY_ROOT / "Makefile"
WORKFLOW_PATH = REPOSITORY_ROOT / ".github" / "workflows" / "ci.yml"
# The direct entry point repeats the cargo-public-api pin as its default, so an
# upgrade that moves CI and Make together must move this too or the documented
# direct command rejects the newly installed binary.
SCRIPT_PATH = REPOSITORY_ROOT / "scripts" / "check_public_api.py"
# Each pin belongs to the job whose steps consume it. `cargo-public-api` is
# installed and run only by the hosted `lint` job; the Python linters run in
# both, and `build-test` is the lane that has always carried their pins.
_TOOL_JOBS = (
    ("CARGO_PUBLIC_API", "lint"),
    ("RUFF", "build-test"),
    ("TY", "build-test"),
)


def _makefile_tool_version(makefile: str, tool: str) -> str:
    """Return the Makefile version pin for one Python tool."""
    assignment = re.compile(rf"^{tool}_VERSION \?= (?P<version>\S+)$", re.MULTILINE)
    match = assignment.search(makefile)
    assert match is not None, f"the Makefile must define {tool}_VERSION"
    return match["version"]


def _job_environment(job_name: str) -> dict[str, str]:
    """Return one job's environment mapping with a string-only shape."""
    workflow = yaml.safe_load(WORKFLOW_PATH.read_text(encoding="utf-8"))
    assert isinstance(workflow, dict), "the workflow must be a mapping"
    jobs = workflow.get("jobs")
    assert isinstance(jobs, dict), "the workflow must define jobs"
    job = jobs.get(job_name)
    assert isinstance(job, dict), f"the workflow must define {job_name}"
    environment = job.get("env")
    assert isinstance(environment, dict), f"{job_name} must define env"
    assert all(
        isinstance(name, str) and isinstance(value, str)
        for name, value in environment.items()
    ), "the workflow environment must contain only string names and values"
    return environment


@pytest.mark.parametrize(("tool", "job_name"), _TOOL_JOBS)
def test_ci_tool_version_matches_makefile(tool: str, job_name: str) -> None:
    """CI must pass the same version that Make resolves for each tool."""
    environment = _job_environment(job_name)
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    version_name = f"{tool}_VERSION"
    assert version_name in environment, f"CI {job_name} must define {version_name}"
    assert environment[version_name] == _makefile_tool_version(makefile, tool), (
        f"CI {version_name} in {job_name} must match the Makefile pin"
    )


# The direct entry point repeats two Makefile pins as defaults: the
# cargo-public-api version and the nightly toolchain. Each must track the
# Makefile value it mirrors.
_SCRIPT_DEFAULTS = (
    (
        r'^DEFAULT_TOOL_VERSION = "(?P<value>[^"]+)"$',
        r"^CARGO_PUBLIC_API_VERSION \?= (?P<value>\S+)$",
        "DEFAULT_TOOL_VERSION vs CARGO_PUBLIC_API_VERSION",
    ),
    (
        r'^DEFAULT_TOOLCHAIN = "(?P<value>[^"]+)"$',
        r"^PUBLIC_API_TOOLCHAIN \?= (?P<value>\S+)$",
        "DEFAULT_TOOLCHAIN vs PUBLIC_API_TOOLCHAIN",
    ),
)


@pytest.mark.parametrize(
    ("script_pattern", "makefile_pattern", "label"), _SCRIPT_DEFAULTS
)
def test_direct_script_defaults_match_makefile(
    script_pattern: str, makefile_pattern: str, label: str
) -> None:
    """Each script default must match the Makefile pin it mirrors."""
    script = SCRIPT_PATH.read_text(encoding="utf-8")
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    script_match = re.search(script_pattern, script, re.MULTILINE)
    makefile_match = re.search(makefile_pattern, makefile, re.MULTILINE)
    assert script_match is not None, f"the script must define {label}"
    assert makefile_match is not None, f"the Makefile must define {label}"
    assert script_match["value"] == makefile_match["value"], (
        f"check_public_api.py {label} must match the Makefile pin"
    )
