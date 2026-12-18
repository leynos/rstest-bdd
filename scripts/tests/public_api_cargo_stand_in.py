"""A portable `cargo` stand-in for the public-API gate's process tests.

The gate's tests split in two. Most drive the script in process with the
subprocess seam replaced by a fake. The rest need a real child, and for those
this module writes a program that answers one `cargo public-api` invocation the
way the tool would, plus a launcher that starts it. It also supplies the
process-id and liveness helpers those tests use to confirm a stalled child and
its descendants are gone after the gate returns.

The launcher differs by platform only in how a program is started: a ``.cmd``
file on Windows and an executable ``sh`` script elsewhere. Both pass their
arguments through unchanged, so the same cases run everywhere. Keeping the
stand-in out of ``public_api_gate_support`` leaves that module inside the
repository's 400-line limit.
"""

import contextlib
import os
import shlex
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the trusted gate script.
import sys
import time
import typing as typ
from pathlib import Path

from receipt_cleanup import process_alive

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from public_api_gate_support import Gate

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
GATE_SCRIPT = REPOSITORY_ROOT / "scripts" / "check_public_api.py"

#: The program the launcher runs. It answers one `cargo public-api`
#: invocation from the `FAKE_*` settings, the way a real tool would, so the
#: gate exercises its own parsing, environment, and error handling unchanged.
#: The optional `FAKE_PID_FILE` and `FAKE_DESCENDANT_PID_FILE` settings record
#: the child and a descendant before the stall, so a case can check their exit
#: without trusting the gate's own timeout message.
FAKE_CARGO_PROGRAM = """\
import os
import pathlib
import subprocess
import sys
import time

pid_file = os.environ.get("FAKE_PID_FILE")
if pid_file:
    pathlib.Path(pid_file).write_text(f"{os.getpid()}\\n", encoding="utf-8")
descendant_file = os.environ.get("FAKE_DESCENDANT_PID_FILE")
if descendant_file:
    descendant = subprocess.Popen(
        [sys.executable, "-c", "import time; time.sleep(120)"]
    )
    pathlib.Path(descendant_file).write_text(
        f"{descendant.pid}\\n", encoding="utf-8"
    )

delay = float(os.environ.get("FAKE_SLEEP", "0"))
if delay:
    time.sleep(delay)

arguments = sys.argv[1:]
with open(os.environ["FAKE_CARGO_LOG"], "a", encoding="utf-8") as log:
    log.write(" ".join(arguments) + "\\n")
with open(os.environ["FAKE_ENV_LOG"], "a", encoding="utf-8") as log:
    value = os.environ.get("CARGO_NET_OFFLINE", "unset")
    log.write(f"CARGO_NET_OFFLINE={value}\\n")

mode = "listing"
package = ""
index = 0
while index < len(arguments):
    argument = arguments[index]
    if argument == "--version":
        mode = "version"
    elif argument == "diff":
        mode = "diff"
    elif argument == "-p" and index + 1 < len(arguments):
        index += 1
        package = arguments[index]
    index += 1

listing = pathlib.Path(os.environ["FAKE_LISTING_FILE"])
candidate = listing.with_name(f"{listing.name}.{package}")
if package and candidate.is_file():
    listing = candidate

if mode == "version":
    sys.stdout.write(os.environ.get("FAKE_VERSION_OUTPUT", "cargo-public-api 0.53.0"))
    sys.stdout.write("\\n")
    sys.exit(int(os.environ.get("FAKE_VERSION_STATUS", "0")))
if mode == "diff":
    sys.stdout.write(pathlib.Path(os.environ["FAKE_DIFF_FILE"]).read_text("utf-8"))
    sys.stderr.write(os.environ.get("FAKE_DIFF_STDERR", ""))
    sys.exit(int(os.environ.get("FAKE_DIFF_STATUS", "0")))
sys.stdout.write(listing.read_text("utf-8"))
sys.stderr.write(os.environ.get("FAKE_LISTING_STDERR", ""))
sys.exit(int(os.environ.get("FAKE_LISTING_STATUS", "0")))
"""


def posix_launcher(executable: str, program_path: Path) -> str:
    """Return an `sh` launcher that runs *program_path* without re-parsing it.

    Both paths are single-quoted, so a directory or interpreter whose name
    contains a space, ``$``, a backtick, or a quote reaches the program and
    the interpreter literally rather than being expanded by the shell.

    Parameters
    ----------
    executable : str
        The interpreter command quoted for the POSIX shell.
    program_path : Path
        The Python program the launcher runs.

    Returns
    -------
    str
        The complete `sh` launcher script.
    """
    return (
        "#!/bin/sh\n"
        f'exec {shlex.quote(executable)} {shlex.quote(str(program_path))} "$@"\n'
    )


def windows_launcher(executable: str, program_path: Path) -> str:
    """Return a `.cmd` launcher that runs *program_path* literally.

    `%` is expanded by `cmd.exe` even inside double quotes, so each literal
    percent sign is doubled. Quotes cannot occur in a Windows path, and the
    remaining literal path is enclosed in double quotes so spaces and
    metacharacters stay part of the argument. ``%*`` still forwards the
    caller's arguments unchanged.

    Parameters
    ----------
    executable : str
        The interpreter path, with literal ``%`` characters doubled.
    program_path : Path
        The program path, with literal ``%`` characters doubled.

    Returns
    -------
    str
        The complete `.cmd` batch file text.
    """
    escaped_executable = executable.replace("%", "%%")
    escaped_program = str(program_path).replace("%", "%%")
    return f'@echo off\r\n"{escaped_executable}" "{escaped_program}" %*\r\n'


