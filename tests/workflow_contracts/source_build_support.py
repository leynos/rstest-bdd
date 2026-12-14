"""Detect workflow source builds with exact, reviewed exceptions.

The repository installs tools from checksum-verified or signed prebuilt
binaries. ``cargo-public-api`` publishes none, so its pinned ``--locked``
install is the single exception. Listing the exact joined command keeps the
rule closed for every other crate and for an unpinned install of this one.

The helpers live here rather than in ``runner_placement_test`` because the
placement test is at the 400-line gate limit, and because the exception list is
a small policy object that deserves its own negative controls.
"""

import re

# A `cargo install` in any spacing, with a toolchain selector, or with Cargo
# global options before the subcommand (`cargo --locked install`,
# `cargo -q install`). The policy stays closed for those forms; matching the
# literal substring would let them through. One gap remains by design: an
# option that takes a separate value (`cargo --color never install`) has the
# value as a bare word, which this pattern does not consume. Workflows here use
# `cargo install` directly, so the gap is documented in the ADR rather than
# guessed at with a looser pattern that could match prose.
CARGO_INSTALL = re.compile(r"\bcargo\s+(?:(?:\+\S+|-[^\s]+)\s+)*install\b")

SOURCE_BUILD_EXCEPTIONS = (
    (
        (
            'cargo install cargo-public-api --version "${CARGO_PUBLIC_API_VERSION}"'
            " --locked"
        ),
        (
            "cargo-public-api publishes no release binaries; the pinned --locked "
            "install is its documented route"
        ),
    ),
)


def joined_commands(text: str) -> list[str]:
    """
    Return the shell commands in *text* with line continuations joined.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        One entry per logical line. A trailing backslash joins the next line,
        which is how a multi-line ``cargo install`` is made matchable.
    """
    commands: list[str] = []
    current = ""
    for line in text.splitlines():
        stripped = line.strip()
        if current:
            current = f"{current} {stripped}"
        elif stripped:
            current = stripped
        else:
            continue
        if current.endswith("\\"):
            current = current.removesuffix("\\").rstrip()
            continue
        commands.append(current)
        current = ""
    if current:
        commands.append(current)
    return commands


def source_build_violations(text: str) -> list[str]:
    """
    Return source-build commands that the repository has not exempted.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        One entry per `cargo install` command outside the reviewed exception
        list.
    """
    allowed = {command for command, _ in SOURCE_BUILD_EXCEPTIONS}
    return [
        command
        for command in joined_commands(text)
        if CARGO_INSTALL.search(command) and command not in allowed
    ]
