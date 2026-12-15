#!/usr/bin/env python3
r"""
Compare recorded and generated `rstest-bdd` public-API surfaces.

`cargo public-api` prints one public item per line, so the surface test is a
line comparison: a name that appears, disappears, or changes its rendering
moves a line. This module owns that comparison and the wording attached to it.
The subprocess boundary lives in :mod:`public_api_commands`, and the
command-line entry point lives in :mod:`check_public_api`.

Two comparisons matter. The first is between the surface recorded in
`tools/public-api/` and the surface generated from the working tree; a
difference is an unrecorded API decision. The second is between the working
tree and the last published release; its additions are the changes a downstream
glob importer can collide with, so the gate names the prelude additions
explicitly.

Examples
--------
>>> change = compare_surfaces("pub fn a\n", "pub fn a\npub fn b\n")
>>> change.added
('pub fn b',)
>>> change.is_empty()
False
>>> parse_published_diff("Added items to the public API\n+pub fn b\n").added
('pub fn b',)
"""

import dataclasses
import difflib

PRELUDE_PATH = "rstest_bdd::prelude::"
ADDED_MARKER = "+"
REMOVED_MARKER = "-"
SECTION_HEADINGS = {
    "Removed items from the public API": "removed",
    "Changed items in the public API": "changed",
    "Added items to the public API": "added",
}
UNDERLINE = "="


class PublishedDiffError(ValueError):
    """The published diff output could not be recognized.

    Raised rather than returning an empty diff, so a tool upgrade that renames
    a heading cannot turn an unrecognized delta into a clean report.
    """


@dataclasses.dataclass(frozen=True, slots=True)
class SurfaceChange:
    """The line-level difference between two public-API listings."""

    added: tuple[str, ...]
    removed: tuple[str, ...]

    def is_empty(self) -> bool:
        """
        Return whether both listings hold the same items.

        Returns
        -------
        bool
            ``True`` when nothing was added or removed.
        """
        return not self.added and not self.removed

    def prelude_additions(self) -> tuple[str, ...]:
        """
        Return added items reachable through `rstest_bdd::prelude`.

        Returns
        -------
        tuple[str, ...]
            The added items whose path contains the prelude prefix.
        """
        return tuple(item for item in self.added if PRELUDE_PATH in item)


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedDiff:
    """The item changes between the last published release and this tree."""

    added: tuple[str, ...]
    removed: tuple[str, ...]
    changed: tuple[tuple[str, str], ...]

    def is_empty(self) -> bool:
        """
        Return whether the working tree matches the published release.

        Returns
        -------
        bool
            ``True`` when nothing was added, removed, or changed.
        """
        return not self.added and not self.removed and not self.changed

    def prelude_additions(self) -> tuple[str, ...]:
        """
        Return published-release additions reachable through the prelude.

        Returns
        -------
        tuple[str, ...]
            Added and changed-to items whose path contains the prelude prefix.
        """
        changed = (new for _, new in self.changed)
        return tuple(item for item in (*self.added, *changed) if PRELUDE_PATH in item)

    def summary(self, baseline: str) -> str:
        """
        Render one line describing the change against *baseline*.

        Parameters
        ----------
        baseline : str
            The published version the diff was taken against.

        Returns
        -------
        str
            A one-line count of added, removed, and changed items.
        """
        return (
            f"compared with published {baseline}: "
            f"{len(self.added)} added, {len(self.removed)} removed, "
            f"{len(self.changed)} changed"
        )


def listing_lines(text: str) -> tuple[str, ...]:
    """
    Return the normalized item lines in a public-API listing.

    Parameters
    ----------
    text : str
        Standard output from `cargo public-api`.

    Returns
    -------
    tuple[str, ...]
        The item lines with platform line endings removed, blank edges dropped,
        and trailing whitespace trimmed from each line.
    """
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    while lines and not lines[-1].strip():
        lines.pop()
    while lines and not lines[0].strip():
        lines.pop(0)
    return tuple(line.rstrip() for line in lines)


def empty_listing(text: str) -> bool:
    """
    Return whether *text* holds no public items.

    Parameters
    ----------
    text : str
        Standard output from `cargo public-api`.

    Returns
    -------
    bool
        True when the normalized listing is empty.
    """
    return not listing_lines(text)


def compare_surfaces(recorded: str, generated: str) -> SurfaceChange:
    """
    Compare the recorded surface with a freshly generated one.

    Parameters
    ----------
    recorded : str
        The recorded listing read from `tools/public-api/`.
    generated : str
        The listing generated from the working tree.

    Returns
    -------
    SurfaceChange
        The added and removed lines, in listing order.
    """
    recorded_lines = listing_lines(recorded)
    generated_lines = listing_lines(generated)
    matcher = difflib.SequenceMatcher(
        a=recorded_lines,
        b=generated_lines,
        autojunk=False,
    )
    added: list[str] = []
    removed: list[str] = []
    for tag, old_start, old_end, new_start, new_end in matcher.get_opcodes():
        if tag in {"delete", "replace"}:
            removed.extend(recorded_lines[old_start:old_end])
        if tag in {"insert", "replace"}:
            added.extend(generated_lines[new_start:new_end])
    return SurfaceChange(tuple(added), tuple(removed))


