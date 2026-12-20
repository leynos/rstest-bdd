"""Property tests for the workflow source-build detector.

The detector decides over arbitrary shell lines whether a ``cargo install``
must be reported. Its policy is fail-closed: a line naming an adjacent
``cargo install`` is a violation unless the normalized line is exactly the
reviewed pinned install. The examples in ``source_build_support_test.py`` pin
the shapes seen in workflows; these properties vary the spacing, environment
prefix, toolchain selector, and shell wrapper around the same commands.
"""

import typing as typ

from hypothesis import given
from hypothesis import strategies as st
from source_build_support import (
    SOURCE_BUILD_EXCEPTIONS,
    is_exception,
    source_build_violations,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

APPROVED = " ".join(SOURCE_BUILD_EXCEPTIONS[0][0])
_SPACING = st.sampled_from([" ", "  ", "\t", " \t "])
_ENV_NAMES = st.from_regex(r"[A-Z][A-Z0-9_]{0,8}", fullmatch=True)
_ENV_VALUES = st.from_regex(r"[A-Za-z0-9_.+-]{1,12}", fullmatch=True)
_ENV_PREFIXES = st.lists(
    st.tuples(_ENV_NAMES, _ENV_VALUES).map(lambda pair: f"{pair[0]}={pair[1]}"),
    max_size=2,
).map(lambda assignments: "".join(f"{item} " for item in assignments))
_ENV_COMMANDS = st.sampled_from(["", "env "])
_TOOLCHAINS = st.sampled_from(["", "+nightly-2026-08-07", "+stable"])
_PACKAGE_NAMES = st.from_regex(r"[a-z][a-z0-9-]{1,12}", fullmatch=True)
# The detector is fail-closed: any line naming `cargo` then a standalone
# `install` word is reported. A package such as `install` or `install-x` would
# supply that word itself, so the binstall property draws from names that do
# not begin with it. The env prefix is a fixed safe set for the same reason: a
# generated `X=install` before `cargo` would put `install` after an earlier
# `cargo` value such as `Y=cargo`.
_BINSTALL_PACKAGES = _PACKAGE_NAMES.filter(lambda name: not name.startswith("install"))
_OTHER_PACKAGES = _PACKAGE_NAMES.filter(
    lambda name: not name.startswith("install") and name != "cargo-public-api"
)
_SAFE_PREFIXES = st.sampled_from(["", "env ", "CARGO_NET_OFFLINE=false ", "A=1 B=2 "])
_GLOBAL_OPTIONS = st.lists(
    st.sampled_from([
        "--locked",
        "-q",
        "--color never",
        "--config cfg.toml",
        "--config='a = 1'",
    ]),
    max_size=2,
)
_OPERATOR_TEMPLATES = st.sampled_from([
    "true && {command}",
    "true; {command}",
    "true || {command}",
    "{command} && true",
    "{command}; true",
    "{command} || true",
    "({command})",
])
_WRAPPERS = st.sampled_from([
    "{command}",
    "bash -c '{command}'",
    'sh -c "{command}"',
])


def _join(parts: cabc.Sequence[str], gaps: cabc.Sequence[str]) -> str:
    """Join *parts* with *gaps* between adjacent words, cycling when short."""
    rendered = parts[0]
    for index, part in enumerate(parts[1:]):
        rendered = f"{rendered}{gaps[index % len(gaps)]}{part}"
    return rendered


@st.composite
def _unreviewed_install(draw: st.DrawFn) -> str:
    """Draw a spelled-out `cargo install` line that was never reviewed."""
    gaps = draw(st.lists(_SPACING, min_size=5, max_size=5))
    prefix = draw(
        st.builds(lambda command, env: f"{command}{env}", _ENV_COMMANDS, _ENV_PREFIXES)
    )
    toolchain = draw(_TOOLCHAINS)
    package = draw(_PACKAGE_NAMES)
    wrapper = draw(_WRAPPERS)
    parts = ["cargo", *([toolchain] if toolchain else []), "install", package]
    return f"{prefix}{wrapper.format(command=_join(parts, gaps))}"


@given(_unreviewed_install())
def test_an_unreviewed_cargo_install_is_always_flagged(line: str) -> None:
    """Every unreviewed `cargo install` line is reported, however spelled."""
    violations = source_build_violations(line)
    assert len(violations) == 1, (
        f"unreviewed install must be reported once: {line!r} gave {violations!r}"
    )


@given(
    gaps=st.lists(_SPACING, min_size=5, max_size=5),
    prefix=_SAFE_PREFIXES,
)
def test_the_reviewed_install_stays_exempt_under_safe_spacing(
    gaps: list[str], prefix: str
) -> None:
    """Plain whitespace and safe env prefixes leave the approved line exempt."""
    line = f"{prefix}{_join(APPROVED.split(), gaps)}"
    assert not source_build_violations(line), (
        f"the approved command must stay exempt: {line!r}"
    )


@given(
    text=st.text(alphabet="abcdefghijklmnopqrstuvwxyz -;|&()_'\"", max_size=40),
    indent=st.sampled_from(["", " ", "  "]),
)
def test_a_whole_line_comment_is_never_reported(text: str, indent: str) -> None:
    """A comment mentioning an install is not executable text."""
    line = f"{indent}# {text}"
    assert not source_build_violations(line), f"a comment must be ignored: {line!r}"


@given(
    gaps=st.lists(_SPACING, min_size=5, max_size=5),
    toolchain=st.sampled_from(["", "+nightly-2026-08-07"]),
    package=_BINSTALL_PACKAGES,
    prefix=_SAFE_PREFIXES,
)
def test_cargo_binstall_is_never_reported(
    gaps: list[str], toolchain: str, package: str, prefix: str
) -> None:
    """`cargo binstall` is not a source build, whatever surrounds it.

    A package name beginning with `install` is excluded: the fail-closed
    detector reads it as a standalone `install` word after `cargo`, so that
    input is deliberately reported and is not a binstall exemption case.
    """
    parts = ["cargo", *([toolchain] if toolchain else []), "binstall", package]
    line = f"{prefix}{_join(parts, gaps)}"
    assert not source_build_violations(line), (
        f"binstall must not be reported as an install: {line!r}"
    )


@given(
    gaps=st.lists(_SPACING, min_size=5, max_size=5),
    options=_GLOBAL_OPTIONS,
    package=_OTHER_PACKAGES,
    prefix=_SAFE_PREFIXES,
)
def test_unreviewed_installs_with_global_options_are_reported(
    gaps: list[str], options: list[str], package: str, prefix: str
) -> None:
    """Global cargo options between `cargo` and `install` do not exempt it."""
    parts = ["cargo", *options, "install", package]
    line = f"{prefix}{_join(parts, gaps)}"
    violations = source_build_violations(line)
    assert violations, f"global options must not hide the install: {line!r}"
    assert not is_exception(line), f"the line must not be exempt: {line!r}"


@given(
    gaps=st.lists(_SPACING, min_size=5, max_size=5),
    template=_OPERATOR_TEMPLATES,
)
def test_operators_around_the_reviewed_install_are_not_exempt(
    gaps: list[str], template: str
) -> None:
    """An operator beside the reviewed command makes the line unreviewed."""
    command = _join(APPROVED.split(), gaps)
    line = template.format(command=command)
    violations = source_build_violations(line)
    assert violations, f"an operator must not exempt the install: {line!r}"
    assert not is_exception(line), f"the line must not be exempt: {line!r}"
