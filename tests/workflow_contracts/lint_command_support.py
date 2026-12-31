"""Detect direct ``make lint`` or ``make typecheck`` commands in scripts.

The paid ``build-test`` job owns neither target: both run in the hosted
``lint`` job. A script may legitimately mention those words in comments,
quoted diagnostics, or heredoc text, so this helper scans shell syntax
conservatively while keeping data separate from executable commands. It does
not execute the script; it blanks quoted text, comments, and heredoc bodies,
then matches complete ``make`` target words at command boundaries.
"""

import re

_QUOTED = re.compile(r"""(?s)'(?:[^']*)'|"(?:\\.|[^"\\])*" """.strip())
_FORBIDDEN = re.compile(
    r"(?m)(?:^|[;&|()\n])[ \t]*"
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


def _unquote(word: str) -> tuple[str, bool]:
    """Apply shell quote removal to *word* and report whether it was quoted."""
    quoted = False
    out: list[str] = []
    index = 0
    while index < len(word):
        char = word[index]
        if char == "\\":
            quoted = True
            index += 1
            if index < len(word):
                out.append(word[index])
                index += 1
        elif char in "'\"":
            quoted = True
            end = word.find(char, index + 1)
            end = len(word) if end == -1 else end
            out.append(word[index + 1 : end])
            index = min(end + 1, len(word))
        else:
            out.append(char)
            index += 1
    return "".join(out), quoted


def _opener(script: str, index: int) -> tuple[tuple[str, bool, bool] | None, int]:
    """Parse a heredoc opener at *index* into (delimiter, tabs, quoted)."""
    match = _OPENER.match(script, index)
    if match is None:
        return None, index + 2
    delimiter, quoted = _unquote(match.group("word"))
    return (delimiter, bool(match.group("tabs")), quoted), match.end()


def _body_chunk(script: str, index: int, *, quoted: bool) -> tuple[str, int, int]:
    """Return (content, next index, physical line count) of one body chunk."""
    if quoted:
        end = script.find("\n", index)
        end = len(script) if end == -1 else end + 1
        return script[index:end].rstrip("\r\n"), end, 1
    parts: list[str] = []
    count = 0
    while True:
        end = script.find("\n", index)
        end = len(script) if end == -1 else end + 1
        line = script[index:end].rstrip("\r\n")
        index, count = end, count + 1
        if line.endswith("\\") and index < len(script):
            trailing = len(line) - len(line.rstrip("\\"))
            if trailing % 2:
                parts.append(line[:-1])
                continue
        parts.append(line)
        return "".join(parts), index, count


def _blank_arithmetic_comments(chunk: str) -> str:
    """Blank shell comments inside an arithmetic expansion."""
    cleaned: list[str] = []
    word_start, quote, index = False, "", 0
    while index < len(chunk):
        char = chunk[index]
        if quote:
            cleaned.append(char)
            index += 1
            if char == "\\" and quote == '"':
                index = _copy_escaped(chunk, index, cleaned)
            elif char == quote:
                quote = ""
            word_start = False
            continue
        if char == "\\" and index + 1 < len(chunk):
            word_start, index = _copy_escape_pair(chunk, index, cleaned)
            continue
        if char in "'\"":
            quote, word_start = char, False
            cleaned.append(char)
            index += 1
            continue
        if char == "#" and word_start:
            newline = chunk.find("\n", index)
            index = len(chunk) if newline == -1 else newline
            word_start = True
            continue
        cleaned.append(char)
        word_start = char in " \t\r\n;&|()<>"
        index += 1
    return "".join(cleaned)


def _copy_escaped(chunk: str, index: int, cleaned: list[str]) -> int:
    """Copy one escaped character when present and return the next index."""
    if index < len(chunk):
        cleaned.append(chunk[index])
        return index + 1
    return index


def _copy_escape_pair(chunk: str, index: int, cleaned: list[str]) -> tuple[bool, int]:
    """Copy a backslash pair and return whether a continuation follows it."""
    cleaned.append(chunk[index : index + 2])
    return chunk[index + 1] == "\n", index + 2


class _Scanner:
    """Single-pass shell scanner that blanks heredoc bodies and comments."""

    def __init__(self, script: str) -> None:
        """Create a scanner for *script*."""
        self._script = script
        self._index = 0
        self._out: list[str] = []
        self._pending: list[tuple[str, bool, bool]] = []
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
        return "".join(self._out)

    def _consume_body(self) -> None:
        """Blank one heredoc body line and close its delimiter when seen."""
        delimiter, tabs, quoted = self._pending[0]
        content, index, count = _body_chunk(self._script, self._index, quoted=quoted)
        self._index = index
        if (content.lstrip("\t") if tabs else content) == delimiter:
            self._pending.pop(0)
        self._out.append("\n" * count)
        self._at_start = self._word_start = True

    def _consume_quoted(self) -> None:
        """Consume one character inside a single or double quote."""
        char = self._script[self._index]
        self._index += 1
        if self._is_quoted_escape(char):
            self._consume_quoted_escape()
            return
        self._out.append(char)
        if char == self._quote:
            self._quote = ""
        self._at_start = self._word_start = False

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
        if char == "$" and self._script[self._index : self._index + 3] == "$((":
            self._consume_arithmetic()
            return
        if char == "\\" and self._consume_backslash():
            return
        if char == "#" and self._word_start:
            self._consume_comment()
            return
        if char in "'\"":
            self._quote = char
            self._out.append(char)
            self._index += 1
            self._at_start = self._word_start = False
            return
        if char == "<":
            opener, end = _opener(self._script, self._index)
            if opener is not None:
                self._pending.append(opener)
                self._out.append(self._script[self._index : end])
                self._index = end
                self._at_start = self._word_start = False
                return
        self._out.append(char)
        self._index += 1
        self._at_start = char == "\n"
        self._word_start = char in _WORD_STOP


def _neutralize_quotes(match: re.Match[str]) -> str:
    """Keep quoted command words, blanking quoted text."""
    value = match.group(0)[1:-1]
    return value if value in _TARGETS else "_"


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
    text = _QUOTED.sub(_neutralize_quotes, _Scanner(script).strip())
    return [f"make {target}" for target in _FORBIDDEN.findall(text)]
