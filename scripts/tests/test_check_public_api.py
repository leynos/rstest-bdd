"""Behavioural tests for the recorded public-API gate.

The gate is driven through ``main`` in this process with the ``cargo`` subprocess
seam replaced by :class:`public_api_gate_support.FakeCargo`. Each test builds its
own repository root under ``tmp_path``, so the checkout's own recording is never
read or written, and the fake reports the argument vector and environment the
gate really used. The genuine process boundary is covered separately.
"""

import os
import stat
import typing as typ

import pytest
from public_api_gate_support import (
    CONFIGURATION,
    HARNESS_RECORDED,
    LISTING,
    PATTERNS_LISTING,
    PATTERNS_RECORDED,
    RECORDED,
    Gate,
    build_gate,
    symlink_loop,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


@pytest.fixture
def gate(tmp_path: Path) -> Gate:
    """Create the isolated repository root and stand-in this module drives."""
    return build_gate(tmp_path)


def assert_contains(output: str, expected: tuple[str, ...]) -> None:
    """Assert that *output* carries every string in *expected*."""
    missing = [needle for needle in expected if needle not in output]
    assert not missing, f"output is missing {missing}:\n{output}"


def test_matching_surface_passes_and_reports_the_published_delta(
    gate: Gate,
) -> None:
    """An agreeing surface exits zero and names the published comparison."""
    result = gate.run()
    assert result.returncode == 0, result.stderr
    assert_contains(
        result.stdout,
        (
            "public API matches",
            "compared with published 0.6.0",
            "1 added, 0 removed, 0 changed",
        ),
    )


@pytest.mark.parametrize("inherited", [None, "true"])
def test_gate_sets_the_network_override_only_for_its_children(
    gate: Gate, inherited: str | None, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Every stand-in invocation receives CARGO_NET_OFFLINE=false.

    `inherited` runs the gate both with no offline setting and with one forced
    to `true` in the ambient environment, so an unconditional override is
    distinguishable from a `setdefault` that would defer to an inherited value.
    """
    if inherited is not None:
        monkeypatch.setenv("CARGO_NET_OFFLINE", inherited)
    else:
        monkeypatch.delenv("CARGO_NET_OFFLINE", raising=False)
    result = gate.run()
    assert result.returncode == 0, result.stderr
    environments = gate.child_environments()
    assert environments, "the stand-in must have run"
    assert all(value == "CARGO_NET_OFFLINE=false" for value in environments), (
        "the gate must enable registry access for its own children"
    )
    assert os.environ.get("CARGO_NET_OFFLINE") == inherited, (
        "the override must not leak into the gate's own process"
    )


def test_unrecorded_addition_exits_one_and_shows_the_diff(gate: Gate) -> None:
    """A changed surface fails until the recording is updated."""
    gate.listing.write_text(f"{LISTING}pub fn rstest_bdd::third\n", encoding="utf-8")
    result = gate.run()
    assert result.returncode == 1, "an unrecorded decision must fail the gate"
    assert_contains(
        result.stderr,
        (
            "differs from the recorded surface",
            "+pub fn rstest_bdd::third",
            "make update-public-api",
        ),
    )
    recorded = (gate.root / RECORDED).read_text(encoding="utf-8")
    assert recorded == LISTING, "a failed check must not rewrite the recording"


def test_prelude_addition_is_called_out_on_failure(gate: Gate) -> None:
    """An added prelude item carries the glob-import warning."""
    gate.listing.write_text(
        f"{LISTING}pub struct rstest_bdd::prelude::Slot\n",
        encoding="utf-8",
    )
    result = gate.run()
    assert result.returncode == 1, "an unrecorded prelude addition must fail"
    assert "prelude additions can break glob importers" in result.stderr, (
        "the glob-import hazard must be named"
    )
    assert "rstest_bdd::prelude::Slot" in result.stderr, (
        "the prelude item must be listed"
    )


def test_missing_recording_exits_two_and_names_the_update_target(gate: Gate) -> None:
    """A repository without a recording cannot pass the gate."""
    (gate.root / RECORDED).unlink()
    result = gate.run()
    assert result.returncode == 2, "a missing recording is a gate error"
    assert "recorded surface is missing" in result.stderr, (
        "the missing file must be named"
    )
    assert "make update-public-api" in result.stderr, (
        "the remedy must name the recording target"
    )


def test_listing_failure_exits_two_and_preserves_the_tool_error(gate: Gate) -> None:
    """A failed listing is a gate error with the tool's standard error."""
    result = gate.run(
        overrides={
            "FAKE_LISTING_STATUS": "101",
            "FAKE_LISTING_STDERR": "error: could not build rustdoc JSON\n",
        }
    )
    assert result.returncode == 2, "a failed listing must not be reported as drift"
    assert "could not run cargo-public-api" in result.stderr, (
        "the failed tool must be named"
    )
    assert "could not build rustdoc JSON" in result.stderr, (
        "the tool's standard error must survive"
    )


def test_timeout_exits_two_and_names_the_bound(gate: Gate) -> None:
    """A child that outlives its bound is a gate error, not a hang."""
    result = gate.run(overrides={"FAKE_TIMEOUT": "1"})
    assert result.returncode == 2, "a timed-out command must not pass the gate"
    assert "timed out" in result.stderr, "the timeout must be named"
    assert "terminated" in result.stderr, "the message must say the tree was ended"


def test_registry_failure_exits_two_and_names_the_offline_override(gate: Gate) -> None:
    """A failed published diff is reported with its registry context."""
    result = gate.run(
        overrides={
            "FAKE_DIFF_STATUS": "101",
            "FAKE_DIFF_STDERR": "error: failed to download `rstest-bdd v0.6.0`\n",
        }
    )
    assert result.returncode == 2, "a registry failure must not pass the gate"
    assert_contains(
        result.stderr,
        (
            "against published 0.6.0",
            "CARGO_NET_OFFLINE=false",
            "failed to download",
        ),
    )


def test_drift_and_a_registry_failure_exit_two(gate: Gate) -> None:
    """A registry failure is status 2 even when the surface also drifted."""
    gate.listing.write_text(f"{LISTING}pub fn rstest_bdd::third\n", encoding="utf-8")
    result = gate.run(overrides={"FAKE_DIFF_STATUS": "101"})
    assert result.returncode == 2, "a registry failure must win over drift"
    assert "differs from the recorded surface" in result.stderr, (
        "the drift must still be reported"
    )


def test_unparsable_published_diff_keeps_the_drift_report(gate: Gate) -> None:
    """A parse failure still shows the surface diff and update instruction."""
    gate.listing.write_text(f"{LISTING}pub fn rstest_bdd::third\n", encoding="utf-8")
    gate.published.write_text("nonsense with no heading\n=====\n", encoding="utf-8")
    result = gate.run()
    assert result.returncode == 2, "a parse failure is a gate error"
    assert "differs from the recorded surface" in result.stderr, (
        "the drift must still be reported despite the parse failure"
    )
    assert "make update-public-api" in result.stderr, (
        "the recording instruction must still be shown"
    )


def test_wrong_tool_version_exits_two_and_names_the_pin(gate: Gate) -> None:
    """The recording is only meaningful with the pinned tool."""
    result = gate.run(overrides={"FAKE_VERSION_OUTPUT": "cargo-public-api 0.52.0"})
    assert result.returncode == 2, "a mismatched tool must not run the gate"
    assert "0.53.0 is required, found 0.52.0" in result.stderr, (
        "the expected and found versions must be named"
    )
    assert "cargo install cargo-public-api --version 0.53.0" in result.stderr, (
        "the install remedy must be named"
    )


def test_a_warning_line_does_not_change_the_version(gate: Gate) -> None:
    """The version is read from the tool's own line, not the last token."""
    warning = "warning: rustc 1.99.0 is old\ncargo-public-api 0.53.0"
    result = gate.run(overrides={"FAKE_VERSION_OUTPUT": warning})
    assert result.returncode == 0, result.stderr


def test_empty_listing_is_refused(gate: Gate) -> None:
    """An empty output is a failed run, not a recorded empty surface."""
    gate.listing.write_text("\n", encoding="utf-8")
    result = gate.run()
    assert result.returncode == 2, "an empty surface must not pass"
    assert "no public items" in result.stderr, "the empty result must be named"


def test_update_records_atomically_and_repeats_identically(gate: Gate) -> None:
    """Recording twice yields the same bytes and leaves no temporary file."""
    surface = f"{LISTING}pub fn rstest_bdd::third\n"
    gate.listing.write_text(surface, encoding="utf-8")
    first = gate.run("--update")
    assert first.returncode == 0, first.stderr
    recorded = (gate.root / RECORDED).read_text(encoding="utf-8")
    assert recorded == surface, "the update must record the generated surface"
    second = gate.run("--update")
    assert second.returncode == 0, second.stderr
    assert (gate.root / RECORDED).read_text(encoding="utf-8") == recorded, (
        "a repeated update must be byte-identical"
    )
    facade_line = next(
        line for line in second.stdout.splitlines() if str(RECORDED) in line
    )
    assert "0 added, 0 removed" in facade_line, (
        "the repeated update must report no change on the facade recording"
    )
    expected = {
        CONFIGURATION.name,
        "harness.toml",
        "patterns.toml",
        RECORDED.name,
        "rstest-bdd-harness.api",
        "rstest-bdd-patterns.api",
    }
    leftovers = sorted(
        path.name
        for path in (gate.root / RECORDED).parent.iterdir()
        if path.name not in expected
    )
    assert not leftovers, f"the atomic write must leave no temporary file: {leftovers}"


def test_update_reports_prelude_additions(gate: Gate) -> None:
    """Recording a prelude addition reminds the author of the changelog rule."""
    surface = f"{LISTING}pub struct rstest_bdd::prelude::Slot\n"
    gate.listing.write_text(surface, encoding="utf-8")
    result = gate.run("--update")
    assert result.returncode == 0, result.stderr
    assert "updated" in result.stdout, "the recording change must be reported"
    assert "prelude additions can break glob importers" in result.stdout, (
        "the admission-bar reminder must be printed"
    )


def test_update_creates_a_missing_recording(gate: Gate) -> None:
    """A missing recording is created rather than refused in update mode."""
    (gate.root / RECORDED).unlink()
    result = gate.run("--update")
    assert result.returncode == 0, result.stderr
    assert "created" in result.stdout, "the creation must be reported"
    assert (gate.root / RECORDED).read_text(encoding="utf-8") == LISTING, (
        "the update must create the recorded surface"
    )


def test_unknown_configuration_key_exits_two(gate: Gate) -> None:
    """A configuration typo must fail with the offending key named."""
    (gate.root / CONFIGURATION).write_text(
        'package = "rstest-bdd"\npublished-version = "0.6.0"\nunknown = true\n',
        encoding="utf-8",
    )
    result = gate.run()
    assert result.returncode == 2, "an invalid configuration must not run"
    assert "unknown configuration keys: unknown" in result.stderr, (
        "the offending key must be named"
    )


def test_missing_configuration_exits_two(gate: Gate) -> None:
    """A missing configuration is a gate error with the path named."""
    (gate.root / CONFIGURATION).unlink()
    result = gate.run()
    assert result.returncode == 2, "a missing configuration must not run"
    assert "gate configuration is missing" in result.stderr, (
        "the missing configuration must be named"
    )


def test_published_prelude_addition_is_reported_on_success(gate: Gate) -> None:
    """A matching recording still reports the published prelude delta."""
    result = gate.run()
    assert result.returncode == 0, result.stderr
    assert "prelude additions can break glob importers" in result.stdout, (
        "the published prelude addition must carry the glob-import warning"
    )
    assert "rstest_bdd::prelude::Slot" in result.stdout, (
        "the published prelude addition must be listed"
    )


def test_unstartable_cargo_is_a_gate_error(gate: Gate, tmp_path: Path) -> None:
    """A missing cargo executable is status 2, not an uncaught exception."""
    missing = tmp_path / "no-such-cargo"
    result = gate.run_with_cargo(missing)
    assert result.returncode == 2, "a process that cannot start is a gate error"
    assert "could not run cargo-public-api" in result.stderr, (
        "the unstartable tool must be reported as a gate error"
    )
    assert str(missing) in result.stderr, "the failing command must be named"


def test_any_surface_disagreement_fails_the_combined_run(gate: Gate) -> None:
    """Every surface is checked; one disagreement fails the whole gate."""
    harness = gate.root / HARNESS_RECORDED
    harness.write_text(
        f"{LISTING}pub fn rstest_bdd::only_in_the_recorded_harness\n",
        encoding="utf-8",
    )
    result = gate.run()
    assert result.returncode == 1, "a harness-surface decision must fail the gate"
    assert "rstest-bdd-harness" in result.stderr, "the failing surface must be named"


def test_the_patterns_surface_is_checked(gate: Gate) -> None:
    """A patterns-only disagreement fails; the surface is not skipped."""
    patterns = gate.root / PATTERNS_RECORDED
    patterns.write_text(
        f"{PATTERNS_LISTING}pub rstest_bdd_patterns::StepKeyword::Extra\n",
        encoding="utf-8",
    )
    result = gate.run()
    assert result.returncode == 1, "a patterns-surface decision must fail the gate"
    assert "rstest-bdd-patterns" in result.stderr, (
        "the patterns surface must be checked, not skipped"
    )


@pytest.mark.skipif(
    os.name != "posix",
    reason="Windows has no umask, so there is no mode to derive",
)
def test_update_keeps_the_recording_mode(gate: Gate) -> None:
    """The recording gets the ambient normal-write mode, POSIX only."""
    surface = f"{LISTING}pub fn rstest_bdd::third\n"
    gate.listing.write_text(surface, encoding="utf-8")
    reference = (gate.root / RECORDED).with_name("normal-mode.api")
    reference.write_text("reference\n", encoding="utf-8")
    result = gate.run("--update")
    assert result.returncode == 0, result.stderr
    mode = stat.S_IMODE((gate.root / RECORDED).stat().st_mode)
    expected = stat.S_IMODE(reference.stat().st_mode)
    assert mode == expected, (
        f"the recording must carry the normal-write mode {expected:o}, got {mode:o}"
    )


def test_unwritable_recording_is_a_gate_error(gate: Gate) -> None:
    """A filesystem failure during update is status 2, not unrecorded status 1."""
    surface = f"{LISTING}pub fn rstest_bdd::third\n"
    gate.listing.write_text(surface, encoding="utf-8")
    recorded = gate.root / RECORDED
    recorded.unlink()
    recorded.mkdir()
    result = gate.run("--update")
    assert result.returncode == 2, "a write failure must not read as unrecorded"
    assert "could not read or write" in result.stderr, (
        "the filesystem failure must be reported as a gate error"
    )


def test_an_unresolvable_cache_path_exits_two(
    gate: Gate, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A cache path that cannot be resolved is status 2, not uncaught status 1."""
    loop = symlink_loop(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(loop))
    result = gate.run()
    assert result.returncode == 2, "a cache resolution failure must be a gate error"
    assert "could not resolve cache path" in result.stderr, "the path must be named"
    assert "Traceback" not in result.stderr, "no traceback may escape"
