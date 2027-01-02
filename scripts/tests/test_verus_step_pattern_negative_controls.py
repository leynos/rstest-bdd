"""Contracts for the Verus step-pattern negative controls."""

import re
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE = REPO_ROOT / "Makefile"
STEP_ROOT = "verus/step_pattern/negative/"
EXPECTED_STEP_CONTROLS = {
    f"{STEP_ROOT}{root}": f"{STEP_ROOT}{region}"
    for root, region in (
        ("main_n0.rs", "n0_probe.rs:17-17"),
        ("main_n1.rs", "n1_projection.rs:30-38"),
        ("main_n2.rs", "n2_scan.rs:188-188"),
        ("main_n3.rs", "n3_scan.rs:126-126"),
    )
}


def _negative_controls() -> str:
    """Return the Makefile's negative-control variable value."""
    text = MAKEFILE.read_text(encoding="utf-8")
    match = re.search(
        r"^VERUS_NEGATIVE_CONTROLS\s*\?=\s*(?P<value>(?:.*\\\n)*.*)$",
        text,
        flags=re.MULTILINE,
    )
    assert match is not None, "VERUS_NEGATIVE_CONTROLS should be assigned"
    return " ".join(match.group("value").replace("\\\n", " ").split())


def test_step_pattern_controls_expect_the_projection_and_scan_faults() -> None:
    """The step-pattern controls name the faulty projection and scan regions."""
    controls = {
        entry.split(":", 1)[0]: entry.split(":", 1)[1]
        for entry in _negative_controls().split()
        if entry.startswith(STEP_ROOT)
    }
    assert controls == EXPECTED_STEP_CONTROLS, controls
