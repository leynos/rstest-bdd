"""A portable `cargo` stand-in for the public-API gate's process tests.

The gate's tests split in two. Most drive the script in process with the
subprocess seam replaced by a fake. The rest need a real child, and for those
this module writes a program that answers one `cargo public-api` invocation the
way the tool would, plus a launcher that starts it.

The launcher differs by platform only in how a program is started: a ``.cmd``
file on Windows and an executable ``sh`` script elsewhere. Both pass their
arguments through unchanged, so the same cases run everywhere. Keeping the
stand-in out of ``public_api_gate_support`` leaves that module inside the
repository's 400-line limit.
"""

import os
import sys
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

#: The program the launcher runs. It answers one `cargo public-api`
#: invocation from the `FAKE_*` settings, the way a real tool would, so the
#: gate exercises its own parsing, environment, and error handling unchanged.
FAKE_CARGO_PROGRAM = """\
import os
import pathlib
import sys
import time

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
            f'@echo off\r\n"{sys.executable}" "{program_path}" %*\r\n',
            encoding="utf-8",
        )
        return launcher
    launcher = directory / "cargo"
    launcher.write_text(
        f'#!/bin/sh\nexec "{sys.executable}" "{program_path}" "$@"\n',
        encoding="utf-8",
    )
    launcher.chmod(0o755)
    return launcher
