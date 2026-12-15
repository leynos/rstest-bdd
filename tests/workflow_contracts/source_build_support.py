"""Detect workflow source builds with exact, reviewed exceptions.

The repository installs tools from checksum-verified or signed prebuilt
binaries. ``cargo-public-api`` publishes none, so its pinned ``--locked``
install is the single exception. The check tokenizes each step's shell script
with :mod:`shlex` -- the shell's own grammar for comments, quotes, operators,
and line continuations -- and compares token sequences, so an exception can
only match the exact reviewed command and every other ``cargo install`` is
reported, whether bare, environment-prefixed, or wrapped in ``env``.

The helpers live here rather than in ``runner_placement_test`` because the
placement test is at the 400-line gate limit, and because the exception list is
a small policy object that deserves its own negative controls.
"""

import re
import shlex

import yaml

# Shell control operators, recognized by `shlex(punctuation_chars=True)` so an
# attached operator (`true;cargo`, `a&&b`) is still split from its neighbours.
COMMAND_SEPARATORS = frozenset({"&&", "||", ";", "|", "&", "(", ")", ";;"})
# Reserved words that end or begin a command in a shell script, so a command on
# its own line in an `if`/`then`/`fi` block is split out. These bound commands
# but are not part of one.
RESERVED_WORDS = frozenset({
    "if",
    "then",
    "elif",
    "else",
    "fi",
    "do",
    "done",
    "while",
    "until",
    "{",
    "}",
    "!",
})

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

    Each physical line is tokenized with :mod:`shlex` (POSIX mode, punctuation
    characters) so quoting and attached operators are resolved. A comment runs
    to the end of its line, so a comment is dropped with the newline that
    terminates it and cannot absorb the next line; only a backslash that is
    part of executable text before any comment joins lines. The token stream is
    then split into commands at the shell control operators.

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
    current: list[str] = []
    for line in _logical_executable_lines(script):
        # A newline ends a command unless a backslash continued it, which
        # `_logical_executable_lines` has already joined.
        if current:
            commands.append(current)
            current = []
        for token in _tokenize(line):
            if token in COMMAND_SEPARATORS or token in RESERVED_WORDS:
                if current:
                    commands.append(current)
                current = []
            else:
                current.append(token)
        if current:
            commands.append(current)
            current = []
    return commands


def _logical_executable_lines(script: str) -> list[str]:
    """Return each line with comments removed and continuations joined."""
    lines: list[str] = []
    pending = ""
    for raw in script.splitlines():
        text = _strip_line_comment(raw)
        if pending:
            text = f"{pending} {text}"
            pending = ""
        if text.rstrip().endswith("\\"):
            pending = text.rstrip()[:-1]
            continue
        if text.strip():
            lines.append(text)
    if pending.strip():
        lines.append(pending)
    return lines


def _strip_line_comment(line: str) -> str:
    """Return *line* without a `#` comment, respecting quoted `#`."""
    quote = ""
    for index, char in enumerate(line):
        if quote and char == quote:
            quote = ""
        elif quote:
            continue
        elif char in {"'", '"'}:
            quote = char
        elif _starts_comment(line, index):
            return line[:index]
    return line


def _starts_comment(line: str, index: int) -> bool:
    """Return whether a `#` at *index* begins a shell comment."""
    if line[index] != "#":
        return False
    return index == 0 or line[index - 1].isspace()


def _tokenize(line: str) -> list[str]:
    """Tokenize one shell line, tolerating an unbalanced quote in the input."""
    lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    try:
        return list(lexer)
    except ValueError:
        # Malformed quoting in a non-install line (a Python one-liner, say):
        # fall back to a whitespace split so a real install is still seen.
        return line.split()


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


def _strip_env_prefix(tokens: list[str]) -> list[str]:
    """Drop a leading `env` and any `NAME=value` assignment prefixes."""
    rest = list(tokens)
    if rest and rest[0] == "env":
        rest = rest[1:]
    while rest and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*=.*", rest[0]):
        rest = rest[1:]
    return rest


def _is_install(tokens: list[str]) -> bool:
    """Return whether *tokens* run ``cargo install`` (not ``binstall``) anywhere."""
    stripped = _strip_env_prefix(tokens)
    for index, token in enumerate(stripped):
        if token.rsplit("/", 1)[-1] != "cargo":
            continue
        if "install" in stripped[index + 1 :]:
            return True
    return False


def is_exception(tokens: list[str]) -> bool:
    """Return whether the whole of *tokens* is a reviewed install command."""
    stripped = _strip_env_prefix(tokens)
    return any(tuple(stripped) == expected for expected, _ in SOURCE_BUILD_EXCEPTIONS)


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
