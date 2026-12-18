"""Contract tests for the opt-in deep queue preparation routing.

``make prepare-nested-fixtures`` warms the trybuild fixture build trees, and
``DEEP_QUEUE_PREPARE=1`` routes that warm-up, and only that warm-up, through
nextest's ``local-deep-queue`` profile. The contract is about which command
receives which profile, so these tests expand the Makefile with ``--dry-run``
and read the commands Make would run rather than pinning recipe text.
"""

import os
import re
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - invokes the trusted repository Makefile with fixed arguments.
import tomllib
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
NEXTEST_CONFIG = REPO_ROOT / ".config" / "nextest.toml"

#: The target that warms the trybuild fixture build trees.
PREPARE = "prepare-nested-fixtures"

#: The target whose timed pass the preparation serves.
SUITE = "test"

#: The Make variable that opts the preparation into the deeper ceilings.
OPT_IN = "DEEP_QUEUE_PREPARE"

#: The profile the opt-in selects.
DEEP_QUEUE_PROFILE = "local-deep-queue"
#: The profile every local nextest pass selects without the opt-in.
LOCAL_PROFILE = "local"

#: One nextest invocation, up to the end of its shell command.
NEXTEST_INVOCATION = re.compile(r"nextest run[^;]*")


def dry_run(target: str, *assignments: str, opt_in_env: str | None = None) -> str:
    """Return the commands Make would run for *target*.

    Parameters
    ----------
    target : str
        The Makefile target to expand.
    *assignments : str
        Command-line variable assignments, such as ``DEEP_QUEUE_PREPARE=1``.
    opt_in_env : str | None
        A value for ``DEEP_QUEUE_PREPARE`` in the environment, or ``None`` to
        leave the variable unset.

    Returns
    -------
    str
        The expanded recipes. Line continuations are joined, so each shell
        command reads as one line.
    """
    executable = shutil.which("make")
    assert executable is not None, "make must be available to expand the recipes"
    environment = {name: value for name, value in os.environ.items() if name != OPT_IN}
    if opt_in_env is not None:
        environment[OPT_IN] = opt_in_env
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the local Make executable is trusted and the argv is fixed.
        [executable, "--no-print-directory", "--dry-run", target, *assignments],
        cwd=REPO_ROOT,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
        timeout=120,
    )
    assert result.returncode == 0, (
        f"make --dry-run {target} {' '.join(assignments)} failed with "
        f"{result.returncode}: {result.stderr}"
    )
    return re.sub(r"\s*\\\n\s*", " ", result.stdout)


def nextest_invocations(commands: str) -> list[str]:
    """Return every ``cargo nextest run`` invocation in *commands*, in order."""
    return NEXTEST_INVOCATION.findall(commands)


def is_preparation(invocation: str) -> bool:
    """Return whether *invocation* is the filtered preparation pass."""
    return " -E " in invocation


def selects_deep_queue(invocation: str) -> bool:
    """Return whether *invocation* selects the deep queue profile."""
    return f"--profile {DEEP_QUEUE_PROFILE} " in invocation


def selects_local(invocation: str) -> bool:
    """Return whether *invocation* selects the ordinary local profile."""
    return f"--profile {LOCAL_PROFILE} " in invocation


def nextest_filter(invocation: str) -> str:
    """Return the filter expression *invocation* passes with ``-E``."""
    match = re.search(r"-E '(?P<filter>[^']*)'", invocation)
    assert match is not None, f"expected a quoted -E filter in {invocation!r}"
    return match.group("filter")


def deep_queue_override_filter() -> str:
    """Return the filter of the deep queue profile's only override."""
    configuration = tomllib.loads(NEXTEST_CONFIG.read_text(encoding="utf-8"))
    overrides = configuration["profile"][DEEP_QUEUE_PROFILE]["overrides"]
    assert len(overrides) == 1, f"expected one deep queue override, got {overrides!r}"
    return overrides[0]["filter"]


def test_preparation_uses_the_local_profile_when_unset() -> None:
    """Without the opt-in the warm-up selects the ordinary local profile."""
    invocations = nextest_invocations(dry_run(PREPARE))

    assert len(invocations) == 1, f"expected one warm-up, got {invocations!r}"
    assert is_preparation(invocations[0]), (
        f"the warm-up must be filtered to the fixture binaries, got {invocations[0]!r}"
    )
    assert selects_local(invocations[0]), (
        f"the default warm-up must select {LOCAL_PROFILE}, got {invocations[0]!r}"
    )


@pytest.mark.parametrize(
    ("assignments", "opt_in_env"),
    [
        pytest.param((f"{OPT_IN}=1",), None, id="command-line"),
        pytest.param((), "1", id="environment"),
    ],
)
def test_opt_in_routes_the_preparation_through_the_deep_queue_profile(
    assignments: tuple[str, ...], opt_in_env: str | None
) -> None:
    """The exact opt-in selects the deep queue profile for the warm-up."""
    invocations = nextest_invocations(
        dry_run(PREPARE, *assignments, opt_in_env=opt_in_env)
    )

    assert len(invocations) == 1, f"expected one warm-up, got {invocations!r}"
    assert selects_deep_queue(invocations[0]), (
        f"the opted-in warm-up must select {DEEP_QUEUE_PROFILE}, got {invocations[0]!r}"
    )
    assert nextest_filter(invocations[0]) == deep_queue_override_filter(), (
        "the warm-up must select exactly the binaries the deep queue override"
        " configures, or they run under the default 20-minute period"
    )


