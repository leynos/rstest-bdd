"""Install and identify the interrupted-preparation stand-in compilers.

The interruption controls in ``variant_admission_workflow_interrupt`` select a
stand-in compiler through a scratch ``build.rustc`` configuration. Two
stand-ins are needed:

- The *probe* stand-in records its arguments, process id, process group and
  session, then blocks. The toolchain ``-vV`` probe runs it through the bounded
  runner, which puts every probe in a process group of its own, so interrupting
  the preparation's Make group does not reach the stand-in. The checker records
  its identity and terminates and verifies it separately.
- The *compile* stand-in answers every compiler query by delegating to the real
  ``rustc`` and blocks only on a fixture compilation (``--crate-name
  variant_fixture``). That lets a control interrupt the preparation while a
  fixture command is running, leaving the command's ``started`` report line
  without a completion.

Both stand-ins record their process group and session alongside their process
id. Process termination keys on the group only when the stand-in leads that
group, since only then is the group the stand-in's own and safe to signal as a
whole; a stand-in launched by an ambient compiler wrapper is terminated by
process id.

This module owns the scripts' text and the acknowledgement record; process
termination lives beside it in ``variant_admission_workflow_processes``.
"""

import shlex
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

#: The probe stand-in compiler's acknowledgement file name.
STAND_IN_ACK_NAME = ".variant-admission-stand-in.ack"

#: The probe stand-in compiler script's name under the scratch root.
STAND_IN_SCRIPT_NAME = ".variant-admission-stand-in-rustc"

#: The compile-gating stand-in's acknowledgement file name.
COMPILE_STAND_IN_ACK_NAME = ".variant-admission-compile-stand-in.ack"

#: The compile-gating stand-in's script name under the scratch root.
COMPILE_STAND_IN_SCRIPT_NAME = ".variant-admission-compile-stand-in-rustc"

#: The crate name of the fixture the compile stand-in gates.
FIXTURE_CRATE_NAME = "variant_fixture"

#: The probe flag the probe stand-in must be acknowledged for.
PROBE_FLAG = "-vV"

#: The identity fields every acknowledgement must carry.
REQUIRED_IDENTITY_FIELDS = ("pid", "pgid", "sid")


class StandInRecord(typ.NamedTuple):
    """What a stand-in recorded when it started.

    Attributes
    ----------
    arguments : str
        The arguments the invocation named, space-joined.
    pid : int
        The stand-in process's own id.
    pgid : int
        The process group the stand-in found itself in.
    sid : int
        The session the stand-in found itself in.
    """

    arguments: str
    pid: int
    pgid: int
    sid: int


def _record_header(ack: Path) -> str:
    """Return the shell fragment that records an invocation and its identity."""
    return (
        "#!/bin/sh\n"
        "{\n"
        "  printf '%s\\n' \"$*\"\n"
        "  printf 'pid=%s\\n' \"$$\"\n"
        "  printf 'pgid=%s\\n' \"$(ps -o pgid= -p $$ | tr -d ' ')\"\n"
        "  printf 'sid=%s\\n' \"$(ps -o sid= -p $$ | tr -d ' ')\"\n"
        f"}} > '{ack}'\n"
    )


def write_stand_in(scratch: Path) -> Path:
    """Install a stand-in compiler that records its invocation and blocks.

    The script records its arguments and process identity in the
    acknowledgement file, then replaces itself with a sleeping process so the
    recorded id names exactly the process left behind.

    Parameters
    ----------
    scratch : Path
        The scratch root the script is written into.

    Returns
    -------
    Path
        The executable script's path.
    """
    script = scratch / STAND_IN_SCRIPT_NAME
    ack = scratch / STAND_IN_ACK_NAME
    script.write_text(
        _record_header(ack) + "exec sleep 600\n",
        encoding="utf-8",
    )
    script.chmod(0o755)
    return script


def write_compile_stand_in(scratch: Path, real_rustc: str) -> Path:
    """Install a stand-in that delegates queries and blocks on compiling.

    Every invocation records its arguments and process identity. A fixture
    compilation blocks; any other invocation is a compiler query, so the real
    ``rustc`` named by *real_rustc* answers it unchanged. Delegation matters
    because Cargo's stdin ``--print=file-names`` target probe and the compiler
    version query need the real compiler's answers, and an ambient compiler
    wrapper classifies those invocations by their exact argument vectors.

    Parameters
    ----------
    scratch : Path
        The scratch root the script is written into.
    real_rustc : str
        The real compiler path the stand-in delegates queries to.

    Returns
    -------
    Path
        The executable script's path.
    """
    script = scratch / COMPILE_STAND_IN_SCRIPT_NAME
    ack = scratch / COMPILE_STAND_IN_ACK_NAME
    script.write_text(
        _record_header(ack)
        + 'case " $* " in\n'
        + f'  *" --crate-name {FIXTURE_CRATE_NAME} "*)\n'
        + "    exec sleep 600\n"
        + "    ;;\n"
        + "  *)\n"
        + f'    exec {shlex.quote(real_rustc)} "$@"\n'
        + "    ;;\n"
        + "esac\n",
        encoding="utf-8",
    )
    script.chmod(0o755)
    return script


def read_record(ack: Path) -> StandInRecord:
    """Read the stand-in's acknowledgement record.

    Parameters
    ----------
    ack : Path
        The acknowledgement file the stand-in writes.

    Returns
    -------
    StandInRecord
        The recorded arguments and process identity.

    Raises
    ------
    RuntimeError
        If the file is missing, empty, or lacks a numeric ``pid=``, ``pgid=``
        or ``sid=`` line. The caller treats this as a step failure or keeps
        polling while a stand-in is starting.
    """
    lines = _read_acknowledgement_lines(ack)
    fields = _parse_identity_fields(lines)
    missing = [name for name in REQUIRED_IDENTITY_FIELDS if name not in fields]
    if missing:
        msg = (
            "the stand-in compiler's acknowledgement lacked "
            f"{', '.join(missing)}; the process cannot be verified: {lines!r}"
        )
        raise RuntimeError(msg)
    return StandInRecord(
        arguments=lines[0],
        pid=fields["pid"],
        pgid=fields["pgid"],
        sid=fields["sid"],
    )


def _read_acknowledgement_lines(ack: Path) -> list[str]:
    """Return the non-empty acknowledgement lines, raising if absent."""
    if not ack.exists():
        msg = f"the stand-in compiler wrote no acknowledgement file at {ack}"
        raise RuntimeError(msg)
    lines = ack.read_text(encoding="utf-8").splitlines()
    if not lines:
        msg = f"the stand-in compiler wrote an empty acknowledgement at {ack}"
        raise RuntimeError(msg)
    return lines


def _parse_identity_fields(lines: list[str]) -> dict[str, int]:
    """Return the numeric ``name=value`` fields recorded after the arguments."""
    fields: dict[str, int] = {}
    for line in lines[1:]:
        name, separator, value = line.partition("=")
        if separator and value.isdigit():
            fields[name] = int(value)
    return fields


def try_read_record(ack: Path) -> StandInRecord | None:
    """Return [`read_record`] or None when the record is absent or unreadable."""
    try:
        return read_record(ack)
    except OSError, RuntimeError:
        return None


def is_probe_record(record: StandInRecord) -> bool:
    """Return whether *record* names the toolchain ``-vV`` probe."""
    return PROBE_FLAG in record.arguments.split()


def is_compile_record(record: StandInRecord) -> bool:
    """Return whether *record* names the fixture crate's compilation."""
    tokens = record.arguments.split()
    return "--crate-name" in tokens and FIXTURE_CRATE_NAME in tokens
