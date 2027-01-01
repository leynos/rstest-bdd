"""Detect direct ``make lint`` or ``make typecheck`` commands in scripts.

The paid ``build-test`` job owns neither target: both run in the hosted
``lint`` job. A script may legitimately mention those words in comments,
quoted diagnostics, or heredoc text, so this helper scans shell syntax
conservatively while keeping data separate from executable commands. It does
not execute the script; it blanks quoted text, comments, and heredoc bodies,
then matches complete ``make`` target words at command boundaries.
"""

import re

from lint_command_heredoc import HeredocOpener, heredoc_body_chunk, heredoc_opener
from lint_command_parens import blank_arithmetic_comments
from lint_command_substitutions import (
    backtick_end,
    dollar_substitution_end,
    matching_paren,
    neutralize_text,
    substitution_form,
    substitution_forms,
)

_REDIRECTION = re.compile(
    r"(?<![<>])[0-9]*(?:&>>|&>|<<<|<<-|>>|>\||<&|>&|<>|<<|<|>)[ \t]*"
    r"(?:[^\s;&|()<>]+)?"
)
_TARGETS = frozenset({"make", "lint", "typecheck"})
_KEYWORDS = frozenset({
    "if",
    "then",
    "elif",
    "else",
    "do",
    "while",
    "until",
    "!",
    "time",
})
_ASSIGNMENT = re.compile(r"^[A-Za-z_]\w*=")
_WORD_STOP = " \t\r\n;&|()<>"
_COMMAND_BOUNDARY_CHARS = ";&|()\n{"


class _Scanner:
    """Single-pass shell scanner that blanks heredoc bodies and comments."""

    def __init__(self, script: str) -> None:
        """Create a scanner for *script*."""
        self._script = script
        self._index = 0
        self._out: list[str] = []
        self._pending: list[HeredocOpener] = []
        self._body: list[str] = []
        self._quote = ""
        self._at_start = True
        self._word_start = True

    def strip(self) -> str:
        """Return *script* with data regions blanked."""
        length = len(self._script)
        while self._index < length:
            if self._pending and self._at_start:
                self._consume_body()
            elif self._quote:
                self._consume_quoted()
            else:
                self._consume_unquoted()
        if self._body:
            self._out.append(
                substitution_forms("\n".join(self._body), _neutralize_inner)
            )
        return "".join(self._out)

    def _consume_body(self) -> None:
        """Blank one heredoc body line and close its delimiter when seen."""
        opener = self._pending[0]
        content, index, count = heredoc_body_chunk(
            self._script, self._index, quoted=opener.quoted
        )
        self._index = index
        closed = (content.lstrip("\t") if opener.tabs else content) == opener.delimiter
        if closed:
            self._pending.pop(0)
            if not opener.quoted:
                self._out.append(
                    substitution_forms("\n".join(self._body), _neutralize_inner)
                )
            self._body.clear()
        elif not opener.quoted:
            self._body.append(content)
        self._out.append("\n" * count)
        self._at_start = self._word_start = True

    def _consume_quoted(self) -> None:
        """Consume one character inside a single or double quote."""
        if self._quote == '"' and self._consume_quoted_substitution():
            return
        char = self._script[self._index]
        self._index += 1
        if self._is_quoted_escape(char):
            self._consume_quoted_escape()
            return
        self._out.append(char)
        if char == self._quote:
            self._quote = ""
        self._at_start = self._word_start = False

    def _consume_quoted_substitution(self) -> bool:
        """Consume a substitution inside double quotes as one unit."""
        char = self._script[self._index]
        end = self._quoted_substitution_end(char)
        if end is None:
            return False
        self._out.append(self._script[self._index : end])
        self._index = end
        self._at_start = self._word_start = False
        return True

    def _quoted_substitution_end(self, char: str) -> int | None:
        """Return the end index of a double-quoted substitution, if any."""
        if char == "$" and self._script.startswith("$(", self._index):
            if self._script.startswith("$((", self._index):
                return None
            captured = matching_paren(self._script, self._index + 2)
            return captured[1] if captured is not None else None
        if char == "`":
            end = backtick_end(self._script, self._index + 1)
            return end + 1 if end != -1 else None
        return None

    def _is_quoted_escape(self, char: str) -> bool:
        """Report whether *char* escapes the next double-quoted character."""
        return char == "\\" and self._quote == '"' and self._index < len(self._script)

    def _consume_quoted_escape(self) -> None:
        """Consume an escaped character inside double quotes."""
        char = self._script[self._index]
        self._index += 1
        if char != "\n":
            self._out.append("\\" + char)

    def _consume_comment(self) -> None:
        """Skip a shell comment to the end of its line."""
        end = self._script.find("\n", self._index)
        self._index = len(self._script) if end == -1 else end
        self._word_start = True

    def _consume_backslash(self) -> bool:
        """Consume a backslash or line continuation outside quotes."""
        if self._index + 1 >= len(self._script):
            return False
        next_char = self._script[self._index + 1]
        if next_char not in "\r\n":
            escaped = next_char if (next_char.isalnum() or next_char == "_") else "_"
            self._out.append(escaped)
            self._index += 2
            self._at_start = self._word_start = False
            return True
        self._index += 2 if next_char == "\n" else 3
        return True

    def _consume_arithmetic(self) -> None:
        """Copy arithmetic expansion, protecting shifts from heredoc matching."""
        end = self._script.find("))", self._index + 3)
        if end == -1:
            end, close = len(self._script), ""
        else:
            close = "))"
        chunk = self._script[self._index : end]
        self._out.append(blank_arithmetic_comments(chunk) + close)
        self._index = end + len(close)
        self._at_start = self._word_start = False

    def _consume_unquoted(self) -> None:
        """Consume one character in unquoted executable shell text."""
        char = self._script[self._index]
        if self._consume_special(char):
            return
        if char == "`" and self._consume_backticks():
            return
        self._consume_quoted_or_escaped(char)

    def _consume_special(self, char: str) -> bool:
        """Consume a construct that needs scanning before ordinary text."""
        if char == "$" and self._script.startswith("$((", self._index):
            self._consume_arithmetic()
            return True
        if char == "$" and self._consume_dollar_substitution():
            return True
        if char == "#" and self._word_start:
            self._consume_comment()
            return True
        return char == "<" and self._consume_heredoc()

    def _consume_dollar_substitution(self) -> bool:
        """Consume an unquoted ``$(...)`` substitution as executable views."""
        end = dollar_substitution_end(self._script, self._index)
        if end is None:
            return False
        body = self._script[self._index + 2 : end - 1]
        self._out.append(substitution_form(body, _neutralize_inner))
        self._index = end
        self._at_start = self._word_start = False
        return True

    def _consume_backticks(self) -> bool:
        """Consume an unquoted backtick command substitution."""
        end = backtick_end(self._script, self._index + 1)
        if end == -1:
            return False
        body = self._script[self._index + 1 : end]
        self._out.append(substitution_form(body, _neutralize_inner))
        self._index = end + 1
        self._at_start = self._word_start = False
        return True

    def _consume_heredoc(self) -> bool:
        """Consume a heredoc opener when *self._index* starts one."""
        opener, end = heredoc_opener(self._script, self._index)
        if opener is None:
            return False
        self._pending.append(opener)
        self._out.append(self._script[self._index : end])
        self._index = end
        self._at_start = self._word_start = False
        return True

    def _consume_quoted_or_escaped(self, char: str) -> None:
        """Consume a quote, escape, or ordinary unquoted character."""
        if char == "\\" and self._consume_backslash():
            return
        if char in "'\"":
            self._quote = char
            self._out.append(char)
            self._index += 1
            self._at_start = self._word_start = False
            return
        self._out.append(char)
        self._index += 1
        self._at_start = char == "\n"
        self._word_start = char in _WORD_STOP