@pytest.mark.parametrize("value", ["0", "", "true", "yes", "11", "01"])
def test_only_the_exact_value_opts_in(value: str) -> None:
    """Any value other than ``1`` leaves both targets on the default route."""
    assignment = f"{OPT_IN}={value}"

    for target in (PREPARE, SUITE):
        commands = dry_run(target, assignment)
        assert DEEP_QUEUE_PROFILE not in commands, (
            f"{assignment} must not select {DEEP_QUEUE_PROFILE} for {target},"
            f" got {commands!r}"
        )
    warm_up, timed = nextest_invocations(dry_run(SUITE, assignment))
    assert is_preparation(warm_up), "expected a filtered warm-up"
    assert not is_preparation(timed), "the timed run must be unfiltered"
    assert selects_local(warm_up), "the warm-up must use the local profile"
    assert selects_local(timed), "the timed run must use the local profile"


@pytest.mark.parametrize("target", [PREPARE, SUITE])
@pytest.mark.parametrize("opt_in", ["0", "1"])
def test_plain_cargo_precedes_nextest(target: str, opt_in: str) -> None:
    """The CLI and rebuild setup must finish before either nextest clock."""
    commands = dry_run(target, f"{OPT_IN}={opt_in}")
    before, separator, after = commands.partition("nextest run")
    assert separator, "the preparation must precede a nextest run"
    prefetch = "scripts/check_fixture_lockfiles.py --fetch"
    assert commands.count(prefetch) == 1, "fetch fixture locks exactly once"
    assert before.index(prefetch) < before.index("cargo test --locked"), (
        "fetch the fixture locks before building offline"
    )
    setup = re.findall(
        r"cargo test --locked --workspace --all-features "
        r".*?--exact prepare_nested_fixture",
        before,
    )
    assert len(setup) == 1, f"expected one plain Cargo setup, got {setup!r}"
    assert "--test cli --test feature_rebuild_invalidation" in setup[0], (
        "both nested fixture binaries must be prepared"
    )
    assert "--ignored --exact prepare_nested_fixture" in setup[0], (
        "only the ignored fixture setup should run"
    )
    assert "prepare_nested_fixture" not in after, "setup must precede nextest"


def test_suite_prepares_by_default() -> None:
    """The default suite warms trybuild before its unfiltered local pass."""
    commands = dry_run(SUITE)
    warm_up, timed = nextest_invocations(commands)
    assert is_preparation(warm_up), "expected a filtered warm-up"
    assert not is_preparation(timed), "the timed run must be unfiltered"
    assert selects_local(warm_up), "the warm-up must use the local profile"
    assert selects_local(timed), "the timed run must use the local profile"
    assert DEEP_QUEUE_PROFILE not in commands, (
        f"the default suite must not select {DEEP_QUEUE_PROFILE}, got {commands!r}"
    )
    assert commands == dry_run(SUITE, f"{OPT_IN}=0"), (
        "an explicit DEEP_QUEUE_PREPARE=0 must expand exactly as the unset default"
    )


def test_opt_in_never_reaches_the_timed_suite() -> None:
    """``make test DEEP_QUEUE_PREPARE=1`` profiles the warm-up and nothing else."""
    commands = dry_run(SUITE, f"{OPT_IN}=1")
    invocations = nextest_invocations(commands)

    assert [is_preparation(invocation) for invocation in invocations] == [
        True,
        False,
    ], f"expected the warm-up and then the timed pass, got {invocations!r}"
    warm_up, timed = invocations
    assert selects_deep_queue(warm_up), (
        f"the warm-up must select {DEEP_QUEUE_PROFILE}, got {warm_up!r}"
    )
    assert selects_local(timed), (
        f"the timed pass must keep {LOCAL_PROFILE}, got {timed!r}"
    )
    assert commands.count(DEEP_QUEUE_PROFILE) == 1, (
        f"only the warm-up may name {DEEP_QUEUE_PROFILE}, got {commands!r}"
    )


def test_cargo_test_fallback_never_names_a_profile() -> None:
    """``cargo test`` has no profiles, so the fallback must not pass one."""
    commands = dry_run(PREPARE, f"{OPT_IN}=1")
    fallbacks = [
        line for line in commands.splitlines() if re.search(r"cargo\S* test ", line)
    ]

    assert fallbacks, f"expected a cargo test fallback, got {commands!r}"
    for fallback in fallbacks:
        tail = fallback[fallback.rindex(" test ") :]
        assert "--profile" not in tail, (
            f"the cargo test fallback must not name a nextest profile, got {tail!r}"
        )
