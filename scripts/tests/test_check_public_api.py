"""Integration tests for the recorded public-API gate.

The gate is exercised as a process, through a recording ``cargo`` stand-in on
its configured ``--cargo`` path. Each test builds its own repository root under
``tmp_path``, so the checkout's own recording is never read or written, and the
stand-in reports the argument vector and environment the gate really used.
"""

import dataclasses
import os
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - invokes the trusted gate script and a stand-in.
import sys
from pathlib import Path

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
GATE_SCRIPT = REPOSITORY_ROOT / "scripts" / "check_public_api.py"
RECORDED = Path("tools") / "public-api" / "rstest-bdd.api"
CONFIGURATION = Path("tools") / "public-api" / "gate.toml"
LISTING = "pub fn rstest_bdd::first\npub struct rstest_bdd::Second\n"
PUBLISHED_DIFF = """\
Removed items from the public API
=================================
(none)

Changed items in the public API
===============================
(none)

Added items to the public API
=============================
+pub struct rstest_bdd::prelude::Slot
"""

FAKE_CARGO = """\
#!/usr/bin/env sh
printf '%s\\n' "$*" >> "$FAKE_CARGO_LOG"
printf 'CARGO_NET_OFFLINE=%s\\n' "${CARGO_NET_OFFLINE:-unset}" >> "$FAKE_ENV_LOG"
mode=listing
for argument in "$@"; do
    if [ "$argument" = "--version" ]; then mode=version; fi
    if [ "$argument" = "diff" ]; then mode=diff; fi
done
case "$mode" in
    version)
        printf '%s\\n' "${FAKE_VERSION_OUTPUT:-cargo-public-api 0.53.0}"
        exit "${FAKE_VERSION_STATUS:-0}"
        ;;
    diff)
        cat "$FAKE_DIFF_FILE"
        printf '%s' "${FAKE_DIFF_STDERR:-}" >&2
        exit "${FAKE_DIFF_STATUS:-0}"
        ;;
    *)
        cat "$FAKE_LISTING_FILE"
        printf '%s' "${FAKE_LISTING_STDERR:-}" >&2
        exit "${FAKE_LISTING_STATUS:-0}"
        ;;
esac
"""

pytestmark = pytest.mark.skipif(
    os.name != "posix",
    reason="the recording cargo stand-in is a POSIX shell script",
)


@dataclasses.dataclass(frozen=True, slots=True)
class Gate:
    """A temporary repository root and the stand-in it drives."""

    root: Path
    fake_cargo: Path
    listing: Path
    published: Path
    cargo_log: Path
    environment_log: Path

    def run(self, *arguments: str) -> subprocess.CompletedProcess[str]:
        """Run the gate against this root and return the completed process."""
        environment = os.environ.copy()
        environment["FAKE_CARGO_LOG"] = str(self.cargo_log)
        environment["FAKE_ENV_LOG"] = str(self.environment_log)
        environment["FAKE_LISTING_FILE"] = str(self.listing)
        environment["FAKE_DIFF_FILE"] = str(self.published)
        # The gate's own configuration sets CARGO_NET_OFFLINE=false for its
        # children; the stand-in records what it actually received.
        environment.pop("CARGO_NET_OFFLINE", None)
        return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the test controls the executable and arguments.
            [
                sys.executable,
                str(GATE_SCRIPT),
                "--root",
                str(self.root),
                "--cargo",
                str(self.fake_cargo),
                "--tool-version",
                "0.53.0",
                *arguments,
            ],
            cwd=REPOSITORY_ROOT,
            env=environment,
            text=True,
            capture_output=True,
            check=False,
        )

    def invocations(self) -> list[str]:
        """Return one line per stand-in invocation, in order."""
        return self.cargo_log.read_text(encoding="utf-8").splitlines()

    def child_environments(self) -> list[str]:
        """Return the CARGO_NET_OFFLINE value each invocation received."""
        return self.environment_log.read_text(encoding="utf-8").splitlines()


