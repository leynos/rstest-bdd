"""Detect direct ``make lint`` or ``make typecheck`` commands in scripts.

The paid ``build-test`` job owns neither target: both run in the hosted
``lint`` job. A script may legitimately mention those words in comments,
quoted diagnostics, or heredoc text, so this helper scans shell syntax
conservatively while keeping data separate from executable commands. It does
not execute the script; it blanks quoted text, comments, and heredoc bodies,
then matches complete ``make`` target words at command boundaries.
"""

import re

from lint_command_substitutions import (
    backtick_end,
    matching_paren,
    neutralize_text,
    substitution_forms,
)

_FORBIDDEN = re.compile(
    r"(?m)(?:^|[;&|()`\n]|\{[\s])[ \t]*"
    r"(?:(?:if|then|elif|else|do|while|until|!|[A-Za-z_]\w*=[^\s;&|()<>]*)[ \t]+)*"
    r"make[ \t]+(lint|typecheck)(?=$|[\s;&|()<>])"
)
_WORD = r"(?:'[^']*'|\"(?:\\.|[^\"\\])*\"|\\(?:\r?\n|.)|[^\s;&|()<>])+"
_OPENER = re.compile(
    rf"(?<!<)<<(?P<tabs>-?)(?:[ \t]|\\\r?\n)*(?P<word>{_WORD})",
    re.DOTALL,
)
_TARGETS = frozenset({"make", "lint", "typecheck"})
_WORD_STOP = " \t\r\n;&|()<>"


def _unquote_step(state: tuple[str, list[str]], char: str) -> tuple[str, list[str]]:
    """Apply one quote-removal step to *state* and return the new state."""
    quote, out = state
    if quote:
        if char == quote:
            return "", out
        if char == "\\" and quote == '"':
            return quote, out
        out.append(char)
        return quote, out
    if char in "'\"":
        return char, out
    out.append(char)
    return "", out


def _unquote(word: str) -> tuple[str, bool]:
    """Apply shell quote removal to *word* and report whether it was quoted."""
    out: list[str] = []
    quoted = False
    index = 0
    quote = ""
    while index < len(word):
        char = word[index]
        quoted = quoted or char in "'\"\\"
        if char == "\\" and index + 1 < len(word):
            out.append(word[index + 1])
            index += 2
        else:
            quote, _ = _unquote_step((quote, out), char)
            index += 1
    return "".join(out), quoted


def _opener(script: str, index: int) -> tuple[tuple[str, bool, bool] | None, int]:
    """Parse a heredoc opener at *index* into (delimiter, tabs, quoted)."""
    match = _OPENER.match(script, index)
    if match is None:
        return None, index + 2
    delimiter, quoted = _unquote(match.group("word"))
    return (delimiter, bool(match.group("tabs")), quoted), match.end()


def _split_continued_line(script: str, index: int) -> tuple[str, int]:
    """Return one physical line without its newline and the next index."""
    end = script.find("\n", index)
    end = len(script) if end == -1 else end + 1
    return script[index:end].rstrip("\r\n"), end


def _continued_body_line(script: str, index: int) -> tuple[str, int, bool]:
    """Return a heredoc body line, whether it continued, and the next index."""
    line, next_index = _split_continued_line(script, index)
    continued = line.endswith("\\") and next_index < len(script)
    continued = continued and (len(line) - len(line.rstrip("\\"))) % 2 == 1
    return line[:-1] if continued else line, next_index, continued


def _body_chunk(script: str, index: int, *, quoted: bool) -> tuple[str, int, int]:
    """Return (content, next index, physical line count) of one body chunk."""
    if quoted:
        line, end = _split_continued_line(script, index)
        return line, end, 1
    parts: list[str] = []
    count = 0
    while True:
        line, index, continued = _continued_body_line(script, index)
        count += 1
        parts.append(line)
        if not continued:
            return "".join(parts), index, count


def _blank_arithmetic_comments(chunk: str) -> str:
    """Blank shell comments inside an arithmetic expansion."""
    cleaned: list[str] = []
    word_start, quote, index = False, "", 0
    while index < len(chunk):
        quote, word_start, index = _arithmetic_step(
            (quote, word_start, index), chunk, cleaned
        )
    return "".join(cleaned)


