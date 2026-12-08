"""Verify GitHub Actions runner placement and tooling contracts.

Linux developer-blocking work runs on Ubicloud; Windows, delayed-comment, and
scheduled work runs on GitHub-hosted runners. Reusable workflows keep their
callee-owned runner selection.

Run with:

    pytest tests/workflow_contracts/runner_placement_test.py
"""

import re

import yaml
from feature_off_lane import unexpected_direct_workspace_test_steps
from runner_label_support import (
    FORK_FALLBACK_LINUX_LABEL,
    collapse_label_whitespace as _collapse_label_whitespace,
)
from source_build_support import source_build_violations
from workflow_queries import coverage_calling_jobs as _coverage_calling_jobs
from workflow_queries import workflow_names as _workflow_names
from workflow_support import (
    GITHUB_HOSTED_LINUX,
    GITHUB_HOSTED_WINDOWS,
    ROOT,
    UBICLOUD_LINUX_LABEL,
)
from workflow_support import (
    job as _job,
)
from workflow_support import (
    step_index as _step_index,
)
from workflow_support import (
    steps as _steps,
)

# One Linux lane on the recipe's starting shape, retained because the sampler
# measured a peak far below the smaller shape's memory. One lane, because
# `--all-features` enables
# `strict-compile-time-validation`, which only implies
# `compile-time-validation` and conflicts with no other feature.
# The Linux lane's label is a conditional expression, so this comparison is
# against the expression's text. Its guard and arms are asserted separately,
# and whitespace-tolerantly, in `runner_label_shape_test`; here it is only
# required to be the one the repository settled on.
# `platform` and `feature-set` carry no behaviour. They exist so the job's
# `name` can say which lane a check belongs to without interpolating the
# runner label, which `job_name_shape_test` holds it to.
EXPECTED_BUILD_MATRIX = [
    {
        "os": FORK_FALLBACK_LINUX_LABEL,
        "platform": "linux",
        "feature-set": "default features",
        "rustflags": "-D warnings -Zthreads=8 -Clink-arg=-fuse-ld=mold",
        "coverage": True,
        "features": "",
        "with-default-features": True,
        "tools": True,
        "use-nextest": True,
    },
    {
        "os": GITHUB_HOSTED_WINDOWS,
        "platform": "windows",
        "feature-set": "default features",
        "rustflags": "-D warnings -Zthreads=8",
        "coverage": True,
        "features": "",
        "with-default-features": True,
        "tools": False,
        "use-nextest": False,
    },
    {
        "os": GITHUB_HOSTED_WINDOWS,
        "platform": "windows",
        "feature-set": "strict-compile-time-validation",
        "rustflags": "-D warnings -Zthreads=8",
        "coverage": True,
        "features": "strict-compile-time-validation",
        "with-default-features": False,
        "tools": False,
        "use-nextest": False,
    },
]


def test_one_job_executes_the_workspace_suite() -> None:
    """No two jobs may duplicate the executed set on one event.

    Three jobs call the coverage driver, and they are disjoint in time rather
    than in content: the merge gate measures a pull request, and
    `coverage-main.yml`'s two jobs measure the trunk, because CV-005 puts the
    CodeScene upload and the ratchet baselines on a workflow no pull request
    can reach. There are two of them because `generate-coverage` keys the
    baseline by `runner.os`: one Linux writer and one Windows writer, since
    no platform may go unratcheted. They deliberately run the same sets the
    gate does, which is what makes the baselines comparable with what the
    ratchet checks. A third, `coverage-warmup`, compiles the Linux
    instrumented build without running it, to keep the compiler cache the
    gate reads warm: the Linux measuring job runs on a GitHub-hosted runner,
    whose cache no Ubicloud lane reads, so it cannot do that itself. The
    shared CV-005 pairings hold the inputs equal and the events apart; the
    set is named here so a further caller, which would be a genuine
    duplicate, fails.

    One direct runner is permitted: the blocking ``--no-default-features``
    leg in the Linux merge gate. It selects ``-p rstest-bdd`` with the default
    features off, a feature graph no coverage caller selects, so it is a
    disjoint execution rather than a duplicate of one.
    """
    coverage_callers = _coverage_calling_jobs()
    unexpected = unexpected_direct_workspace_test_steps()
    assert coverage_callers == [
        "ci.yml:build-test",
        "coverage-main.yml:coverage-upload",
        "coverage-main.yml:coverage-warmup",
        "coverage-main.yml:coverage-baseline-windows",
    ], (
        "only the merge gate, the trunk's two baseline writers and the Linux "
        "cache warm-up may run the coverage driver; a further job with the "
        "same platform and features would execute nothing new, got "
        f"{coverage_callers}"
    )
    assert not unexpected, (
        "the coverage action is the only all-features workspace test "
        "execution, and the one permitted direct runner is the "
        f"--no-default-features leg; found {unexpected}"
    )


