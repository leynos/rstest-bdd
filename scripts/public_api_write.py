#!/usr/bin/env python3
"""
Write a recorded public-API surface atomically.

The gate replaces a recording only when ``make update-public-api`` runs. This
module owns that write: it creates a temporary file in the recording's directory,
writes and closes it, then renames it over the recording, so a reader never sees
a partial file and a failed write leaves no stray temporary. The temporary is
created with mode ``0o666`` so the kernel applies the caller's umask.
"""

import os
import secrets
import typing as typ

if typ.TYPE_CHECKING:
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

    The file is opened with mode ``0o666`` so the kernel applies the caller's
    umask, giving the recording the mode a normal write would produce without
    probing or changing the process-wide umask.

    Returns
    -------
    Path
        The empty temporary file's path.

    Raises
    ------
    OSError
        If the temporary cannot be created after bounded name retries.
    """
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL
    for _ in range(100):
        path = directory / f".surface-{secrets.token_hex(8)}.tmp"
        try:
            descriptor = os.open(path, flags, 0o666)
        except FileExistsError:
            continue
        os.close(descriptor)
        return path
    message = "could not create a unique temporary file"
    raise OSError(message)
