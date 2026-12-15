"""Detect workflow source builds with exact, reviewed exceptions.

The repository installs tools from checksum-verified or signed prebuilt
binaries. ``cargo-public-api`` publishes none, so its pinned ``--locked``
install is the single exception. The check tokenizes each step's shell script
with :mod:`shlex` -- the shell's own grammar for comments, quotes, and line
continuations -- and compares token sequences, so an exception can only match
the exact reviewed command and every other ``cargo install`` is reported.

The helpers live here rather than in ``runner_placement_test`` because the
placement test is at the 400-line gate limit, and because the exception list is
a small policy object that deserves its own negative controls.
"""

import re
import shlex

import yaml

# Shell control operators that separate one command from the next.
COMMAND_SEPARATORS = frozenset({"&&", "||", ";", "|", "&", "(", ")"})

SOURCE_BUILD_EXCEPTIONS = (
    (
        (
            "cargo",
            "install",
            "cargo-public-api",
            "--version",
            "${CARGO_PUBLIC_API_VERSION}",
            "--locked",
        ),
        (
            "cargo-public-api publishes no release binaries; the pinned --locked "
            "install is its documented route"
        ),
    ),
)


def shell_commands(script: str) -> list[list[str]]:
    """
    Split a shell script into commands, each a list of tokens.

    Backslash-newline continuations are joined first, then each logical line
    is tokenized with :mod:`shlex` in POSIX mode, which drops `#` comments and
    resolves quoting. A single token stream is then split into commands at the
    shell control operators.

    Parameters
    ----------
    script : str
        A shell script, such as a workflow step's ``run`` value.

    Returns
    -------
    list[list[str]]
        One token list per command, in order. Empty commands are dropped.
    """
    commands: list[list[str]] = []
    # A `#` comment runs to the end of its physical line, so comments and
    # quoting must be resolved line by line. Only backslash continuations
    # join lines first.
    for line in _join_continuations(_drop_comment_lines(script)).splitlines():
        if not line.strip():
            continue
        current: list[str] = []
        for token in _tokenize(line):
            # A token that is only separator characters (from `a && b` run
            # together) is split into its operators; each ends the command.
            if token and set(token) <= set("&|;()"):
                if current:
                    commands.append(current)
                current = []
                continue
            current.append(token)
        if current:
            commands.append(current)
    return commands


def _tokenize(line: str) -> list[str]:
    """Tokenize one shell line, tolerating an unbalanced quote in the input."""
    lexer = shlex.shlex(line, posix=True)
    lexer.whitespace_split = True
    lexer.commenters = "#"
    try:
        return list(lexer)
    except ValueError:
        # Malformed quoting in a non-install line (a Python one-liner, say):
        # fall back to a whitespace split so a real install is still seen.
        return line.split()


def _drop_comment_lines(script: str) -> str:
    """Remove whole-line `#` comments before continuations are joined.

    A comment's trailing backslash is not a shell continuation, so removing
    comment lines first stops them absorbing the next command.

    Returns
    -------
    str
        The script with whole-line comments removed.
    """
    return "\n".join(
        line for line in script.splitlines() if not line.lstrip().startswith("#")
    )


def _join_continuations(script: str) -> str:
    """Join backslash-newline continuations, leaving other newlines intact."""
    return re.sub(r"\\\n", " ", script)


def decoded_run_values(text: str) -> list[str]:
    """
    Return the `run` scalars of a workflow document as YAML decodes them.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        Every string `run` value in the document, in document order. A text
        that is not a YAML mapping (a bare command snippet) yields nothing.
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


def _scripts(text: str) -> list[str]:
    """Return the shell scripts a workflow text carries, or the text itself.

    Returns
    -------
    list[str]
        The decoded ``run`` values, or ``[text]`` for a bare snippet.
    """
    return decoded_run_values(text) or [text]


def executable_commands(text: str) -> list[list[str]]:
    """
    Return every command a workflow text could execute, as token lists.

    For a workflow document the commands come from the decoded ``run`` values,
    so YAML quoting, escapes, and folded/literal scalars are resolved before
    shell parsing. A bare command snippet that is not a YAML mapping falls back
    to being parsed as one shell script.

    Parameters
    ----------
    text : str
        A workflow file's text, or a bare command snippet.

    Returns
    -------
    list[list[str]]
        Each executable command as its tokens, de-duplicated in order.
    """
    commands: list[list[str]] = []
    for script in _scripts(text):
        for command in shell_commands(script):
            if command not in commands:
                commands.append(command)
    return commands


def _is_install(tokens: list[str]) -> bool:
    """Return whether *tokens* invoke ``cargo install`` (not ``binstall``)."""
    if not tokens or tokens[0].rsplit("/", 1)[-1] != "cargo":
        return False
    return "install" in tokens[1:]


def is_exception(tokens: list[str]) -> bool:
    """Return whether *tokens* are the reviewed install, as a contiguous run."""
    for expected, _ in SOURCE_BUILD_EXCEPTIONS:
        width = len(expected)
        if any(
            tuple(tokens[start : start + width]) == expected
            for start in range(len(tokens) - width + 1)
        ):
            return True
    return False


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
        One entry per ``cargo install`` command outside the reviewed exception
        list, rendered as its tokens joined by spaces.
    """
    violations: list[str] = []
    for command in executable_commands(text):
        if _is_install(command) and not is_exception(command):
            rendered = " ".join(command)
            if rendered not in violations:
                violations.append(rendered)
    return violations