def test_linux_coverage_is_the_only_all_features_linux_test_execution() -> None:
    """One instrumented run covers the whole workspace and every feature.

    The feature-off leg beside it is not a second execution of that set: it
    selects one crate with the default features off, a graph the instrumented
    run cannot reach. The placement contract still rejects any other direct
    runner.
    """
    steps = _steps(_job("ci.yml", "build-test"))
    generator = steps[_step_index(steps, "Test and Measure Coverage (Linux)")]
    assert generator.get("if") == (
        "${{ runner.os == 'Linux' && github.event_name == 'pull_request' }}"
    ), (
        "the Linux coverage step must own every Linux lane it runs on, and "
        "run on pull requests only: the trunk generation belongs to "
        "coverage-main.yml, which owns the baseline and the upload"
    )
    assert "continue-on-error" not in generator, (
        "the sole all-features Linux test execution must fail the build"
    )
    inputs = generator.get("with")
    assert isinstance(inputs, dict), "the coverage step must declare inputs"
    assert inputs.get("all-features") == "true", (
        "the single execution must enable every feature, which is what makes "
        "a separate strict-compile-time-validation lane redundant"
    )
    assert inputs.get("all-targets") == "true", (
        "the single execution must build every target"
    )
    assert inputs.get("use-cargo-nextest") == "true", (
        "the Linux lane runs nextest under llvm-cov"
    )
    assert inputs.get("with-ratchet") == "true", (
        "the sole Linux lane owns the ratchet baseline"
    )
    assert inputs.get("doctests") == "true", (
        "llvm-cov's nextest path cannot execute doc tests, so the action must "
        "run them after the instrumented run with the same feature selection"
    )
    assert "features" not in inputs, (
        "an explicit feature list would contradict all-features"
    )
    unexpected = unexpected_direct_workspace_test_steps()
    assert not unexpected, (
        "the coverage action is the only all-features workspace test "
        "execution, and the one permitted direct runner is the "
        f"--no-default-features leg; found {unexpected}"
    )


def test_registered_self_hosted_labels_match_the_matrix() -> None:
    """Actionlint must know every intentional self-hosted label, and no more."""
    configuration = yaml.safe_load(
        (ROOT / ".github" / "actionlint.yaml").read_text(encoding="utf-8")
    )
    assert isinstance(configuration, dict), "actionlint.yaml must parse to a mapping"
    self_hosted = configuration.get("self-hosted-runner")
    assert isinstance(self_hosted, dict), "actionlint.yaml must declare runner labels"
    assert self_hosted.get("labels") == [UBICLOUD_LINUX_LABEL], (
        "actionlint.yaml must register exactly the Ubicloud labels the "
        "repository uses; GitHub-hosted labels need no registration"
    )


def test_build_matrix_keeps_least_privilege_and_no_retired_provider() -> None:
    """Keep the matrix read-only and free of the retired Namespace wiring."""
    build_test = _job("ci.yml", "build-test")
    assert build_test.get("permissions") == {"contents": "read"}, (
        "ci.yml:build-test must retain contents: read as its only token permission"
    )
    action_uses = [str(step.get("uses", "")) for step in _steps(build_test)]
    for retired_prefix in ("namespacelabs/nscloud-setup@", "namespacelabs/"):
        assert not any(uses.startswith(retired_prefix) for uses in action_uses), (
            f"ci.yml:build-test must not reference {retired_prefix}"
        )


def test_build_matrix_uses_shared_nixie_installer() -> None:
    """Install both pinned tools before validation without a browser backend."""
    steps = _steps(_job("ci.yml", "build-test"))
    install_index = _step_index(steps, "Install Nixie")
    install_step = steps[install_index]
    assert install_index < _step_index(steps, "Nixie"), "Install Nixie before use"
    assert install_step.get("if") == "${{ matrix.tools }}", (
        "Only tools lanes should install Nixie"
    )
    assert re.fullmatch(
        r"leynos/shared-actions/\.github/actions/install-nixie@[0-9a-f]{40}",
        str(install_step.get("uses", "")),
    ), "Pin the shared Nixie installer by commit"
    assert install_step.get("with") == {
        "nixie-version": "${{ env.NIXIE_CLI_VERSION }}",
        "merman-version": "${{ env.MERMAN_CLI_VERSION }}",
    }, "Install the Nixie and Merman versions in the tool cache key"
    for step in steps:
        assert not re.search(
            r"@mermaid-js/|puppeteer|chrome-headless-shell|\bmmdc\b",
            str(step.get("run", "")),
            re.IGNORECASE,
        ), f"Unexpected browser dependency in {step.get('name')}"


