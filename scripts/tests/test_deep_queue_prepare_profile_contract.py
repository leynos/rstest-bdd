"""Contract tests for the opt-in deep queue preparation profile.

Issue 1020 records a local ``make test`` whose first preparation test was
killed at the ``local`` profile's 240-minute period while its nested ``cargo``
was still issuing fresh ``rustc`` requests behind 400 to 555 queued compile
requests. The fix adds ``profile.local-deep-queue`` and a Make variable that
selects it for ``prepare-nested-fixtures`` only, leaving the timed passes on
``local``.

These tests pin the routing, not the queue: a live compile queue is neither
available nor deterministic in a test suite. They read the Makefile's recipe
text and its ``--dry-run`` expansion, which prove the profile reaches the
preparation invocation and that the timed passes do not inherit it. The real
deep queue behaviour is accepted separately on a queue-managed host.
"""

import pytest
from makefile_contract_support import (
    DEEP_QUEUE_OPT_IN,
    DEEP_QUEUE_PROFILE,
    LOCAL_PROFILE,
    PINNED_FLAGS,
    PREPARATION_FILTER,
    PREPARATION_MARKER,
    SUITE,
    TARGET,
    dry_run,
    recipe,
)


def test_the_preparation_target_selects_its_profile_through_a_variable() -> None:
    """The warm-up recipe must not hard-code either profile.

    Timeout policy belongs in `.config/nextest.toml`, and the choice between
    its profiles belongs here. A literal ``--profile local`` would make
    ``DEEP_QUEUE_PREPARE=1`` inert, which is the defect the routing tests
    reject.
    """
    nextest_lines = [line for line in recipe(TARGET) if "nextest run" in line]

    assert nextest_lines, f"{TARGET} must run cargo nextest, got {recipe(TARGET)!r}"
    assert all("--profile $(PREPARE_PROFILE)" in line for line in nextest_lines), (
        f"{TARGET} must select its profile through PREPARE_PROFILE, got "
        f"{nextest_lines!r}"
    )


@pytest.mark.parametrize(
    "assignments",
    [("DEEP_QUEUE_PREPARE=0",), ("DEEP_QUEUE_PREPARE=",)],
    ids=["disabled", "empty"],
)
def test_the_preparation_pass_defaults_to_the_local_profile(
    assignments: tuple[str, ...],
) -> None:
    """Anything but the exact opt-in must keep the 240-minute profile.

    The empty value is included because ``ifeq`` compares text, not truth: a
    guard written as ``ifneq ($(DEEP_QUEUE_PREPARE),)`` would turn an empty
    setting into the deep queue mode, and a host that exports the variable as
    an empty string would then lose the standard hang detector.
    """
    nextest_lines = [
        line for line in dry_run(TARGET, *assignments) if "nextest run" in line
    ]

    assert nextest_lines, (
        f"make --dry-run {TARGET} {' '.join(assignments)} printed no nextest line"
    )
    assert all(LOCAL_PROFILE in line for line in nextest_lines), (
        f"{TARGET} with {' '.join(assignments)!r} must keep "
        f"{LOCAL_PROFILE.strip()}, got {nextest_lines!r}"
    )


def test_the_deep_queue_opt_in_selects_the_deep_queue_profile() -> None:
    """``DEEP_QUEUE_PREPARE=1`` must reach the preparation invocation.

    This is the routing the issue exists for: the run that failed at 240
    minutes must be able to select the profile with the 480-minute period.
    """
    nextest_lines = [
        line for line in dry_run(TARGET, DEEP_QUEUE_OPT_IN) if "nextest run" in line
    ]

    assert nextest_lines, (
        f"make --dry-run {TARGET} {DEEP_QUEUE_OPT_IN} printed no nextest line"
    )
    assert all(DEEP_QUEUE_PROFILE in line for line in nextest_lines), (
        f"{TARGET} with {DEEP_QUEUE_OPT_IN} must run "
        f"{DEEP_QUEUE_PROFILE.strip()}, got {nextest_lines!r}"
    )
    assert all(LOCAL_PROFILE not in line for line in nextest_lines), (
        f"{TARGET} with {DEEP_QUEUE_OPT_IN} must not also select the local "
        f"profile, got {nextest_lines!r}"
    )


@pytest.mark.parametrize("value", ["0", "true", "01", "yes"])
def test_only_the_exact_value_enables_the_deep_queue_profile(value: str) -> None:
    """The opt-in is exact; truthy spellings must not select it.

    An operator who writes ``true`` or ``01`` expects the default, and a
    Makefile that accepted them would silently remove the standard hang
    detector. Exact matching also keeps the recovery command in the
    documentation unambiguous.
    """
    nextest_lines = [
        line
        for line in dry_run(TARGET, f"DEEP_QUEUE_PREPARE={value}")
        if "nextest run" in line
    ]

    assert nextest_lines, f"DEEP_QUEUE_PREPARE={value} printed no nextest line"
    assert all(LOCAL_PROFILE in line for line in nextest_lines), (
        f"DEEP_QUEUE_PREPARE={value} must not enable the deep queue profile, "
        f"got {nextest_lines!r}"
    )


