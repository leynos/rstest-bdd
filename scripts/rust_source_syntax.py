"""Read the facade paths of Rust source.

The example checker asks whether a path reaches the facade crate root
outside its prelude. This module answers that for blanked source, including
grouped paths, raw identifiers, and absolute paths. Whether a ``use``
declaration imports the prelude is answered by ``rust_use_trees``.
"""

import re

from rust_source_blanking import is_identifier_char

# Words that cannot own a ``::`` path. The path owners among the keywords are
# listed separately, because `self`, `super`, `crate` and `Self` can.
_PATH_OWNER_KEYWORDS = frozenset(("self", "super", "crate", "Self"))
_KEYWORDS = frozenset((
    "abstract",
    "as",
    "async",
    "await",
    "become",
    "box",
    "break",
    "const",
    "continue",
    "do",
    "dyn",
    "else",
    "enum",
    "extern",
    "false",
    "final",
    "fn",
    "for",
    "gen",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "macro",
    "match",
    "mod",
    "move",
    "mut",
    "override",
    "priv",
    "pub",
    "ref",
    "return",
    "static",
    "struct",
    "trait",
    "true",
    "try",
    "type",
    "typeof",
    "unsafe",
    "unsized",
    "use",
    "virtual",
    "where",
    "while",
    "yield",
))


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


def _root_paths(code: str, root_prefix: str) -> list[tuple[re.Match[str], str, int]]:
    """Pair every ``root_prefix::`` match with its trimmed tail and start."""
    pattern = re.compile(rf"\b{re.escape(root_prefix)}\s*::")
    paths: list[tuple[re.Match[str], str, int]] = []
    for match in pattern.finditer(code):
        if not is_path_start(code, match.start()):
            continue
        after = code[match.end() :]
        trimmed = after.lstrip()
        paths.append((match, trimmed, match.end() + len(after) - len(trimmed)))
    return paths


def is_path_start(code: str, start: int) -> bool:
    """
    Return whether the segment at *start* begins a path, not a sub-path.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    start : int
        The index of the segment to classify.

    Returns
    -------
    bool
        ``True`` when the segment starts a path rather than continuing one
        through ``::`` or an enclosing use-tree prefix.
    """
    path_start = _token_start(code, start)
    if path_start == 0:
        return True
    index = _preceding_token(code, path_start)
    if index is None:
        return True
    if _ends_with_separator(code, index):
        return _follows_separator(code, index)
    return _follows_boundary(code, path_start, index)


def _token_start(code: str, start: int) -> int:
    """Return the start of the token at *start*, before a raw ``r#``."""
    return start - 2 if code[max(0, start - 2) : start] == "r#" else start


def _ends_with_separator(code: str, index: int) -> bool:
    """Return whether the two characters ending at *index* are ``::``."""
    return index >= 1 and code[index - 1 : index + 1] == "::"


def _follows_separator(code: str, index: int) -> bool:
    """Return whether a ``::`` ending at *index* makes a path absolute."""
    owner = _preceding_token(code, index - 1)
    if owner is None or not is_identifier_char(code[owner]):
        return True
    # `support::facade` is an interior path; after a keyword such as `use` or
    # `return`, the `::` makes the path absolute.
    return not _is_path_owner(code, owner)


def _follows_boundary(code: str, path_start: int, index: int) -> bool:
    """Return whether the character before *path_start* is a separator."""
    if code[index] in "{,":
        return not _inherits_group_prefix(code, path_start)
    immediate = code[path_start - 1]
    return immediate.isspace() or not (
        is_identifier_char(immediate) or immediate == "#"
    )


def _preceding_token(code: str, start: int) -> int | None:
    """Return the index of the last non-space character before *start*."""
    index = start - 1
    while index >= 0 and code[index].isspace():
        index -= 1
    return index if index >= 0 else None


def _is_path_owner(code: str, index: int) -> bool:
    """Return whether the word ending at *index* can own a ``::`` path."""
    start = index
    while start >= 0 and is_identifier_char(code[start]):
        start -= 1
    if _is_raw_prefix(code, start):
        return True
    if start >= 0 and code[start] == "'":
        # A lifetime such as `'a` is not a path segment; `&'a ::facade` is
        # an absolute path.
        return False
    word = code[start + 1 : index + 1]
    return word in _PATH_OWNER_KEYWORDS or word not in _KEYWORDS


def _is_raw_prefix(code: str, index: int) -> bool:
    """Return whether *index* points just past a raw identifier's ``r#``."""
    return index >= 1 and code[index] == "#" and code[index - 1] == "r"


def _inherits_group_prefix(code: str, start: int) -> bool:
    """Return whether the path at *start* continues a use-tree prefix."""
    boundary = _preceding_token(code, start)
    if boundary is None or code[boundary] not in "{,":
        return False
    brace = _enclosing_brace(code, boundary)
    if brace is None:
        return False
    if _group_is_prefixed(code, brace):
        return True
    # A prefix-free brace may itself sit inside a prefixed group, as in
    # `support::{{rstest_bdd::Thing}}`; its members still inherit `support::`.
    return _inherits_group_prefix(code, brace)


def _group_is_prefixed(code: str, brace: int) -> bool:
    """Return whether the group opened at *brace* follows a path prefix."""
    separator = _preceding_token(code, brace)
    if separator is None or separator < 1:
        return False
    if code[separator - 1 : separator + 1] != "::":
        return False
    owner = _preceding_token(code, separator - 1)
    # `::{...}` is absolute; `path::{...}` gives its members that path.
    return (
        owner is not None
        and is_identifier_char(code[owner])
        and (_is_path_owner(code, owner))
    )


def _enclosing_brace(code: str, boundary: int) -> int | None:
    """Return the index of the ``{`` enclosing the member at *boundary*."""
    depth = 0
    for index in range(boundary, -1, -1):
        match code[index]:
            case "}" | ")" | "]":
                depth += 1
            case "{" if depth == 0:
                return index
            case "{" | "(" | "[":
                if depth == 0:
                    return None
                depth -= 1
    return None


def _first_token(text: str) -> str | None:
    """Return the identifier *text* starts with, if it starts with one."""
    match = re.match(r"(?:r#)?([A-Za-z_][A-Za-z0-9_]*)", text)
    return match.group(1) if match else None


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


def _group_end(rest: str) -> int:
    """Return the index one past the balanced group that opens *rest*."""
    depth = 0
    for index, char in enumerate(rest):
        match char:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return index + 1
    return 0


def _path_end(rest: str, token_start: int, *, group: bool) -> int:
    """Return the index one past the path that starts at *token_start*."""
    if group:
        return token_start + _group_end(rest)
    match = re.match(r"(?:r#)?[A-Za-z_][A-Za-z0-9_]*", rest)
    return token_start + (match.end() if match else 0)
