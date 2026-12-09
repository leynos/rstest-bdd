"""Property tests for the feature-off lane's command and probe validators.

The contract modules parse input spaces rather than comparing fixed strings:
``shlex.split`` tokenises a ``cargo test`` command, options may appear in any
order, and a probe's failure handler may be a bare command, a direct ``exit``,
or a brace block. A parameterized table can only sample that space, so these
tests state the invariants and let Hypothesis search it.

The properties mirror the validators:
- the package selection accepts exactly ``rstest-bdd`` in every spelling and
  position, and rejects any other package;
- positional arguments are reported as test filters, while package values are
  not;
- every widening or non-running flag is reported wherever it appears;
- a probe assertion accepts only handlers that fail the step, in direct and
  block form.

Run via ``make test-workflow-contracts``.
"""

from feature_off_commands import (
    PACKAGE_NAME,
    _package_violations,
    _positional_arguments,
)
from feature_off_fixtures import VALID_SCRIPT, lane_step, violations_for
from feature_off_probes import probe_violations
from hypothesis import given
from hypothesis import strategies as st

SUITE = "cargo test -p rstest-bdd --all-targets --no-default-features"
POSITIVE = "grep -qF 'diagnostics' <<<\"$with_default\""

VALID_PACKAGE_FORMS = st.sampled_from([
    ["-p", PACKAGE_NAME],
    ["--package", PACKAGE_NAME],
    [f"--package={PACKAGE_NAME}"],
    [f"-p{PACKAGE_NAME}"],
])
INVALID_PACKAGE_NAMES = st.sampled_from([
    "rstest-bdd-macros",
    "rstest-bdd-server",
    "other",
])
FLAGS = st.sampled_from([
    "--all-targets",
    "--no-default-features",
    "--locked",
    "--quiet",
])
POSITIONAL_WORDS = st.sampled_from(["runner_cancel", "filter", "a::b"])


@given(
    package=VALID_PACKAGE_FORMS,
    flags=st.lists(FLAGS, max_size=4),
    position=st.integers(min_value=0, max_value=5),
)
def test_package_selection_accepts_the_runtime_in_any_form(
    package: list[str], flags: list[str], position: int
) -> None:
    """Every valid spelling of the runtime package is accepted in any slot."""
    tokens = list(flags)
    insert_at = position % (len(tokens) + 1)
    tokens[insert_at:insert_at] = package
    line = " ".join(["cargo", "test", *tokens])
    assert not _package_violations(line), (
        f"{line!r} must select {PACKAGE_NAME!r} without a violation"
    )


@given(name=INVALID_PACKAGE_NAMES, form=st.integers(min_value=0, max_value=3))
def test_package_selection_rejects_any_other_package(name: str, form: int) -> None:
    """A sibling package is not the runtime, whatever spelling selects it."""
    forms = [
        ["-p", name],
        ["--package", name],
        [f"--package={name}"],
        [f"-p{name}"],
    ]
    line = " ".join(["cargo", "test", *forms[form], "--all-targets"])
    assert _package_violations(line), (
        f"{line!r} must be rejected because it selects {name!r}"
    )


@given(
    options=st.lists(
        st.sampled_from(["--all-targets", "--no-default-features", "--locked"]),
        max_size=4,
    ),
    positionals=st.lists(POSITIONAL_WORDS, max_size=3),
)
def test_positional_arguments_reports_filters_outside_option_values(
    options: list[str], positionals: list[str]
) -> None:
    """Filter tokens are reported, but a package value is consumed by its option."""
    tokens = [*options, "-p", PACKAGE_NAME, *positionals]
    line = " ".join(["cargo", "test", *tokens])
    assert _positional_arguments(line) == positionals, (
        f"{line!r} must report exactly {positionals!r} as test filters"
    )


WIDENING_FLAGS = st.sampled_from([
    ("--all-features",),
    ("--workspace",),
    ("--features", "diagnostics"),
    ("-Fdiagnostics",),
    ("--no-run",),
    ("--help",),
    ("-h",),
])


@given(flag=WIDENING_FLAGS, position=st.integers(min_value=0, max_value=3))
def test_a_widening_flag_is_reported_wherever_it_appears(
    flag: tuple[str, ...], position: int
) -> None:
    """Every widening or non-running flag is a violation at any position."""
    base = ["-p", PACKAGE_NAME, "--all-targets", "--no-default-features"]
    # Option groups are `-p rstest-bdd`, `--all-targets`, and the feature
    # flag; a flag inserted inside a group would change what `-p` consumes.
    boundaries = (0, 2, 3, 4)
    insert_at = boundaries[position % len(boundaries)]
    suite = " ".join(["cargo", "test", *base[:insert_at], *flag, *base[insert_at:]])
    violations = violations_for(VALID_SCRIPT.replace(SUITE, suite))
    assert any("carries" in violation for violation in violations), (
        f"inserting {flag!r} must be reported, got {violations}"
    )


FAILING_HANDLERS = st.sampled_from([
    "",
    "|| exit 1",
    "|| exit 2",
    "|| exit 257",
    "|| false",
    "|| { exit 1; }",
    "|| {\n  echo 'checking for diagnostics' >&2\n  exit 1\n}",
    '|| {\n  echo "checking \\" for diagnostics" >&2\n  exit 1\n}',
])
NON_FAILING_HANDLERS = st.sampled_from([
    "|| true",
    "|| exit 0",
    "|| exit 256",
    "|| { exit 0; }",
    "|| { true; }",
    "|| echo ignored",
    "|| false || true",
    "|| { false || true; }",
    "|| if false; then exit 1; fi",
    "|| {\n  if false; then\n    exit 1\n  fi\n}",
    "|| { echo 'missing diagnostics; exit 1;'; }",
    "|| { echo ';' exit 1 ';'; }",
    '|| { echo ";" exit 1 ";"; }',
    r"|| { echo \; exit 1 \; ; }",
    r"|| { echo $'missing diagnostics\'; exit 1; message' \'; }",
    "|| false & wait",
    "|| { false & wait; }",
])


@given(handler=FAILING_HANDLERS)
def test_a_failing_probe_handler_is_accepted(handler: str) -> None:
    """A handler that fails the step, direct or block form, clears the check."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}".rstrip())
    violations = probe_violations(lane_step(run=script))
    assert not any("fail the step" in violation for violation in violations), (
        f"handler {handler!r} must be accepted, got {violations}"
    )


@given(handler=NON_FAILING_HANDLERS)
def test_a_non_failing_probe_handler_is_rejected(handler: str) -> None:
    """A handler that succeeds cannot certify a missing marker."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} {handler}".rstrip())
    violations = probe_violations(lane_step(run=script))
    assert any("fail the step" in violation for violation in violations), (
        f"handler {handler!r} must be rejected, got {violations}"
    )


@given(status=st.integers(min_value=-1000, max_value=1000))
def test_exit_status_is_evaluated_modulo_256(status: int) -> None:
    """Bash returns the requested status modulo 256."""
    script = VALID_SCRIPT.replace(POSITIVE, f"{POSITIVE} || exit {status}")
    violations = probe_violations(lane_step(run=script))
    rejected = any("fail the step" in violation for violation in violations)
    assert rejected == (status % 256 == 0), (
        f"exit {status} must be {'rejected' if status % 256 == 0 else 'accepted'}, "
        f"got {violations}"
    )