def test_the_deep_queue_opt_in_reaches_both_recursive_preparations() -> None:
    """Both warm-ups in ``make test`` must receive the command-line opt-in.

    ``make test`` prepares once with the default flags and once with the D4
    feature-off flags. A command-line variable reaches both recursive calls
    through ``MAKEFLAGS``; an environment or local assignment might not. The
    two timed passes between and after them must still print the local
    profile, so the opt-in changes the warm-up and nothing else.
    """
    lines = dry_run(SUITE, DEEP_QUEUE_OPT_IN)
    deep_lines = [line for line in lines if DEEP_QUEUE_PROFILE in line]
    local_lines = [line for line in lines if LOCAL_PROFILE in line]

    assert len(deep_lines) == 2, (
        f"{SUITE} with {DEEP_QUEUE_OPT_IN} must route both warm-ups to "
        f"{DEEP_QUEUE_PROFILE.strip()}, found {len(deep_lines)}: {deep_lines!r}"
    )
    assert len(local_lines) == 2, (
        f"{SUITE} with {DEEP_QUEUE_OPT_IN} must keep both timed passes on "
        f"{LOCAL_PROFILE.strip()}, found {len(local_lines)}: {local_lines!r}"
    )
    has_workspace_selection = any(
        "--workspace --all-targets --all-features" in line for line in deep_lines
    )
    assert has_workspace_selection, (
        "the first warm-up must keep the default workspace selection, got "
        f"{deep_lines!r}"
    )
    assert any(
        "-p rstest-bdd --all-targets --no-default-features" in line
        for line in deep_lines
    ), f"the D4 warm-up must keep its feature-off selection, got {deep_lines!r}"


def test_every_preparation_pass_keeps_the_filter_and_build_environment() -> None:
    """The profile is the only thing the opt-in may change.

    A preparation run that selected the deep queue profile but lost the
    anchored filter would prepare nothing and exit zero, and one that lost the
    pinned ``RUSTFLAGS`` would write a stamp the timed pass refuses. Both are
    asserted of the expanded recipe, not just the source text.
    """
    recipe_lines = dry_run(TARGET, DEEP_QUEUE_OPT_IN)
    nextest_lines = [line for line in recipe_lines if "nextest run" in line]

    assert nextest_lines, f"{TARGET} with {DEEP_QUEUE_OPT_IN} printed no nextest line"
    assert PREPARATION_FILTER in "\n".join(recipe_lines), (
        f"{TARGET} must keep the anchored preparation filter "
        f"{PREPARATION_FILTER!r}, got {recipe_lines!r}"
    )
    assert "--run-ignored all" not in "\n".join(recipe_lines), (
        f"{TARGET} must activate the hook through a command-local marker, not "
        f"--run-ignored all, got {recipe_lines!r}"
    )
    assert 'RUSTFLAGS="-D warnings' in "\n".join(nextest_lines), (
        f"{TARGET} must keep the pinned build environment expanded, got "
        f"{nextest_lines!r}"
    )


def test_the_no_nextest_fallback_runs_the_same_selection() -> None:
    """A host without nextest must prepare the same tests and environment.

    The fallback cannot select a profile, but it must still run the
    preparation filter's test name under ``PREPARE_FLAGS`` and the pinned
    ``RUSTFLAGS``. Otherwise a deep queue host without nextest would run a
    different preparation from the one the timed suite expects.
    """
    lines = recipe(TARGET)
    fallback_lines = [line for line in lines if "$(CARGO) test" in line]

    assert len(fallback_lines) == 1, (
        f"{TARGET} must keep one cargo test fallback, got {fallback_lines!r}"
    )
    fallback = fallback_lines[0]
    assert "$(PREPARE_FLAGS)" in fallback, (
        f"the fallback must keep PREPARE_FLAGS, got {fallback!r}"
    )
    assert PINNED_FLAGS in fallback, (
        f"the fallback must keep the pinned build environment, got {fallback!r}"
    )
    assert PREPARATION_MARKER in fallback, (
        f"the fallback must set the command-local preparation marker, got {fallback!r}"
    )
    assert "-- --include-ignored" not in "\n".join(lines), (
        f"the fallback must not need ignored-test selection, got {lines!r}"
    )
    assert any(
        line.strip().startswith("nested_fixture_preparation;") for line in lines
    ), f"the fallback must run the preparation test explicitly, got {lines!r}"


def test_a_failed_warm_up_stops_the_timed_suite() -> None:
    """Each warm-up is an ordinary recipe line whose status Make honours.

    A leading ``-``, an ``|| true`` or an ``@-`` would let a failed
    preparation continue into a timed pass that then meets an unprepared
    tree and fails for the wrong reason. The two calls are asserted
    structurally because the property is Make's own exit-status handling.
    """
    warm_up_lines = [
        line for line in recipe(SUITE) if "$(MAKE) prepare-nested-fixtures" in line
    ]

    assert len(warm_up_lines) == 2, (
        f"{SUITE} must invoke the preparation twice, got {warm_up_lines!r}"
    )
    for line in warm_up_lines:
        stripped = line.lstrip()
        assert stripped.startswith("$(MAKE) prepare-nested-fixtures"), (
            f"the warm-up must be an unprefixed recursive make line, got {line!r}"
        )
        assert "||" not in stripped, (
            f"the warm-up must not ignore its own failure, got {line!r}"
        )