def write_cargo_stand_in(directory: Path, program: str) -> Path:
    """
    Write a portable `cargo` stand-in that runs *program*.

    The launcher differs by platform only in how a program is started: a
    ``.cmd`` file invokes this interpreter on Windows, an executable ``sh``
    script elsewhere. Both pass their arguments through unchanged, so the
    stand-in behaves the same wherever the suite runs.

    Parameters
    ----------
    directory : Path
        The directory to write the program and its launcher into.
    program : str
        The Python source the launcher runs.

    Returns
    -------
    Path
        The launcher, suitable for the gate's ``--cargo``.
    """
    program_path = directory / "cargo-stand-in.py"
    program_path.write_text(program, encoding="utf-8")
    if os.name == "nt":
        launcher = directory / "cargo.cmd"
        launcher.write_text(
            windows_launcher(sys.executable, program_path),
            encoding="utf-8",
        )
        return launcher
    launcher = directory / "cargo"
    launcher.write_text(
        posix_launcher(sys.executable, program_path),
        encoding="utf-8",
    )
    launcher.chmod(0o755)
    return launcher


def stand_in_settings(
    staged: Gate,
    *,
    environment: cabc.Mapping[str, str] | None = None,
) -> dict[str, str]:
    """
    Return the stand-in settings for *staged*, with any extras applied.

    Parameters
    ----------
    staged : Gate
        The gate whose listing and logs the stand-in should read and write.
    environment : collections.abc.Mapping[str, str] | None
        Extra settings, such as a stall or a pid file, to add.

    Returns
    -------
    dict[str, str]
        The complete settings mapping for the stand-in child.
    """
    settings = {
        "FAKE_CARGO_LOG": str(staged.cargo_log),
        "FAKE_ENV_LOG": str(staged.environment_log),
        "FAKE_LISTING_FILE": str(staged.listing),
        "FAKE_DIFF_FILE": str(staged.published),
    }
    if environment is not None:
        settings.update(environment)
    return settings


def run_gate_process(
    root: Path,
    *arguments: str,
    environment: cabc.Mapping[str, str] | None = None,
    timeout: float | None = None,
) -> subprocess.CompletedProcess[str]:
    """
    Run the real gate script against *root* as a child process.

    Parameters
    ----------
    root : Path
        Repository root to pass as ``--root``.
    *arguments : str
        Further arguments for the gate's own command line.
    environment : collections.abc.Mapping[str, str] | None
        Settings to add to the inherited environment.
    timeout : float | None, default=None
        Optional wall-clock bound for the gate process itself, so a gate
        that hangs fails the test instead of waiting indefinitely.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The finished gate process, with captured text streams.
    """
    child = os.environ.copy()
    child.pop("CARGO_NET_OFFLINE", None)
    if environment is not None:
        child.update(environment)
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the argv is this test's own command.
        [sys.executable, str(GATE_SCRIPT), "--root", str(root), *arguments],
        cwd=REPOSITORY_ROOT,
        env=child,
        text=True,
        capture_output=True,
        check=False,
        timeout=timeout,
    )


def wait_until_gone(pid: int, *, timeout: float = 5.0) -> bool:
    """
    Return whether *pid* stops being alive within *timeout* seconds.

    Parameters
    ----------
    pid : int
        The process id recorded by a stand-in before it stalled.
    timeout : float, default=5.0
        How long to keep asking whether the process still exists.

    Returns
    -------
    bool
        True once the process is gone, False if it outlived the wait.
    """
    deadline = time.monotonic() + timeout
    while process_alive(pid):
        if time.monotonic() >= deadline:
            return False
        time.sleep(0.01)
    return True


def kill_leftover(*leader_files: Path) -> None:
    """
    Kill the session leaders recorded in *leader_files*, with their groups.

    Meant for a case's cleanup, so a failing assertion does not leave a sleeping
    stand-in behind. On POSIX each recorded process must be the leader of its
    own session (the gate starts its children that way), so its group is
    signalled and any descendant goes with it; signalling a non-leader's group
    id could reach an unrelated group. On Windows only the direct process is
    ended.

    Parameters
    ----------
    *leader_files : Path
        Files a session leader wrote its process id into. Missing or empty
        files are ignored, because a case may fail before the child starts.
    """
    for pid_file in leader_files:
        try:
            pid = int(pid_file.read_text(encoding="utf-8"))
        except OSError, ValueError:
            continue
        if os.name == "posix":
            with contextlib.suppress(OSError):
                os.killpg(pid, signal.SIGKILL)
        elif process_alive(pid):
            with contextlib.suppress(OSError):
                os.kill(pid, signal.SIGTERM)


def kill_process(pid_file: Path) -> None:
    """
    Kill the single process recorded in *pid_file*, without its group.

    This is safe for a descendant that is not a session leader, on any
    platform. Missing or empty files are ignored.

    Parameters
    ----------
    pid_file : Path
        File a process wrote its process id into.
    """
    try:
        pid = int(pid_file.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return
    if process_alive(pid):
        with contextlib.suppress(OSError):
            os.kill(pid, signal.SIGTERM)
