"""Sparse-index lookup and the crates.io HTTP upload transport.

The registry adapter is kept separate from the guarded publisher so that
index parsing, URL construction and the raw HTTP request can be tested and
replaced independently of the admission and ordering policy.
"""

import json
import typing as typ
import urllib.error
import urllib.request

from release_command import ReleaseGateError

if typ.TYPE_CHECKING:
    import collections.abc as cabc

DEFAULT_INDEX_BASE = "https://index.crates.io"
_INDEX_PREFIX = "https://"
_HTTP_NOT_FOUND = 404
_U32 = 4
_SHORT_NAME = 1
_MEDIUM_NAME = 2
_LONG_NAME = 3

#: Optional upload, useful for tests and a fake endpoint.
type Transport = cabc.Callable[[str, bytes, dict[str, str]], tuple[int, bytes]]


def index_path(name: str) -> str:
    """Return the sparse-index path for crate *name*."""
    lowered = name.lower()
    length = len(lowered)
    if length == _SHORT_NAME:
        return f"1/{lowered}"
    if length == _MEDIUM_NAME:
        return f"2/{lowered}"
    if length == _LONG_NAME:
        return f"3/{lowered[0]}/{lowered}"
    return f"{lowered[:2]}/{lowered[2:4]}/{lowered}"


def index_entry(
    name: str, version: str, base: str, timeout: float = 30.0
) -> dict[str, object] | None:
    """Return the published index entry for *name* *version*, when present.

    Parameters
    ----------
    name:
        Crate name.
    version:
        Version to look up.
    base:
        Registry index base URL.
    timeout:
        Request timeout in seconds.

    Returns
    -------
    dict[str, object] | None
        The entry naming ``cksum``, or ``None`` when absent.
    """
    body = _index_body(name, _index_url(name, base), timeout)
    if body is None:
        return None
    return _matching_entry(name, version, body)


def _index_url(name: str, base: str) -> str:
    """Return the sparse-index URL for crate *name* under *base*."""
    origin = (
        base if base.startswith(("https://", "http://")) else f"{_INDEX_PREFIX}{base}"
    )
    return f"{origin.rstrip('/')}/{index_path(name)}"


def _index_body(name: str, url: str, timeout: float) -> str | None:
    """Return the index document for *name*, or ``None`` when not found."""
    request = urllib.request.Request(  # ruff: ignore[suspicious-url-open-usage] - fixed registry index URL
        url, headers={"Accept": "application/json"}
    )
    try:
        # ruff: ignore[suspicious-url-open-usage] - fixed registry index URL
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        if error.code == _HTTP_NOT_FOUND:
            return None
        message = f"index lookup for {name} failed with HTTP {error.code}"
        raise ReleaseGateError(message) from error
    except OSError as error:
        message = f"index lookup for {name} failed: {error}"
        raise ReleaseGateError(message) from error


def _matching_entry(name: str, version: str, body: str) -> dict[str, object] | None:
    """Return the index entry for *version*, or ``None`` when absent."""
    for line in body.splitlines():
        if not line.strip():
            continue
        entry = _parse_entry(name, line)
        if entry.get("vers") == version:
            return entry
    return None


def _parse_entry(name: str, line: str) -> dict[str, object]:
    """Return one decoded index line as a dictionary."""
    try:
        entry = json.loads(line)
    except json.JSONDecodeError as error:
        message = f"index entry for {name} is not JSON: {error}"
        raise ReleaseGateError(message) from error
    if not isinstance(entry, dict):
        message = f"index entry for {name} is not a JSON object"
        raise ReleaseGateError(message)
    return typ.cast("dict[str, object]", entry)


def http_transport(url: str, body: bytes, headers: dict[str, str]) -> tuple[int, bytes]:
    """Send one publish request to *url* and return ``(status, body)``.

    Parameters
    ----------
    url:
        Registry upload endpoint.
    body:
        Encoded publish envelope.
    headers:
        Request headers, including ``Authorization``.

    Returns
    -------
    tuple[int, bytes]
        HTTP status and response body.

    Raises
    ------
    ReleaseGateError
        If the request cannot be sent.
    """
    request = urllib.request.Request(  # ruff: ignore[suspicious-url-open-usage] - fixed registry API URL
        url, data=body, headers=headers, method="PUT"
    )
    try:
        # ruff: ignore[suspicious-url-open-usage] - fixed registry API URL
        with urllib.request.urlopen(request, timeout=120) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()
    except OSError as error:
        message = f"publish upload failed: {error}"
        raise ReleaseGateError(message) from error
