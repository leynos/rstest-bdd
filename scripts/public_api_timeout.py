"""The wall-clock bound, validation, and reap timing shared by the gate.

Each `cargo public-api` child runs under a positive finite deadline so a stall
becomes a named gate error rather than an indefinite wait. A finite value far
above :data:`MAX_CHILD_TIMEOUT_SECONDS` still overflows the platform wait
primitive before a deadline can be established, leaving a live child with no
bound, so the validator rejects it before any process starts.
"""

import dataclasses
import math
import time
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: How long one `cargo public-api` child may run before its tree is ended.
#:
#: A cold listing builds the whole crate's rustdoc JSON; the published diff can
#: additionally fetch a crate. Both finish well inside this bound on a hosted
#: runner, and the hosted `lint` job's own timeout is larger still. This exists
#: to turn a stall into a named gate error, not to pace a healthy build.
CHILD_TIMEOUT_SECONDS = 900.0

#: The largest bound a caller may request for one child.
MAX_CHILD_TIMEOUT_SECONDS = 86_400.0


@dataclasses.dataclass(frozen=True, slots=True)
class ReapBounds:
    """The grace period, poll interval, clock, and sleep for ending a tree.

    Attributes
    ----------
    grace_seconds : float
        How long a terminated tree is given to exit before it is killed.
    poll_seconds : float
        How long a poll loop sleeps between checks.
    monotonic : collections.abc.Callable[[], float]
        Clock supplying deadline instants; defaults to ``time.monotonic``.
    sleep : collections.abc.Callable[[float], None]
        Wait function between polls; defaults to ``time.sleep``.
    """

    grace_seconds: float
    poll_seconds: float
    monotonic: cabc.Callable[[], float] = time.monotonic
    sleep: cabc.Callable[[float], None] = time.sleep

    def deadline(self) -> float:
        """Return the clock instant *grace_seconds* from now."""
        return self.monotonic() + self.grace_seconds


def timeout_error(timeout: float) -> str | None:
    """Return why *timeout* cannot bound a child, or ``None`` when it can.

    A selector cannot wait for infinity, NaN, a non-positive duration, or a
    finite value too large to convert to a wait timeout. Every bound the gate
    runs under must be a positive finite number of seconds within
    :data:`MAX_CHILD_TIMEOUT_SECONDS`.

    Returns
    -------
    str | None
        A diagnostic naming the unusable bound, or ``None`` when it is usable.
    """
    if not math.isfinite(timeout) or timeout <= 0:
        return _timeout_diagnostic(timeout)
    if timeout > MAX_CHILD_TIMEOUT_SECONDS:
        return _timeout_diagnostic(timeout)
    return None


def _timeout_diagnostic(timeout: float) -> str:
    """Name the rejected bound and the supported range."""
    return (
        "timeout must be a positive finite number of seconds no greater"
        f" than {MAX_CHILD_TIMEOUT_SECONDS:g}, not {timeout!r}"
    )
