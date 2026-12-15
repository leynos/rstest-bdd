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

import yaml

# A `cargo install` in any spacing, with a toolchain selector, or with Cargo
# global options before the subcommand. Options split in two forms: value-taking
# globals (`--color never`, `--config x`, `-Z flag`, `-C dir`) consume their
# value, and the rest, including the toolchain selector, consume one token. A
# value or attached option may be a single- or double-quoted span containing
# spaces (`--config 'a = 1'`, `--config='a = 1'`). The policy fails closed on
# every form a workflow could use; a clean report would otherwise be a false
# negative. `cargo binstall` is deliberately not matched, because `binstall` is
# neither a value nor an option.
_QUOTED = r"""(?:'[^']*'|"[^"]*"|\S+)"""
# Value-taking globals that consume a separate value, which may be quoted; then
# any other option or a `+toolchain`, whose value may be attached with `=` or
# be a quoted span. `binstall` matches none, because it starts with no `-`/`+`.
CARGO_INSTALL = re.compile(
    rf"\bcargo\s+"
    rf"(?:(?:--color|--config|-Z|-C)\s+{_QUOTED}\s+|\+\S+\s+|-[^\s]*{_QUOTED}\s+)*"
    r"install\b"
)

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


def decoded_run_values(text: str) -> list[str]:
    """
    Return the `run` scalars of a workflow document as YAML decodes them.

    A folded block scalar such as::

        run: >-
          cargo
          install some-tool

    decodes to one line, which :func:`joined_commands` cannot see because it
    works on raw text. Decoding the document first closes that gap. A text that
    is not a YAML mapping (a bare command in a test) yields nothing here and is
    handled by :func:`joined_commands`.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        Every string `run` value in the document, in document order.
    """
    try:
        document = yaml.safe_load(text)
    except yaml.YAMLError:
        return []
    return _run_values(document)


def _run_values(node: object) -> list[str]:
    """Collect string `run` values from a decoded YAML tree."""
    match node:
        case dict() as mapping:
            runs = [
                value
                for key, value in mapping.items()
                if key == "run" and isinstance(value, str)
            ]
            for value in mapping.values():
                runs.extend(_run_values(value))
            return runs
        case list() as sequence:
            runs = []
            for value in sequence:
                runs.extend(_run_values(value))
            return runs
        case _:
            return []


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
    # Raw lines catch ordinary `cargo install`; the decoded `run` values catch
    # a folded or literal block scalar that the raw lines split apart. A decoded
    # literal block is itself multi-line, so it goes back through the joiner to
    # reconstruct the exact excused continuation.
    decoded = [
        logical for run in decoded_run_values(text) for logical in joined_commands(run)
    ]
    commands = [*joined_commands(text), *decoded]
    violations: list[str] = []
    for command in commands:
        if _is_unreviewed_source_build(command, allowed, violations):
            violations.append(command)
    return violations


def _is_unreviewed_source_build(
    command: str, allowed: set[str], seen: list[str]
) -> bool:
    """Return whether *command* is an unallowed, not-yet-seen source build."""
    if not CARGO_INSTALL.search(command):
        return False
    return command not in allowed and command not in seen
