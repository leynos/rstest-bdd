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

# The shortest string that can be a whole value wrapped in one quote pair.
MIN_QUOTED_LENGTH = 2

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
        # A full-line comment is not executable, and its trailing backslash (a
        # continuation marker in a comment) must not absorb the next command.
        if not current and stripped.startswith("#"):
            continue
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


def executable_commands(text: str) -> list[str]:
    """
    Return every logical shell command a workflow text could execute.

    Two sources are merged because either alone has a blind spot. Raw lines
    catch an install in any string key and preserve an inline `- run: cmd`, but
    split a folded block scalar across lines. Decoded `run` values rejoin a
    folded scalar, but only cover `run` keys. Each source drops shell comments
    and a leading YAML `run:` key (with the `|`/`>`/`-` block indicator) so a
    comment or a key name cannot read as an executable command.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        One entry per executable logical command, de-duplicated in order.
    """
    raw = [_without_run_key(command) for command in joined_commands(text)]
    decoded = [
        _without_run_key(logical)
        for run in decoded_run_values(text)
        for logical in joined_commands(run)
    ]
    commands: list[str] = []
    for command in (*raw, *decoded):
        executable = _strip_scalar_quotes(_strip_shell_comment(command).strip())
        if executable and executable not in commands:
            commands.append(executable)
    return commands


def _without_run_key(command: str) -> str:
    """Drop a leading YAML `- run:` key and any block indicator."""
    return re.sub(r"^-?\s*run:\s*(?:[|>][-+]?\s*)?", "", command)


def _strip_scalar_quotes(command: str) -> str:
    """Remove a single matching quote pair wrapping a YAML scalar."""
    if _is_quoted_scalar(command):
        return command[1:-1]
    return command


def _is_quoted_scalar(command: str) -> bool:
    """Return whether *command* is a whole value wrapped in one quote pair."""
    if len(command) < MIN_QUOTED_LENGTH:
        return False
    return command[0] in {"'", '"'} and command[0] == command[-1]


def _strip_shell_comment(command: str) -> str:
    """Return *command* without a trailing unquoted `#` comment."""
    quote = ""
    for index, char in enumerate(command):
        if quote and char == quote:
            quote = ""
        elif not quote and char in {"'", '"'}:
            quote = char
        elif _starts_comment(command, index, quoted=bool(quote)):
            return command[:index]
    return command


def _starts_comment(command: str, index: int, *, quoted: bool) -> bool:
    """Return whether a `#` at *index* begins an unquoted shell comment."""
    if quoted or command[index] != "#":
        return False
    return index == 0 or command[index - 1].isspace()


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
        for command in executable_commands(text)
        if CARGO_INSTALL.search(command) and command not in allowed
    ]