def _neutralize_inner(text: str) -> str:
    """Blank quotes and comments in an executable fragment."""
    return neutralize_text(_Scanner(text).strip(), _neutralize_inner, _TARGETS)


def _strip_redirections(text: str) -> str:
    """Remove redirection operators and their operand words from *text*."""
    return _REDIRECTION.sub(" ", text)


def _is_assignment(word: str) -> bool:
    """Report whether *word* is a bare shell variable assignment."""
    return bool(_ASSIGNMENT.match(word))


def _command_words(segment: str) -> list[str]:
    """Return the shell words left once redirections are removed."""
    return _strip_redirections(segment).split()


def _make_command(words: list[str]) -> str | None:
    """Return the forbidden command a simple command's words run, if any."""
    index = 0
    while index < len(words):
        word = words[index]
        if word in _KEYWORDS or _is_assignment(word):
            index += 1
            continue
        if word == "make":
            return _make_target(words[index + 1 :])
        return None
    return None


def _make_target(arguments: list[str]) -> str | None:
    """Return ``make <target>`` when the first make argument is forbidden."""
    if not arguments:
        return None
    target = arguments[0]
    if target in _TARGETS and target != "make":
        return f"make {target}"
    return None


def _is_separator(segment: str, start: int) -> bool:
    """Report whether *start* begins a shell command separator."""
    char = segment[start]
    previous = segment[start - 1] if start > 0 else ""
    if char == "&":
        return not segment.startswith("&>", start) and previous not in "<>"
    if char == "|":
        return previous != ">"
    if char == "{":
        return start + 1 == len(segment) or segment[start + 1] in " \t\n"
    if char == "}":
        return start == 0 or segment[start - 1] in " \t\n"
    return True


def _split_commands(text: str) -> list[str]:
    """Split *text* into simple-command segments on shell separators."""
    segments: list[str] = []
    current: list[str] = []
    for index, char in enumerate(text):
        if char in _COMMAND_BOUNDARY_CHARS and _is_separator(text, index):
            segments.append("".join(current))
            current = []
            continue
        current.append(char)
    segments.append("".join(current))
    return segments


def _segment_commands(text: str) -> list[str]:
    """Return forbidden commands found at simple-command positions in *text*."""
    found: list[str] = []
    for segment in _split_commands(text):
        command = _make_command(_command_words(segment))
        if command is not None:
            found.append(command)
    return found


def direct_make_commands(script: str) -> list[str]:
    """Return forbidden ``make`` commands starting a command in *script*.

    Parameters
    ----------
    script : str
        A shell script, not executed here.

    Returns
    -------
    list[str]
        Each forbidden command found, such as ``make lint``.
    """
    text = neutralize_text(_Scanner(script).strip(), _neutralize_inner, _TARGETS)
    return _segment_commands(text)
