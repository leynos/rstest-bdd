#!/usr/bin/env python3
"""Data model for the allowlisted fixture-cache warm-up recipes.

Each recipe has a stable name, one or more structured commands, and optional
staging and cleanup hooks. Commands are always argv sequences with an explicit
working directory and environment; no shell string is ever constructed.
"""

import collections.abc as cabc
import dataclasses
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

#: Per-command wall-clock bound in seconds.
DEFAULT_COMMAND_TIMEOUT = 3600.0

#: A callback preparing staging files before a recipe runs.
type PrepareHook = cabc.Callable[[], None]

#: A callback removing transient staged files after a recipe runs.
type CleanupHook = cabc.Callable[[], None]


@dataclasses.dataclass(frozen=True, slots=True)
class CommandSpec:
    """One structured child-process command."""

    argv: tuple[str, ...]
    cwd: Path
    env: dict[str, str]
    timeout: float = DEFAULT_COMMAND_TIMEOUT


@dataclasses.dataclass(frozen=True, slots=True)
class Recipe:
    """One named warm-up recipe and its staging lifecycle."""

    name: str
    commands: tuple[CommandSpec, ...]
    prepare: PrepareHook | None = None
    cleanup: CleanupHook | None = None


@dataclasses.dataclass(frozen=True, slots=True)
class WarmupContext:
    """Repository and environment inputs shared by recipe builders."""

    root: Path
    ambient: dict[str, str]
    show_env_text: str
    command_timeout: float = DEFAULT_COMMAND_TIMEOUT
    target_triple: str | None = None
