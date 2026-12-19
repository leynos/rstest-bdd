#!/usr/bin/env python3
"""
Write a recorded public-API surface atomically.

The gate replaces a recording only when ``make update-public-api`` runs. This
module owns that write: it creates a temporary file in the recording's directory,
writes and closes it, then renames it over the recording, so a reader never sees
a partial file and a failed write leaves no stray temporary. The file keeps the
mode a normal write would give, not the temporary's private `0600`.
"""

import os
import tempfile
from pathlib import Path


def write_atomic(path: Path, text: str) -> None:
    """
    Replace *path* with *text* without exposing a partial file.

    Parameters
    ----------
    path : Path
        The recording to replace.
    text : str
        The canonical recording contents.

    Raises
    ------
    OSError
        If the directory cannot be created, the temporary cannot be written,
        or the rename fails. The temporary is removed first when it exists.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary_path = _temporary_path(path.parent)
    try:
        with temporary_path.open("w", encoding="utf-8") as temporary:
            temporary.write(text)
        temporary_path.replace(path)
    except OSError:
        temporary_path.unlink(missing_ok=True)
        raise


def _temporary_path(directory: Path) -> Path:
    """Create and close an empty temporary file, returning its unique path.

    `mkstemp` creates the file mode 0600 regardless of umask. The recording is
    reviewed repository data and must keep the mode a normal write would give,
    so the temporary is widened to `0o666 & ~umask` before it replaces the
    recording.

    Returns
    -------
    Path
        The empty temporary file's path.

    Raises
    ------
    OSError
        If the temporary cannot be created or its mode cannot be set. The
        file is removed first when it exists.
    """
    descriptor, name = tempfile.mkstemp(dir=directory, suffix=".tmp")
    os.close(descriptor)
    path = Path(name)
    try:
        path.chmod(0o666 & ~_set_umask_and_restore())
    except OSError:
        # `mkstemp` already created the file; drop it so a failed chmod does
        # not leave a stray temporary behind, matching the write guarantee.
        path.unlink(missing_ok=True)
        raise
    return path


# Thread-safety: this mutates the process-wide umask for one call pair; the
# gate runs single-threaded and no concurrent caller may share this helper.
def _set_umask_and_restore() -> int:
    """Return the process umask after briefly setting it to zero and restoring.

    Returns
    -------
    int
        The process umask in effect when this was called.
    """
    current = os.umask(0)
    os.umask(current)
    return current
