"""Contract tests for the ``make test`` fixture-cache hand-off.

The Makefile owns the lifetime of the receipt: it derives one path per
invocation, exports it to the recursive preparation calls and the Nextest
children, reads it from the helper, and removes it after the suite. The
command-trace contract in ``tests/workflow_contracts`` proves that the
children reuse the receipt; these tests prove the suite still validates once,
still runs both feature selections, and never turns the receipt into a
persistent marker.

Run via the ``scripts/tests`` suite that ``make test`` itself executes.
"""

from makefile_contract_support import MAKEFILE, dry_run, recipe

#: The target whose recipe owns the validation.
SUITE = "test"

#: The validator invocation the suite must make exactly once.
VALIDATION = (
    "scripts/validate_fixture_cache.py --validate-all --receipt "
    '"$(RSTEST_BDD_FIXTURE_CACHE_RECEIPT)"'
)


def makefile_text() -> str:
    """Return the Makefile's text, read at call time."""
    return MAKEFILE.read_text(encoding="utf-8")


def test_the_suite_validates_the_cache_once() -> None:
    """One owner per invocation, or the nine fetches repeat in every child."""
    lines = recipe(SUITE)

    matches = [line for line in lines if VALIDATION in line]
    assert len(matches) == 1, (
        f"the suite must validate the fixture cache exactly once, got {matches!r}"
    )


def test_the_validation_precedes_every_nextest_invocation() -> None:
    """The receipt must exist before the first setup command reads it."""
    lines = recipe(SUITE)
    validation = next(index for index, line in enumerate(lines) if VALIDATION in line)
    first_nextest = next(
        index for index, line in enumerate(lines) if "nextest run" in line
    )

    preparation = next(
        index for index, line in enumerate(lines) if "prepare-nested-fixtures" in line
    )

    assert validation < first_nextest, (
        "the owner validation must run before the first Nextest pass"
    )
    assert validation < preparation, (
        "the owner validation must run before the preparation target"
    )


def test_the_receipt_path_is_target_scoped_and_per_invocation() -> None:
    """Only `test` exports a receipt, and only for this make process."""
    text = makefile_text()

    assert "$(shell echo $$$$)" in text, (
        "the receipt path must be derived from this invocation's shell PID, "
        "not from a fixed name a later run could reuse"
    )
    assert (
        "test: export RSTEST_BDD_FIXTURE_CACHE_RECEIPT := "
        "$(CURDIR)/target/fixture-cache/receipt."
    ) in text, (
        "the invocation-scoped path must be exported by the `test` target, so "
        "recursive make and the Nextest children inherit it"
    )
    assert not any(
        line.strip() == "export RSTEST_BDD_FIXTURE_CACHE_RECEIPT"
        for line in text.splitlines()
    ), "a global export would make standalone preparation runs report a missing receipt"


def test_the_receipt_is_removed_after_the_suite() -> None:
    """No persistent cache-warm marker survives a clean suite run."""
    lines = recipe(SUITE)

    assert lines, "the suite must have a recipe"
    cleanup = lines[-1]
    assert cleanup.startswith("rm -f"), (
        f"the suite must remove its receipt at the end, got {cleanup!r}"
    )
    assert "$(RSTEST_BDD_FIXTURE_CACHE_RECEIPT)" in cleanup, (
        "the cleanup must remove the invocation's own receipt"
    )


def test_the_suite_still_runs_four_nextest_passes() -> None:
    """Validation must not replace either feature selection or preparation.

    Two preparation passes and two test passes each inherit the setup
    scripts; the receipt is what makes the repeated fetches unnecessary, not
    a narrowed suite.
    """
    lines = dry_run(SUITE)
    nextest = [line for line in lines if "nextest run --profile" in line]

    assert len(nextest) == 4, (
        "the suite must keep four Nextest invocations: two preparation and "
        f"two test passes, got {len(nextest)}: {nextest!r}"
    )
    assert sum("--no-default-features" in line for line in nextest) == 2, (
        "both the preparation and the test pass must keep the "
        "no-default-features selection"
    )
    assert sum("--all-features" in line for line in nextest) == 2, (
        "both the preparation and the test pass must keep the all-features selection"
    )
