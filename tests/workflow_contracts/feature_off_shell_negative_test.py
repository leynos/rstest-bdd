"""Negative contracts for the feature-off lane's shell assertions.

These tests drive the probe and shell validators over synthetic handlers. They
are separate from the lane-identity and command-shape negatives so that each
module stays inside the 400-line ceiling and names the boundary it exercises.

Run via ``make test-workflow-contracts``.
"""

import pytest
from feature_off_fixtures import (
    VALID_SCRIPT,
    assert_reported,
    lane_step,
    without_block,
)
from feature_off_probes import (
    DEFAULT_PROBE,
    FEATURE_OFF_PROBE,
    probe_violations,
)

POSITIVE = "grep -qF 'diagnostics' <<<\"$with_default\""
PROBE_MISSING = "must probe the feature graph"
QUOTED_FOR = """|| {
  echo 'checking for diagnostics' >&2
  exit 1
}"""
ESCAPED_QUOTE_FOR = r"""|| {
  echo "checking \" for diagnostics" >&2
  exit 1
}"""
DETACHED_PROBE_SCRIPT = VALID_SCRIPT.replace(
    """without_default="$(
  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
)"
""",
    """without_default=""
cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'
""",
)
COMMENTED_PROBE_SCRIPT = VALID_SCRIPT.replace(
    "  cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
    "  # cargo tree -p rstest-bdd --no-default-features --depth 0 --format '{f}'",
)


def test_a_missing_feature_graph_probe_is_refused() -> None:
    """The lane must prove the marker is visible before it asserts absence."""
    script = without_block(VALID_SCRIPT, "with_default=", ')"')
    assert_reported(script, PROBE_MISSING)


def test_a_probe_without_the_marker_assertion_is_refused() -> None:
    """A probe that never greps the marker proves nothing either."""
    script = "\n".join(
        line for line in VALID_SCRIPT.splitlines() if "grep -qF" not in line
    )
    assert_reported(script, "must assert")


def test_a_missing_negative_graph_assertion_is_refused() -> None:
    """The positive grep must not stand in for the rejecting branch."""
    script = without_block(VALID_SCRIPT, "if grep", "fi")
    assert_reported(script, "must reject")


@pytest.mark.parametrize(
    "handler",
    [
        "|| true",
        "|| exit 0",
        "|| {\n  exit 0\n}",
    ],
    ids=["true", "direct-exit-zero", "block-exit-zero"],
)
def test_a_positive_assertion_that_cannot_fail_is_refused(handler: str) -> None:
    """A handler that succeeds turns a missing marker into success."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_positive_assertion_with_an_and_list_is_refused() -> None:
    """``set -e`` does not stop on the left-hand side of an ``&&`` list."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} && echo marker-present")
    assert_reported(script, "fail the step")


@pytest.mark.parametrize(
    "handler",
    ["|| false || true", "|| { false || true; }"],
    ids=["direct", "block"],
)
def test_a_compound_probe_handler_is_refused(handler: str) -> None:
    """A compound handler can succeed even when it names a failing command."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_nested_positive_handler_is_refused() -> None:
    """A nested condition can make the apparent exit unreachable."""
    handler = """|| {
  if false; then
    exit 1
  fi
}"""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_nested_negative_assertion_is_refused() -> None:
    """The rejecting branch must not hide its exit behind a nested condition."""
    script = VALID_SCRIPT.replace(
        "  exit 1\nfi",
        "  if false; then\n    exit 1\n  fi\nfi",
    )
    assert_reported(script, "must reject")


def test_an_exit_status_that_reduces_to_zero_is_refused() -> None:
    """Bash reduces exit 256 modulo 256, so the handler succeeds."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} || exit 256")
    assert_reported(script, "fail the step")


@pytest.mark.parametrize(
    "handler",
    [QUOTED_FOR, ESCAPED_QUOTE_FOR],
    ids=["single-quoted", "escaped-double-quoted"],
)
def test_a_quoted_diagnostic_does_not_count_as_control_flow(handler: str) -> None:
    """A quoted ``for``, including after an escaped quote, is message text."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    violations = probe_violations(lane_step(run=script))
    assert not any("fail the step" in violation for violation in violations), (
        f"a quoted diagnostic must not reject the handler, got {violations}"
    )


def test_a_quoted_semicolon_is_not_a_command() -> None:
    """A semicolon inside a message must not expose a fake exit command."""
    handler = "|| { echo 'missing diagnostics; exit 1;'; }"
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


@pytest.mark.parametrize(
    "handler",
    [
        "|| { echo ';' exit 1 ';'; }",
        '|| { echo ";" exit 1 ";"; }',
        r"|| { echo \; exit 1 \; ; }",
        r"|| { echo $'missing diagnostics\'; exit 1; message' \'; }",
    ],
    ids=["single-quoted", "double-quoted", "escaped", "ansi-c-quoted"],
)
def test_quoted_and_escaped_semicolons_are_not_commands(handler: str) -> None:
    """Only an unquoted, unescaped semicolon separates commands."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_quoted_brace_does_not_close_the_block() -> None:
    """A brace inside a message must not select a truncated block."""
    handler = "|| { echo 'missing diagnostics; exit 1; }'; }"
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_conditional_positive_assertion_is_refused() -> None:
    """``set -e`` does not stop on a failure in an ``if`` condition."""
    conditional = (
        "if grep -qF 'diagnostics' <<<\"$with_default\"; then echo marker-present; fi"
    )
    script = VALID_SCRIPT.replace(POSITIVE, conditional)
    assert_reported(script, "must assert")


