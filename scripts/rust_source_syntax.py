"""Read the small slice of Rust syntax the example policy needs.

The example checker matches textual paths, so a prelude import mentioned in a
comment or a string must not satisfy its rule, and a crate-root path written
there must not break it. :func:`code_only` blanks both while preserving line
structure. :func:`reaches_prelude` and :func:`crate_root_reach` then classify
the paths written after a given crate root, judging each member of a grouped
use tree separately: ``use rstest_bdd::{prelude::when, given};`` imports the
prelude *and* a crate-root item, and the crate-root item must still be
reported.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# One character-literal body followed by its closing quote: an escaped
# character (including a Unicode escape) or one ordinary character.
_CHAR_LITERAL = re.compile(r"(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^'\\])'")


def code_only(source: str) -> str:
    """
    Return *source* with comments and string or character literals blanked.

    Parameters
    ----------
    source : str
        The text of one Rust source file.

    Returns
    -------
    str
        *source* with the contents of line comments, block comments, string
        literals, raw string literals and character literals replaced by
        spaces. Newlines are preserved so reports keep their line structure.
    """
    chars = list(source)
    index = 0
    while index < len(source):
        index = _blank_next(chars, source, index)
    return "".join(chars)


def reaches_prelude(code: str, root_prefix: str) -> bool:
    """
    Return whether *code* imports anything from *root_prefix*'s prelude.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The crate root the paths are written against, such as
        ``rstest_bdd``.

    Returns
    -------
    bool
        ``True`` when a path names ``prelude`` directly or when one member of
        a grouped use tree sits under the prelude.
    """
    for rest in _paths_after_root(code, root_prefix):
        if rest.startswith("{"):
            body = group_body(rest)
            if body is not None and any(
                _member_is_prelude(m) for m in group_members(body)
            ):
                return True
        elif _first_token(rest) == "prelude":
            return True
    return False


def facade_members(code: str, root_prefix: str) -> list[str]:
    """
    Return each use-tree member written after *root_prefix*.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The crate root the paths are written against, such as
        ``rstest_bdd`` or a local alias of it.

    Returns
    -------
    list[str]
        A direct path yields the full trailing text after the prefix,
        left-trimmed, as a one-member list; a grouped use tree is flattened,
        so an alias declared in ``rstest_bdd::{given as setup}`` appears as
        ``given as setup``. Later occurrences are returned after earlier ones.
    """
    members: list[str] = []
    for _, rest, _ in _root_paths(code, root_prefix):
        if rest.startswith("{"):
            body = group_body(rest)
            if body is not None:
                _collect_members(body, members)
        else:
            members.append(rest)
    return members


def _collect_members(group: str, members: list[str]) -> None:
    """Append every leaf member of use-tree *group* to *members*."""
    for member in group_members(group):
        member = member.strip()
        if member.startswith("{"):
            body = group_body(member)
            if body is not None:
                _collect_members(body, members)
        elif member:
            members.append(member)


def crate_root_reach(code: str, root_prefix: str) -> str | None:
    """
    Return the first path that reaches *root_prefix* outside its prelude.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The crate root the paths are written against, such as
        ``rstest_bdd``.

    Returns
    -------
    str | None
        The offending path as it appears in *code*, or ``None`` when every
        path into the crate root stays inside the prelude. A grouped use tree
        is accepted only when every member is under the prelude.
    """
    for match, rest, token_start in _root_paths(code, root_prefix):
        if rest.startswith("{"):
            body = group_body(rest)
            if body is None or any(_member_has_root(m) for m in group_members(body)):
                return code[match.start() : _path_end(rest, token_start, group=True)]
        elif _first_token(rest) != "prelude":
            return code[match.start() : _path_end(rest, token_start, group=False)]
    return None


def _paths_after_root(code: str, root_prefix: str) -> list[str]:
    """Return the text after every ``root_prefix::`` occurrence, left-trimmed."""
    return [rest for _, rest, _ in _root_paths(code, root_prefix)]


def _root_paths(code: str, root_prefix: str) -> list[tuple[re.Match[str], str, int]]:
    """Pair every ``root_prefix::`` match with its trimmed tail and start."""
    pattern = re.compile(rf"\b{re.escape(root_prefix)}\s*::")
    paths: list[tuple[re.Match[str], str, int]] = []
    for match in pattern.finditer(code):
        after = code[match.end() :]
        trimmed = after.lstrip()
        paths.append((match, trimmed, match.end() + len(after) - len(trimmed)))
    return paths


def _first_token(text: str) -> str | None:
    """Return the identifier *text* starts with, if it starts with one."""
    match = re.match(r"(?:r#)?([A-Za-z_][A-Za-z0-9_]*)", text)
    return match.group(1) if match else None


def _member_is_prelude(member: str) -> bool:
    """Return whether use-tree *member* sits under the prelude."""
    member = member.strip()
    if member.startswith("{"):
        body = group_body(member)
        return body is not None and any(
            _member_is_prelude(m) for m in group_members(body)
        )
    return _first_token(member) == "prelude"


def _member_has_root(member: str) -> bool:
    """Return whether use-tree *member* names something outside the prelude."""
    member = member.strip()
    if not member:
        return False
    if member.startswith("{"):
        body = group_body(member)
        return body is None or any(_member_has_root(m) for m in group_members(body))
    return _first_token(member) != "prelude"


def group_body(text: str) -> str | None:
    """
    Return the text between the first balanced braces of *text*.

    Parameters
    ----------
    text : str
        Text that may start with a use-tree group.

    Returns
    -------
    str | None
        The group's body without its braces, or ``None`` when *text* does not
        open a balanced group.
    """
    if not text.startswith("{"):
        return None
    depth = 0
    for index, char in enumerate(text):
        match char:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return text[1:index]
    return None


def group_members(group: str) -> list[str]:
    """
    Split the body of a use tree at its top-level commas.

    Parameters
    ----------
    group : str
        The text between a use tree's braces.

    Returns
    -------
    list[str]
        Each top-level member, in source order.
    """
    members: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(group):
        match char:
            case "{" | "(":
                depth += 1
            case "}" | ")":
                depth -= 1
            case "," if depth == 0:
                members.append(group[start:index])
                start = index + 1
    members.append(group[start:])
    return members


def _path_end(rest: str, token_start: int, *, group: bool) -> int:
    """Return the index one past the path that starts at *token_start*."""
    if group:
        close = rest.find("}")
        if close == -1:
            close = rest.find("{")
        return token_start + (close + 1 if close != -1 else 0)
    token = _first_token(rest)
    return token_start + (len(token) if token else 0)


def _blank(chars: list[str], start: int, end: int) -> None:
    """Blank ``chars[start:end]`` without removing newlines."""
    for index in range(start, end):
        if chars[index] != "\n":
            chars[index] = " "


def _blank_line_comment(chars: list[str], source: str, start: int) -> int:
    """Blank a line comment beginning at *start* and return the next index."""
    end = source.find("\n", start)
    if end == -1:
        end = len(source)
    _blank(chars, start, end)
    return end


def _blank_block_comment(chars: list[str], source: str, start: int) -> int:
    """Blank a possibly nested block comment and return the next index."""
    depth = 1
    index = start + 2
    while index < len(source) and depth:
        if source.startswith("/*", index):
            depth += 1
            index += 2
        elif source.startswith("*/", index):
            depth -= 1
            index += 2
        else:
            index += 1
    _blank(chars, start, index)
    return index


def _blank_quoted(chars: list[str], source: str, start: int, quote: str) -> int:
    """Blank a quoted literal beginning at *start* and return the next index."""
    _blank(chars, start, start + 1)
    index = start + 1
    while index < len(source):
        if source[index] == "\\":
            _blank(chars, index, min(index + 2, len(source)))
            index += 2
        elif source[index] == quote:
            _blank(chars, index, index + 1)
            return index + 1
        else:
            _blank(chars, index, index + 1)
            index += 1
    return index


def _is_char_literal(source: str, index: int) -> bool:
    """Return whether the quote at *index* opens a character literal."""
    return _CHAR_LITERAL.match(source, index + 1) is not None


def _is_identifier_char(char: str) -> bool:
    """Return whether *char* may appear in a Rust identifier."""
    return char.isalnum() or char == "_"


def _raw_prefix_length(source: str, index: int) -> int:
    """Return the length of the raw-string prefix at *index*, or zero."""
    if source.startswith(("br", "cr"), index):
        return 2
    if source.startswith("r", index):
        return 1
    return 0


def _is_raw_string_start(source: str, index: int) -> bool:
    """Return whether a raw string literal begins at *index*."""
    prefix_length = _raw_prefix_length(source, index)
    if not prefix_length:
        return False
    if index and _is_identifier_char(source[index - 1]):
        return False
    cursor = index + prefix_length
    while cursor < len(source) and source[cursor] == "#":
        cursor += 1
    return cursor < len(source) and source[cursor] == '"'


def _blank_raw_string(chars: list[str], source: str, start: int) -> int:
    """Blank a raw string literal and return the index after its closing hash."""
    prefix_length = _raw_prefix_length(source, start)
    cursor = start + prefix_length
    hashes = 0
    while cursor < len(source) and source[cursor] == "#":
        hashes += 1
        cursor += 1
    cursor += 1  # opening quote
    closer = '"' + "#" * hashes
    end = source.find(closer, cursor)
    end = len(source) if end == -1 else end + len(closer)
    _blank(chars, start, end)
    return end


def _blank_double_quoted(chars: list[str], source: str, index: int) -> int:
    """Blank a double-quoted literal and return the next index."""
    return _blank_quoted(chars, source, index, '"')


def _blank_char_literal(chars: list[str], source: str, index: int) -> int:
    """Blank a character literal and return the next index."""
    return _blank_quoted(chars, source, index, "'")


# Ordered detectors and blankers. The comment checks must precede the quote
# checks, and the raw-string detector must precede the plain quote check.
_BLANKERS: tuple[
    tuple[cabc.Callable[[str, int], bool], cabc.Callable[[list[str], str, int], int]],
    ...,
] = (
    (lambda source, index: source.startswith("//", index), _blank_line_comment),
    (lambda source, index: source.startswith("/*", index), _blank_block_comment),
    (_is_raw_string_start, _blank_raw_string),
    (lambda source, index: source[index] == '"', _blank_double_quoted),
    (
        lambda source, index: source[index] == "'" and _is_char_literal(source, index),
        _blank_char_literal,
    ),
)


def _blank_next(chars: list[str], source: str, index: int) -> int:
    """Blank the construct at *index* and return the next position."""
    for matches, blanker in _BLANKERS:
        if matches(source, index):
            return blanker(chars, source, index)
    return index + 1