def render_surface_diff(
    recorded: str,
    generated: str,
    *,
    recorded_label: str,
    generated_label: str,
) -> str:
    """
    Render the difference between two listings as a unified diff.

    Parameters
    ----------
    recorded : str
        The recorded listing.
    generated : str
        The freshly generated listing.
    recorded_label : str
        The file label shown for the recorded side.
    generated_label : str
        The file label shown for the generated side.

    Returns
    -------
    str
        A unified diff without trailing newlines, or an empty string when the
        listings agree.
    """
    lines = difflib.unified_diff(
        listing_lines(recorded),
        listing_lines(generated),
        fromfile=recorded_label,
        tofile=generated_label,
        lineterm="",
    )
    return "\n".join(lines)


def _sections(text: str) -> dict[str, tuple[str, ...]]:
    """
    Split `cargo public-api diff` output into its three item sections.

    Parameters
    ----------
    text : str
        Standard output from `cargo public-api --color never diff`.

    Returns
    -------
    dict[str, tuple[str, ...]]
        The lines belonging to each section, keyed by ``removed``,
        ``changed``, and ``added``.

    Raises
    ------
    PublishedDiffError
        If a non-empty line appears before any recognized section heading.
    """
    sections: dict[str, list[str]] = {"removed": [], "changed": [], "added": []}
    parser = _SectionParser()
    for line in listing_lines(text):
        parser.consume(line, sections)
    if text.strip() and not parser.heading_seen:
        message = "the published diff output has no recognized section heading"
        raise PublishedDiffError(message)
    return {name: tuple(lines) for name, lines in sections.items()}


class _SectionParser:
    """Track the current section as lines are consumed.

    Extracting the per-line state transitions keeps :func:`_sections` a simple
    loop and gives the heading/underline/noise rules one home.
    """

    def __init__(self) -> None:
        """Start before any section heading."""
        self.current: str | None = None
        self.heading_seen = False

    def consume(self, line: str, sections: dict[str, list[str]]) -> None:
        """Classify *line* and either skip it, switch section, or record it."""
        heading = self._heading(line)
        if heading is not None:
            self.current = heading
            self.heading_seen = True
            return
        if _is_heading_underline(line):
            return
        if self.current is None:
            self._reject_orphan(line)
            return
        if not _is_section_noise(line):
            sections[self.current].append(line)

    @staticmethod
    def _heading(line: str) -> str | None:
        """Return the section key *line* heads, if any."""
        for name, key in SECTION_HEADINGS.items():
            if line.startswith(name):
                return key
        return None

    @staticmethod
    def _reject_orphan(line: str) -> None:
        """Raise on a non-blank line that appears before any heading."""
        if line.strip():
            message = f"published diff line outside any recognized section: {line!r}"
            raise PublishedDiffError(message)


def _is_heading_underline(line: str) -> bool:
    """Return whether *line* is a section heading's underline."""
    return bool(line) and set(line) == {UNDERLINE}


def _is_section_noise(line: str) -> bool:
    """Return whether *line* carries no item text."""
    if not line:
        return True
    return set(line) == {"="} or line == "(none)"


def _marked_items(lines: tuple[str, ...], marker: str, section: str) -> tuple[str, ...]:
    """Return the item text on lines carrying *marker*, failing closed otherwise."""
    items: list[str] = []
    for line in lines:
        if not line.startswith(marker):
            message = f"unmarked item in the {section} section: {line!r}"
            raise PublishedDiffError(message)
        items.append(line[len(marker) :].strip())
    return tuple(items)


def _changed_pairs(lines: tuple[str, ...]) -> tuple[tuple[str, str], ...]:
    """Pair each removed line with its added line, failing closed otherwise."""
    if len(lines) % 2 != 0:
        message = f"the changed section has an unpaired line: {lines[-1]!r}"
        raise PublishedDiffError(message)
    pairs: list[tuple[str, str]] = []
    for index in range(0, len(lines), 2):
        old, new = lines[index], lines[index + 1]
        if not (old.startswith(REMOVED_MARKER) and new.startswith(ADDED_MARKER)):
            message = (
                f"the changed section is not a removed/added pair: {old!r}, {new!r}"
            )
            raise PublishedDiffError(message)
        pairs.append((
            old[len(REMOVED_MARKER) :].strip(),
            new[len(ADDED_MARKER) :].strip(),
        ))
    return tuple(pairs)


def parse_published_diff(text: str) -> PublishedDiff:
    """
    Parse `cargo public-api diff` output into added, removed, and changed items.

    The command prints three headed sections. Removed items carry a leading
    `-`, added items a leading `+`, and a changed item contributes one line of
    each, adjacent inside its own section.

    Parameters
    ----------
    text : str
        Standard output from `cargo public-api --color never diff`.

    Returns
    -------
    PublishedDiff
        The items each section reports. A ``(none)`` section yields no items.

    Raises
    ------
    PublishedDiffError
        If non-empty output carries lines outside a recognized section, a
        section line without its marker, or an unpaired changed line.
    """
    sections = _sections(text)
    if not text.strip():
        message = "the published diff output is empty"
        raise PublishedDiffError(message)
    return PublishedDiff(
        added=_marked_items(sections["added"], ADDED_MARKER, "added"),
        removed=_marked_items(sections["removed"], REMOVED_MARKER, "removed"),
        changed=_changed_pairs(sections["changed"]),
    )