def test_whitaker_uses_shared_pinned_installer_action() -> None:
    """Require the shared action in the lint job, with the caller owning caches."""
    assert "Install Whitaker" not in {
        step.get("name") for step in _steps(_job("ci.yml", "build-test"))
    }, "ci.yml:build-test must not install Whitaker; the lint job owns it"
    steps = _steps(_job("ci.yml", "lint"))
    install_step = steps[_step_index(steps, "Install Whitaker")]
    assert "if" not in install_step, (
        "ci.yml:Install Whitaker must run on every lint run"
    )
    assert re.fullmatch(
        r"leynos/shared-actions/\.github/actions/install-whitaker@[0-9a-f]{40}",
        str(install_step.get("uses", "")),
    ), "ci.yml:Install Whitaker must pin the shared installer action"
    assert install_step.get("with") == {
        "installer-version": "${{ env.WHITAKER_INSTALLER_VERSION }}",
        "cache-provider": "external",
    }, "ci.yml:Install Whitaker must pass the installer pin and cede caching"
    assert "run" not in install_step, (
        "ci.yml:Install Whitaker must not duplicate the shared installer action"
    )
    assert not any(step.get("name") == "Expose user-local tools" for step in steps), (
        "ci.yml must not shadow Cargo-installed tools with an XDG PATH override"
    )


def test_windows_lane_installs_only_the_missing_prerequisite() -> None:
    """GitHub-hosted Windows ships Git, Bash, and Chocolatey, but not Make."""
    steps = _steps(_job("ci.yml", "build-test"))
    setup_index = _step_index(steps, "Install GNU Make")
    setup = steps[setup_index]
    assert setup.get("if") == "${{ runner.os == 'Windows' }}", (
        "the GNU Make prerequisite must not run on Linux"
    )
    assert setup.get("shell") == "pwsh", "the Windows prerequisite must use PowerShell"
    script = str(setup.get("run", ""))
    assert "choco install make --yes --no-progress" in script, (
        "`make publish-check` runs on every lane, so Windows must install Make"
    )
    for redundant_probe in ("Get-Command git", "Get-Command bash", "Get-Command choco"):
        assert redundant_probe not in script, (
            f"the GitHub-hosted Windows image already provides {redundant_probe!r}"
        )
    assert setup_index < _step_index(steps, "Checkout"), (
        "GNU Make must be ready before repository code runs"
    )


def test_external_reusable_workflows_keep_callee_owned_runners() -> None:
    """Keep externally owned reusable jobs free to select their own runners."""
    for workflow_name, job_name in (
        ("mutation-testing.yml", "mutation"),
        ("dependabot-automerge.yml", "automerge"),
        ("delayed-pr-comment.yml", "delayed-comment"),
    ):
        job = _job(workflow_name, job_name)
        uses = str(job.get("uses", ""))
        assert uses.startswith("leynos/shared-actions/.github/workflows/"), (
            f"{workflow_name}:{job_name} must remain a shared reusable workflow"
        )
        assert "runs-on" not in job, (
            f"{workflow_name}:{job_name} must leave runner selection to its callee"
        )


def test_scheduled_and_administrative_jobs_stay_github_hosted() -> None:
    """Non-blocking work must not consume paid Ubicloud capacity."""
    for workflow_name, job_name in (
        ("refresh-derived-fixture-lockfiles.yml", "refresh-lockfiles"),
    ):
        job = _job(workflow_name, job_name)
        assert job.get("runs-on") == GITHUB_HOSTED_LINUX, (
            f"{workflow_name}:{job_name} must stay on {GITHUB_HOSTED_LINUX}"
        )


def test_workflows_never_fall_back_to_a_source_build() -> None:
    """Fail closed when a trusted prebuilt binary is unavailable."""
    workflow_directory = ROOT / ".github" / "workflows"
    for name in _workflow_names():
        workflow_path = workflow_directory / name
        text = workflow_path.read_text(encoding="utf-8")
        violations = source_build_violations(text)
        assert not violations, (
            f"{workflow_path.name} must not compile a tool from source; found "
            f"{violations}. Install a checksum-verified or signed prebuilt "
            "binary instead, or add an exact reviewed exception"
        )
        assert "taiki-e/install-action" not in text, (
            f"{workflow_path.name} must not use taiki-e/install-action without a "
            "reviewed 'fallback: none' exception"
        )
        assert "nscloud-cache-action" not in text, (
            f"{workflow_path.name} must not retain the retired Namespace cache "
            "action; Ubicloud runners have no persistent volume"
        )
        if "cargo binstall" in text:
            assert "--disable-strategies compile" in text, (
                f"{workflow_path.name} must disable Binstall's compile strategy "
                "so a missing binary fails the job"
            )
