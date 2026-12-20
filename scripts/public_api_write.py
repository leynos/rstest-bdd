#!/usr/bin/env python3
"""
Write a recorded public-API surface atomically.

The gate replaces a recording only when ``make update-public-api`` runs. This
module owns that write: it creates a temporary file in the recording's directory,
writes it through the exclusive descriptor that created it, then renames it over
the recording, so a reader never sees a partial file and a failed write leaves
no stray temporary. The temporary is created with mode ``0o666`` so the kernel
applies the caller's umask without reopening a file the umask may have made
read-only.
"""

import contextlib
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
    temporary_path = _write_temporary(path.parent, text)
    try:
        temporary_path.replace(path)
    except OSError:
        temporary_path.unlink(missing_ok=True)
        raise


def _write_temporary(directory: Path, text: str) -> Path:
    """Create a unique temporary and write *text* through its descriptor.

    The file is opened with mode ``0o666`` so the kernel applies the caller's
    umask, giving the recording the mode a normal write would produce without
    probing or changing the process-wide umask. Writing through the descriptor
    returned by ``os.open`` also works when the umask clears the owner write
    bit, because the file is not reopened by path.

    Parameters
    ----------
    directory : Path
        The directory that will hold the temporary file.
    text : str
        The canonical recording contents to write.

    Returns
    -------
    Path
        The closed temporary file's path, ready to replace the recording.

    Raises
    ------
    OSError
        If the temporary cannot be created after bounded name retries or
        written.
    """
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL
    for _ in range(100):
        path = directory / f".surface-{secrets.token_hex(8)}.tmp"
        try:
            descriptor = os.open(path, flags, 0o666)
        except FileExistsError:
            continue
        try:
            with os.fdopen(descriptor, "w", encoding="utf-8") as temporary:
                temporary.write(text)
        except BaseException:
            with contextlib.suppress(OSError):
                os.close(descriptor)
            with contextlib.suppress(OSError):
                path.unlink(missing_ok=True)
            raise
        return path
    message = "could not create a unique temporary file"
    raise OSError(message)
