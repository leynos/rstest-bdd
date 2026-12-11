#!/usr/bin/env python3
"""The injected effects one fixture-cache command runs against.

The owner and the setup command share a repository root, an environment, a
Cargo runner, and a clock. Keeping that context in its own module lets the
owner, the setup command, and the reporting boundary import it without a
cycle, and makes every process and clock dependency explicit at the call site.
"""

import collections.abc as cabc
import dataclasses
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the runner type names Cargo's captured result.
from pathlib import Path

#: One locked, offline validation, returning Cargo's captured result.
type Runner = cabc.Callable[[Path], subprocess.CompletedProcess[str]]

#: The monotonic clock a validation run's duration is measured with.
type Clock = cabc.Callable[[], float]


@dataclasses.dataclass(frozen=True, slots=True)
class ValidationContext:
    """The repository, environment, and effects a validation depends on.

    Grouping these keeps the mode functions inside the argument budget and
    makes the subprocess boundary and clock explicit for tests.
    """

    root: Path
    env: cabc.Mapping[str, str]
    runner: Runner
    clock: Clock
