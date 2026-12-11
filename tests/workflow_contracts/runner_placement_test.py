"""Verify GitHub Actions runner placement and tooling contracts.

Linux developer-blocking work runs on Ubicloud; Windows, delayed-comment, and
scheduled work runs on GitHub-hosted runners. Reusable workflows keep their
callee-owned runner selection.

Run with:

    pytest tests/workflow_contracts/runner_placement_test.py
"""

import re
import tomllib

import yaml
from feature_off_lane import unexpected_direct_workspace_test_steps
from runner_label_support import (
    FORK_FALLBACK_LINUX_LABEL,
)
from runner_label_support import (
    collapse_label_whitespace as _collapse_label_whitespace,
)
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

# The channel `rust-toolchain.toml` pins. The matrix names it explicitly, with a
# host suffix on Windows, so the lanes read it from the file rather than repeat
# a date that Dependabot moves.
PINNED_CHANNEL = tomllib.loads(
    (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8")
)["toolchain"]["channel"]
WINDOWS_TOOLCHAIN = f"{PINNED_CHANNEL}-x86_64-pc-windows-msvc"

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
        "rust-toolchain": PINNED_CHANNEL,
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
        "rust-toolchain": WINDOWS_TOOLCHAIN,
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
        "rust-toolchain": WINDOWS_TOOLCHAIN,
        "rustflags": "-D warnings -Zthreads=8",
        "coverage": True,
        "features": "strict-compile-time-validation",
        "with-default-features": False,
        "tools": False,
        "use-nextest": False,
    },
]


def test_build_matrix_uses_exact_runner_labels() -> None:
    """Keep Linux lanes on Ubicloud and Windows lanes on GitHub-hosted."""
    build_test = _job("ci.yml", "build-test")
    assert build_test.get("runs-on") == "${{ matrix.os }}", (
        "ci.yml:build-test must resolve its runner from matrix.os"
    )
    strategy = build_test.get("strategy")
    assert isinstance(strategy, dict), "ci.yml:build-test must declare strategy"
    matrix = strategy.get("matrix")
    assert isinstance(matrix, dict), "ci.yml:build-test must declare a matrix"
    include = matrix.get("include")
    assert isinstance(include, list), "ci.yml:build-test matrix must declare include"
    # Read through the same collapsing the label parser uses: how the label
    # was written is `runner_label_shape_test`'s contract, not this one's.
    normalized = [
        {**row, "os": _collapse_label_whitespace(row["os"])}
        if isinstance(row, dict) and isinstance(row.get("os"), str)
        else row
        for row in include
    ]
    assert normalized == EXPECTED_BUILD_MATRIX, (
        "ci.yml:build-test must keep one Linux lane and two Windows lanes while "
        f"routing Linux to {UBICLOUD_LINUX_LABEL} (or {GITHUB_HOSTED_LINUX} for "
        f"a fork) and Windows to {GITHUB_HOSTED_WINDOWS}; got {include!r}"
    )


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


def test_shared_cache_keys_name_the_pinned_default_toolchain() -> None:
    """Every toolchain a workflow names comes from ``rust-toolchain.toml``.

    The expectations are derived from the file, and the values compared are read
    out of the workflows, so moving the pin without moving a lane fails here.
    """
    strategy = _job("ci.yml", "build-test").get("strategy")
    assert isinstance(strategy, dict), "ci.yml:build-test must declare strategy"
    matrix = strategy.get("matrix")
    assert isinstance(matrix, dict), "ci.yml:build-test must declare a matrix"
    include = matrix.get("include")
    assert isinstance(include, list), "ci.yml:build-test matrix must declare include"
    in_ci = {row["rust-toolchain"] for row in include if isinstance(row, dict)}
    assert in_ci == {PINNED_CHANNEL, WINDOWS_TOOLCHAIN}, (
        f"ci.yml:build-test names {sorted(in_ci)}; rust-toolchain.toml pins "
        f"{PINNED_CHANNEL}"
    )
    coverage = yaml.safe_load(
        (ROOT / ".github" / "workflows" / "coverage-main.yml").read_text(
            encoding="utf-8"
        )
    )
    assert isinstance(coverage, dict), "coverage-main.yml must parse to a mapping"
    jobs = coverage.get("jobs")
    assert isinstance(jobs, dict), "coverage-main.yml must declare jobs"
    named = {
        job["env"]["RUST_TOOLCHAIN"]
        for job in jobs.values()
        if isinstance(job, dict)
        and isinstance(job.get("env"), dict)
        and "RUST_TOOLCHAIN" in job["env"]
    }
    assert named, "coverage-main.yml must name its toolchain through RUST_TOOLCHAIN"
    assert named <= {PINNED_CHANNEL, WINDOWS_TOOLCHAIN}, (
        f"coverage-main.yml names {sorted(named)}; rust-toolchain.toml pins "
        f"{PINNED_CHANNEL}"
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


def test_build_matrix_installs_merman_without_a_source_build() -> None:
    """Require the pinned prebuilt Merman installation path."""
    steps = _steps(_job("ci.yml", "build-test"))
    merman_step = steps[_step_index(steps, "Install prebuilt Merman CLI")]
    install_command = str(merman_step.get("run"))
    required_fragments = {
        "dfdc2a978a884aa5a2ad5b85285fb5175cb435e82cf96efa860a550749e09d99",
        "sha256sum --check",
        '"$tool_dir/merman-cli" --version',
        "https://github.com/Latias94/merman/releases/download/",
    }
    missing_fragments = sorted(
        fragment for fragment in required_fragments if fragment not in install_command
    )
    assert not missing_fragments, (
        f"ci.yml:Merman installer omits required fragments: {missing_fragments}"
    )
    assert "cargo binstall" not in install_command, (
        "ci.yml:Merman installer must not fall back to a Cargo source build"
    )


def test_whitaker_uses_shared_pinned_installer_action() -> None:
    """Require the shared action, with the caller owning its cached paths."""
    build_test = _job("ci.yml", "build-test")
    steps = _steps(build_test)
    install_step = steps[_step_index(steps, "Install Whitaker")]
    assert install_step.get("if") == "${{ matrix.tools }}", (
        "ci.yml:Install Whitaker must remain limited to Linux tools lanes"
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
        assert "cargo install" not in text, (
            f"{workflow_path.name} must not compile a tool from source; install "
            "a checksum-verified or signed prebuilt binary instead"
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
            assert "--only-signed" in text, (
                f"{workflow_path.name} must require a signed Binstall artefact"
            )
