"""Contract tests that keep CI and Makefile tool pins in step.

The values are deliberately not asserted here: upgrades should need only a
single paired configuration change. The contract is that CI supplies exactly
the version that the Makefile resolves for every pinned tool.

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
TOOL_NAMES = ("CARGO_PUBLIC_API", "RUFF", "TY")


def _makefile_tool_version(makefile: str, tool: str) -> str:
    """Return the Makefile version pin for one Python tool."""
    assignment = re.compile(rf"^{tool}_VERSION \?= (?P<version>\S+)$", re.MULTILINE)
    match = assignment.search(makefile)
    assert match is not None, f"the Makefile must define {tool}_VERSION"
    return match["version"]


def _workflow_environment() -> dict[str, str]:
    """Return the build-test environment mapping with a string-only shape."""
    workflow = yaml.safe_load(WORKFLOW_PATH.read_text(encoding="utf-8"))
    assert isinstance(workflow, dict), "the workflow must be a mapping"
    jobs = workflow.get("jobs")
    assert isinstance(jobs, dict), "the workflow must define jobs"
    build_test = jobs.get("build-test")
    assert isinstance(build_test, dict), "the workflow must define build-test"
    environment = build_test.get("env")
    assert isinstance(environment, dict), "build-test must define env"
    assert all(
        isinstance(name, str) and isinstance(value, str)
        for name, value in environment.items()
    ), "the workflow environment must contain only string names and values"
    return environment


@pytest.mark.parametrize("tool", TOOL_NAMES)
def test_ci_tool_version_matches_makefile(tool: str) -> None:
    """CI must pass the same version that Make resolves for each tool."""
    environment = _workflow_environment()
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    version_name = f"{tool}_VERSION"
    assert version_name in environment, f"CI must define {version_name}"
    assert environment[version_name] == _makefile_tool_version(makefile, tool), (
        f"CI {tool}_VERSION must match the Makefile {tool}_VERSION pin"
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
