"""Heredoc parsing shared by the shell scanner and substitution matcher.

Heredoc delimiter words obey shell quote removal, while body extent depends on
whether the delimiter was quoted and whether ``<<-`` strips leading tabs.
Keeping both rules in one module lets the scanner and the substitution
parenthesis matcher agree on where a heredoc ends.
"""

import re
import typing as typ

_WORD = r"(?:'[^']*'|\"(?:\\.|[^\"\\])*\"|\\(?:\r?\n|.)|[^\s;&|()<>])+"
_OPENER = re.compile(
    rf"(?<!<)<<(?P<tabs>-?)(?:[ \t]|\\\r?\n)*(?P<word>{_WORD})",
    re.DOTALL,
)
_DOUBLE_ESCAPES = frozenset('$`"\\')


class HeredocOpener(typ.NamedTuple):
    """A parsed heredoc opener."""

    delimiter: str
    tabs: bool
    quoted: bool


def unquote_delimiter(word: str) -> tuple[str, bool]:
    """Apply quote removal to a heredoc delimiter word.

    Parameters
    ----------
    word : str
        Raw delimiter source, including quotes or escapes.

    Returns
    -------
    tuple[str, bool]
        The delimiter after shell quote removal, and whether any quote or
        backslash appeared so the body is treated as quoted data.
    """
    out: list[str] = []
    quoted = False
    index = 0
    while index < len(word):
        char = word[index]
        if char == "'":
            quoted = True
            index = _single_quoted(word, index + 1, out)
            continue
        if char == '"':
            quoted = True
            index = _double_quoted(word, index + 1, out)
            continue
        if char == "\\":
            quoted = True
            index = _unquoted_escape(word, index, out)
            continue
        out.append(char)
        index += 1
    return "".join(out), quoted


def _single_quoted(word: str, index: int, out: list[str]) -> int:
    """Copy single-quoted delimiter characters, keeping backslashes literal."""
    end = word.find("'", index)
    if end == -1:
        out.append(word[index:])
        return len(word)
    out.append(word[index:end])
    return end + 1


def _double_quoted(word: str, index: int, out: list[str]) -> int:
    """Copy double-quoted delimiter characters and return the next index."""
    while index < len(word):
        char = word[index]
        if char == '"':
            return index + 1
        if char == "\\" and index + 1 < len(word):
            index = _double_escape(word, index, out)
            continue
        out.append(char)
        index += 1
    return index


def _double_escape(word: str, index: int, out: list[str]) -> int:
    """Apply one double-quoted backslash escape and return the next index."""
    next_char = word[index + 1]
    if next_char == "\n":
        return index + 2
    if next_char == "\r" and word.startswith("\r\n", index + 1):
        return index + 3
    if next_char in _DOUBLE_ESCAPES:
        out.append(next_char)
    else:
        out.extend(("\\", next_char))
    return index + 2


def _unquoted_escape(word: str, index: int, out: list[str]) -> int:
    """Apply one unquoted backslash escape and return the next index."""
    if index + 1 >= len(word):
        out.append("\\")
        return index + 1
    next_char = word[index + 1]
    if next_char == "\n":
        return index + 2
    if next_char == "\r" and word.startswith("\r\n", index + 1):
        return index + 3
    out.append(next_char)
    return index + 2


def heredoc_opener(script: str, index: int) -> tuple[HeredocOpener | None, int]:
    """Parse a heredoc opener at *index*.

    Parameters
    ----------
    script : str
        Shell text to scan.
    index : int
        Index of the first ``<`` of the expected ``<<`` opener.

    Returns
    -------
    tuple[HeredocOpener | None, int]
        The parsed opener and the index of the character after its delimiter
        word, or ``(None, index + 2)`` when *index* does not start an opener.
        The failure's second element still skips the two ``<`` characters so a
        caller can resume scanning from a sensible position.
    """
    match = _OPENER.match(script, index)
    if match is None:
        return None, index + 2
    delimiter, quoted = unquote_delimiter(match.group("word"))
    opener = HeredocOpener(delimiter, bool(match.group("tabs")), quoted)
    return opener, match.end()


def split_continued_line(script: str, index: int) -> tuple[str, int]:
    """Return one physical line without its newline and the next index.

    Parameters
    ----------
    script : str
        Shell text to scan.
    index : int
        Index of the first character of the line.

    Returns
    -------
    tuple[str, int]
        The line without its trailing line ending, and the index of the next
        line (or the text length after the final line).
    """
    end = script.find("\n", index)
    end = len(script) if end == -1 else end + 1
    return script[index:end].rstrip("\r\n"), end


def continued_body_line(script: str, index: int) -> tuple[str, int, bool]:
    """Return a heredoc body line, whether it continued, and the next index.

    Parameters
    ----------
    script : str
        Shell text to scan.
    index : int
        Index of the first character of the line.

    Returns
    -------
    tuple[str, int, bool]
        The line without a trailing continuation backslash, the next line
        index, and whether an odd backslash continued the line into the next.
    """
    line, next_index = split_continued_line(script, index)
    continued = line.endswith("\\") and next_index < len(script)
    continued = continued and (len(line) - len(line.rstrip("\\"))) % 2 == 1
    return line[:-1] if continued else line, next_index, continued


def heredoc_body_chunk(
    script: str, index: int, *, quoted: bool
) -> tuple[str, int, int]:
    """Return one heredoc body chunk and its extent.

    Parameters
    ----------
    script : str
        Shell text to scan.
    index : int
        Index of the first character of the chunk.
    quoted : bool
        Whether the delimiter was quoted. Quoted bodies do not join backslash
        continuations.

    Returns
    -------
    tuple[str, int, int]
        The chunk content (without line endings), the next line index, and the
        number of physical lines the chunk spans.
    """
    if quoted:
        line, end = split_continued_line(script, index)
        return line, end, 1
    parts: list[str] = []
    count = 0
    while True:
        line, index, continued = continued_body_line(script, index)
        count += 1
        parts.append(line)
        if not continued:
            return "".join(parts), index, count


def heredoc_body_end(script: str, index: int, opener: HeredocOpener) -> int | None:
    """Return the index after the delimiter line closing *opener*.

    Parameters
    ----------
    script : str
        Shell text to scan.
    index : int
        Index of the first character of the heredoc body.
    opener : HeredocOpener
        The opener whose body is consumed.

    Returns
    -------
    int | None
        The index immediately after the closing delimiter line, or ``None``
        when the script ends before the delimiter appears.
    """
    while index < len(script):
        content, index, _ = heredoc_body_chunk(script, index, quoted=opener.quoted)
        compared = content.lstrip("\t") if opener.tabs else content
        if compared == opener.delimiter:
            return index
    return None
