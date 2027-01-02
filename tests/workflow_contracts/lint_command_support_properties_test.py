"""Property tests for the paid-job shell command matcher.

The matcher classifies arbitrary workflow scripts, so the regression table in
``lint_command_support_test.py`` can only sample the input space. These
properties state the invariants the scanner and neutralizer must preserve:

- a forbidden target that appears only inside quoted text or a heredoc body is
  not executable and yields no command;
- a forbidden target at a command boundary outside quoted, comment, or heredoc
  data is reported;
- comment text containing a forbidden target does not change the result;
- changing inert filler words around the same command structure does not
  change the result.

Run via ``make test-workflow-contracts``.
"""

import hypothesis
from hypothesis import given
from hypothesis import strategies as st
from lint_command_support import direct_make_commands

TARGETS = ("make lint", "make typecheck")
_TARGET = st.sampled_from(TARGETS)
_SAFE_TOKEN = st.from_regex(r"[a-z0-9_-]{1,8}", fullmatch=True).filter(
    lambda token: token not in {"make", "lint", "typecheck"}
)
_FILLER = st.lists(_SAFE_TOKEN, min_size=1, max_size=3).map(" ".join)
_DATA_WRAPPERS = st.sampled_from([
    "echo '{target}'",
    'echo "{target}"',
    "cat <<'EOF'\n{target}\nEOF",
    "cat <<EOF\n\\$({target})\nEOF",
])
_COMMAND_TEMPLATES = st.sampled_from([
    "{filler}\n{target}",
    "{filler}; {target}",
    "{filler} && {target}",
    "{filler} || {target}",
    "if true; then {target}; fi",
    "2>/dev/null {target}",
    "OUT=1 {target}",
    "{{ {target}; }}",
])
_BASES = st.sampled_from([
    "echo '{target}'",
    'echo "{target}"',
    "cat <<'EOF'\n{target}\nEOF",
    "{target} >/dev/null",
])


@given(target=_TARGET, wrapper=_DATA_WRAPPERS)
@hypothesis.settings(
    max_examples=25,
    # No deadline: each example scans a short string in pure Python with no
    # shell or I/O, so wall time reflects host load rather than the matcher.
    deadline=None,
)
def test_a_target_only_inside_data_is_never_reported(target: str, wrapper: str) -> None:
    """Quoted text and heredoc data never execute a forbidden target."""
    script = wrapper.format(target=target)
    found = direct_make_commands(script)
    assert not found, f"{script!r} keeps {target!r} as data but gave {found!r}"


@given(target=_TARGET, filler=_FILLER, template=_COMMAND_TEMPLATES)
@hypothesis.settings(max_examples=25, deadline=None)
def test_a_target_at_a_command_boundary_is_reported(
    target: str, filler: str, template: str
) -> None:
    """A forbidden target in command position is reported."""
    script = template.format(filler=filler, target=target)
    assert direct_make_commands(script) == [target], (
        f"{script!r} executes {target!r} and must report it once"
    )


@given(target=_TARGET, base=_BASES, filler=_FILLER)
@hypothesis.settings(max_examples=25, deadline=None)
def test_comment_text_does_not_change_the_result(
    target: str, base: str, filler: str
) -> None:
    """A comment mentioning a forbidden target stays inert wherever placed."""
    script = base.format(target=target)
    comment = f"# {filler} {target}"
    expected = direct_make_commands(script)
    for decorated in (f"{comment}\n{script}", f"{script}\n{comment}"):
        assert direct_make_commands(decorated) == expected, (
            f"adding comment {comment!r} must not change {script!r}: "
            f"expected {expected!r}, got {direct_make_commands(decorated)!r}"
        )


@given(
    target=_TARGET,
    first=_FILLER,
    second=_FILLER,
    indent=st.sampled_from(["", "  "]),
)
@hypothesis.settings(max_examples=25, deadline=None)
def test_inert_filler_words_do_not_change_the_result(
    target: str, first: str, second: str, indent: str
) -> None:
    """Replacing inert argument or command words leaves the verdict alone."""
    executable = [f"{indent}{filler}\n{indent}{target}" for filler in (first, second)]
    results = [direct_make_commands(script) for script in executable]
    assert results == [[target], [target]], (
        f"changing inert words before {target!r} must still report it: "
        f"scripts {executable!r} gave {results!r}"
    )
    diagnostic = [
        f"{indent}printf '%s\\n' {filler} '{target}'" for filler in (first, second)
    ]
    results = [direct_make_commands(script) for script in diagnostic]
    assert results == [[], []], (
        f"changing inert arguments must not expose quoted {target!r}: "
        f"scripts {diagnostic!r} gave {results!r}"
    )