def test_a_multiline_conditional_positive_assertion_is_refused() -> None:
    """A condition opened on the previous line still hides ``grep``'s failure."""
    conditional = (
        "if\n"
        "  grep -qF 'diagnostics' <<<\"$with_default\"\n"
        "then\n"
        "  echo marker-present\n"
        "fi"
    )
    script = VALID_SCRIPT.replace(POSITIVE, conditional)
    assert_reported(script, "must assert")


def test_an_intervening_command_does_not_hide_the_condition() -> None:
    """A command between ``if`` and ``grep`` leaves ``grep`` conditional."""
    conditional = (
        "if\n"
        "  true\n"
        "  grep -qF 'diagnostics' <<<\"$with_default\"\n"
        "then\n"
        "  echo marker-present\n"
        "fi"
    )
    script = VALID_SCRIPT.replace(POSITIVE, conditional)
    assert_reported(script, "must assert")


def test_a_backgrounded_positive_assertion_is_refused() -> None:
    """A backgrounded ``grep`` failure is not observable as the step's status."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} &")
    assert_reported(script, "must assert")


def test_a_piped_positive_assertion_is_refused() -> None:
    """A pipeline would hide the ``grep`` status from a bare ``set -e``."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} | cat")
    assert_reported(script, "must assert")


def test_a_function_bodied_positive_assertion_is_refused() -> None:
    """A never-called function body would not execute the assertion."""
    body = f"f() {{\n  {POSITIVE}\n}}"
    script = VALID_SCRIPT.replace(POSITIVE, body)
    assert_reported(script, "must assert")


def test_a_negated_positive_assertion_is_refused() -> None:
    """A ``!`` prefix inverts the status and hides it from ``set -e``."""
    script = VALID_SCRIPT.replace(POSITIVE, f"! {POSITIVE}")
    assert_reported(script, "must assert")


def test_a_conditional_negative_assertion_is_refused() -> None:
    """An ``&&`` in the condition can make the rejecting branch unreachable."""
    script = VALID_SCRIPT.replace(
        "if grep -qF 'diagnostics' <<<\"$without_default\"; then",
        "if grep -qF 'diagnostics' <<<\"$without_default\" && false; then",
    )
    assert_reported(script, "must reject")


def test_a_probe_with_a_masking_suffix_is_refused() -> None:
    """``|| true`` would hide a failed probe and leave the assertion vacuous."""
    script = VALID_SCRIPT.replace(FEATURE_OFF_PROBE, f"{FEATURE_OFF_PROBE} || true")
    assert_reported(script, PROBE_MISSING)


def test_a_default_probe_with_extra_flags_is_refused() -> None:
    """A prefixed match must not accept a probe reading a different graph."""
    script = VALID_SCRIPT.replace(
        DEFAULT_PROBE, f"{DEFAULT_PROBE} --no-default-features"
    )
    assert_reported(script, PROBE_MISSING)


@pytest.mark.parametrize(
    "handler",
    ["|| false & wait", "|| { false & wait; }"],
    ids=["direct", "block"],
)
def test_a_backgrounded_failure_is_refused(handler: str) -> None:
    """A backgrounded failure is not observable as the handler's status."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}")
    assert_reported(script, "fail the step")


def test_a_backgrounded_negative_assertion_is_refused() -> None:
    """The rejecting branch must not background its failure."""
    script = VALID_SCRIPT.replace("  exit 1\nfi", "  false & wait\nfi")
    assert_reported(script, "must reject")


def test_a_bare_exit_in_the_negative_branch_is_refused() -> None:
    """A bare exit inherits grep's success when the marker is present."""
    script = VALID_SCRIPT.replace("  exit 1", "  exit")
    assert_reported(script, "must reject")


def test_an_inverted_negative_assertion_is_refused() -> None:
    """``-v`` swaps the meaning while every expected substring remains."""
    script = VALID_SCRIPT.replace("if grep -qF", "if grep -vqF")
    assert_reported(script, "must not invert")


def test_an_inverted_positive_assertion_is_refused() -> None:
    """The positive probe must not invert its match either."""
    script = VALID_SCRIPT.replace(
        POSITIVE, "grep -vqF 'diagnostics' <<<\"$with_default\""
    )
    assert_reported(script, "must not invert")


def test_a_reassigned_probe_output_is_refused() -> None:
    """A later empty assignment would make the assertion read nothing."""
    script = VALID_SCRIPT.replace(
        "if grep -qF",
        'without_default=""\nif grep -qF',
    )
    assert_reported(script, PROBE_MISSING)


@pytest.mark.parametrize(
    "script",
    [DETACHED_PROBE_SCRIPT, COMMENTED_PROBE_SCRIPT],
    ids=["detached", "commented-out"],
)
def test_a_missing_bound_probe_is_refused(script: str) -> None:
    """The probe must be a live command substitution bound to its variable."""
    assert_reported(script, PROBE_MISSING)