@pytest.fixture
def gate(tmp_path: Path) -> Gate:
    """Create an isolated repository root with an agreeing recording."""
    root = tmp_path / "repository"
    (root / CONFIGURATION.parent).mkdir(parents=True)
    (root / CONFIGURATION).write_text(
        'package = "rstest-bdd"\npublished-version = "0.6.0"\n',
        encoding="utf-8",
    )
    (root / RECORDED).write_text(LISTING, encoding="utf-8")
    listing = tmp_path / "listing.txt"
    listing.write_text(LISTING, encoding="utf-8")
    published = tmp_path / "published-diff.txt"
    published.write_text(PUBLISHED_DIFF, encoding="utf-8")
    fake_cargo = tmp_path / "fake-cargo"
    fake_cargo.write_text(FAKE_CARGO, encoding="utf-8")
    fake_cargo.chmod(fake_cargo.stat().st_mode | stat.S_IXUSR)
    cargo_log = tmp_path / "cargo.log"
    environment_log = tmp_path / "environment.log"
    cargo_log.touch()
    environment_log.touch()
    return Gate(
        root=root,
        fake_cargo=fake_cargo,
        listing=listing,
        published=published,
        cargo_log=cargo_log,
        environment_log=environment_log,
    )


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


def test_gate_sets_the_network_override_only_for_its_children(gate: Gate) -> None:
    """Every stand-in invocation receives CARGO_NET_OFFLINE=false."""
    result = gate.run()
    assert result.returncode == 0, result.stderr
    environments = gate.child_environments()
    assert environments, "the stand-in must have run"
    assert all(value == "CARGO_NET_OFFLINE=false" for value in environments), (
        "the gate must enable registry access for its own children"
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


def test_listing_failure_exits_two_and_preserves_the_tool_error(
    gate: Gate,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A failed listing is a gate error with the tool's standard error."""
    monkeypatch.setenv("FAKE_LISTING_STATUS", "101")
    monkeypatch.setenv("FAKE_LISTING_STDERR", "error: could not build rustdoc JSON\n")
    result = gate.run()
    assert result.returncode == 2, "a failed listing must not be reported as drift"
    assert "could not run cargo-public-api" in result.stderr, (
        "the failed tool must be named"
    )
    assert "could not build rustdoc JSON" in result.stderr, (
        "the tool's standard error must survive"
    )


def test_registry_failure_exits_two_and_names_the_offline_override(
    gate: Gate,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A failed published diff is reported with its registry context."""
    monkeypatch.setenv("FAKE_DIFF_STATUS", "101")
    monkeypatch.setenv(
        "FAKE_DIFF_STDERR",
        "error: failed to download `rstest-bdd v0.6.0`\n",
    )
    result = gate.run()
    assert result.returncode == 2, "a registry failure must not pass the gate"
    assert_contains(
        result.stderr,
        (
            "against published 0.6.0",
            "CARGO_NET_OFFLINE=false",
            "failed to download",
        ),
    )


def test_wrong_tool_version_exits_two_and_names_the_pin(
    gate: Gate,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The recording is only meaningful with the pinned tool."""
    monkeypatch.setenv("FAKE_VERSION_OUTPUT", "cargo-public-api 0.52.0")
    result = gate.run()
    assert result.returncode == 2, "a mismatched tool must not run the gate"
    assert "0.53.0 is required, found 0.52.0" in result.stderr, (
        "the expected and found versions must be named"
    )
    assert "cargo install cargo-public-api --version 0.53.0" in result.stderr, (
        "the install remedy must be named"
    )


def test_a_warning_line_does_not_change_the_version(
    gate: Gate,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The version is read from the tool's own line, not the last token."""
    monkeypatch.setenv(
        "FAKE_VERSION_OUTPUT",
        "warning: rustc 1.99.0 is old\ncargo-public-api 0.53.0",
    )
    result = gate.run()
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
    assert "0 added, 0 removed" in second.stdout, (
        "the repeated update must report no change"
    )
    leftovers = sorted(
        path.name
        for path in (gate.root / RECORDED).parent.iterdir()
        if path.name not in {CONFIGURATION.name, RECORDED.name}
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
