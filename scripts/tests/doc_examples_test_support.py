"""Shared fixtures for the documentation example checker tests.

The unit and resolution test modules both build synthetic crate trees. Keeping
the writer here means the layout rule has one definition.
"""

import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def write_tree(root: Path, files: cabc.Mapping[str, str]) -> None:
    """Write *files*, keyed by repository-relative path, beneath *root*."""
    for relative, content in files.items():
        target = root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