def _arithmetic_step(
    state: tuple[str, bool, int], chunk: str, cleaned: list[str]
) -> tuple[str, bool, int]:
    """Apply one arithmetic scan step and return the new state."""
    quote, word_start, index = state
    char = chunk[index]
    if quote:
        index = _copy_arithmetic_quoted(chunk, index, cleaned, quote)
        return ("" if char == quote else quote), False, index
    if char == "\\" and index + 1 < len(chunk):
        word_start = _copy_arithmetic_escape(
            chunk, index, cleaned, word_start=word_start
        )
        return quote, word_start, index + 2
    if char in "'\"":
        cleaned.append(char)
        return char, False, index + 1
    if char == "#" and word_start:
        newline = chunk.find("\n", index)
        return quote, True, (len(chunk) if newline == -1 else newline)
    cleaned.append(char)
    return quote, char in _WORD_STOP, index + 1


def _copy_arithmetic_quoted(
    chunk: str, index: int, cleaned: list[str], quote: str
) -> int:
    """Copy one quoted arithmetic character and return the next index."""
    char = chunk[index]
    cleaned.append(char)
    index += 1
    if char == "\\" and quote == '"':
        return _copy_escaped(chunk, index, cleaned)
    return index


def _copy_arithmetic_escape(
    chunk: str, index: int, cleaned: list[str], *, word_start: bool
) -> bool:
    """Copy an escaped arithmetic character and return the new word-start state."""
    cleaned.append(chunk[index : index + 2])
    return chunk[index + 1] == "\n" and word_start


def _copy_escaped(chunk: str, index: int, cleaned: list[str]) -> int:
    """Copy one escaped character when present and return the next index."""
    if index < len(chunk):
        cleaned.append(chunk[index])
        return index + 1
    return index


class _Scanner:
    """Single-pass shell scanner that blanks heredoc bodies and comments."""

    def __init__(self, script: str) -> None:
        """Create a scanner for *script*."""
        self._script = script
        self._index = 0
        self._out: list[str] = []
        self._pending: list[tuple[str, bool, bool]] = []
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
        delimiter, tabs, quoted = self._pending[0]
        content, index, count = _body_chunk(self._script, self._index, quoted=quoted)
        self._index = index
        closed = (content.lstrip("\t") if tabs else content) == delimiter
        if closed:
            self._pending.pop(0)
            if not quoted:
                self._out.append(
                    substitution_forms("\n".join(self._body), _neutralize_inner)
                )
            self._body.clear()
        elif not quoted:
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
        self._out.append(_blank_arithmetic_comments(chunk) + close)
        self._index = end + len(close)
        self._at_start = self._word_start = False

    def _consume_unquoted(self) -> None:
        """Consume one character in unquoted executable shell text."""
        char = self._script[self._index]
        if self._consume_special(char):
            return
        self._consume_quoted_or_escaped(char)

    def _consume_special(self, char: str) -> bool:
        """Consume a construct that needs scanning before ordinary text."""
        if char == "$" and self._script.startswith("$((", self._index):
            self._consume_arithmetic()
            return True
        if char == "#" and self._word_start:
            self._consume_comment()
            return True
        return self._consume_substitution_or_heredoc(char)

    def _consume_substitution_or_heredoc(self, char: str) -> bool:
        """Consume a backtick substitution or a heredoc opener."""
        if char == "`" and self._consume_backticks():
            return True
        return char == "<" and self._consume_heredoc()

    def _consume_backticks(self) -> bool:
        """Consume an unquoted backtick command substitution."""
        end = backtick_end(self._script, self._index + 1)
        if end == -1:
            return False
        body = self._script[self._index + 1 : end]
        self._out.append(f"({_neutralize_inner(body)})")
        self._index = end + 1
        self._at_start = self._word_start = False
        return True

    def _consume_heredoc(self) -> bool:
        """Consume a heredoc opener when *self._index* starts one."""
        opener, end = _opener(self._script, self._index)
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
    return [f"make {target}" for target in _FORBIDDEN.findall(text)]
