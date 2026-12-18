"""Detect workflow source builds with exact, reviewed exceptions.

The repository installs tools from checksum-verified or signed prebuilt
binaries. ``cargo-public-api`` publishes none, so its pinned ``--locked``
install is the single exception.

The check is deliberately conservative for a *test helper*: any workflow text
line whose executable content mentions ``cargo`` and ``install`` as adjacent
words is treated as a source build unless the whole line, with a recognized
environment prefix removed, equals the reviewed command. It does not parse
shell; it scans the decoded ``run`` text and the raw workflow text for the
adjacent-word pattern, so a wrapped ``bash -c 'cargo install x'``, an operator
glued to the words, and a quoted scalar are all caught, while a whole-line
comment is skipped and a literal ``#`` inside a word is not mistaken for a
comment. Over-approximating a policy check fails closed, which is the safe
direction.

An install assembled at shell run time from another variable (an `env:` key
used as `$TOOL` in `run`) is out of scope: the decoded text names `$TOOL`, not
the command, and resolving it would mean executing or interpolating arbitrary
YAML. Workflows here write the install literally, which this check covers. An
assignment to `CARGO_PUBLIC_API_VERSION` in a `run` script (including `+=`) or
a step-level `env:` entry, which would unpin the approved command, is itself
reported.
"""

import re

import yaml

# `cargo` then `install` as words on the same physical line, allowing any
# global options (including quoted values that contain `;`, `&`, or `|`) or a
# toolchain selector between them. Failing closed, a line that names both words
# in that order is treated as a source build unless it is the reviewed command.
# `binstall` and `--install-path` have no word boundary before `install`, so
# neither matches; a package argument that itself begins with `install`, such
# as `cargo binstall install-tool`, is deliberately over-matched rather than
# exempted by a narrower pattern.
_CARGO_INSTALL = re.compile(r"(?<![\w-])cargo\b.*?(?<![\w-])install\b")
_VERSION_VARIABLE = "CARGO_PUBLIC_API_VERSION"
# A run-level assignment or append assignment to the published-API tool pin
# would let the approved install command resolve a different version than the
# job-level pin.
_VERSION_OVERRIDE = re.compile(rf"\b{_VERSION_VARIABLE}\b\s*(?:\+?=|:=)")
# A leading `NAME=value` assignment is throw-away noise only when the value is
# a single plain word followed by whitespace. The value excludes shell control
# operators: in `VAR=0.54.0; cargo install ...` the `;` ends the assignment and
# starts a new command, so stripping it would hide which value the shell uses.
_ENV_PREFIX = re.compile(
    r"^(?:env\s+)?(?:[A-Za-z_][A-Za-z0-9_]*=[^\s;&|()<>`$'\"\\]*\s+)*"
)
_APPROVED_SUFFIX = (
    "cargo install cargo-public-api --version ${CARGO_PUBLIC_API_VERSION} --locked"
)

SOURCE_BUILD_EXCEPTIONS = (
    (
        (
            "cargo",
            "install",
            "cargo-public-api",
            "--version",
            "${CARGO_PUBLIC_API_VERSION}",
            "--locked",
        ),
        (
            "cargo-public-api publishes no release binaries; the pinned --locked "
            "install is its documented route"
        ),
    ),
)


def _decoded_workflow(text: str) -> dict[object, object] | None:
    """Return the decoded YAML mapping, or `None` when *text* is not a mapping."""
    try:
        document = yaml.safe_load(text)
    except yaml.YAMLError:
        return None
    return document if isinstance(document, dict) else None


def decoded_run_values(text: str) -> list[str]:
    """
    Return the `run` scalars of a workflow document as YAML decodes them.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        Every string `run` value in the document, in document order. A text
        that is not a YAML mapping (a bare command snippet) yields nothing.
    """
    document = _decoded_workflow(text)
    return [] if document is None else _run_values(document)


def _run_values(node: object) -> list[str]:
    """Collect string `run` values from a decoded YAML tree."""
    match node:
        case dict() as mapping:
            runs = [
                value
                for key, value in mapping.items()
                if key == "run" and isinstance(value, str)
            ]
            for value in mapping.values():
                runs.extend(_run_values(value))
            return runs
        case list() as sequence:
            runs = []
            for value in sequence:
                runs.extend(_run_values(value))
            return runs
        case _:
            return []


def _scripts(document: dict[object, object] | None, text: str) -> list[str]:
    """Return the shell scripts a decoded workflow or raw text could execute."""
    if document is not None:
        # A decoded workflow contributes its `run` values, even when it has
        # none; its YAML metadata is not shell text.
        return _run_values(document)
    # A bare snippet or unparsable text is scanned as raw shell text.
    return [text]


def _step_env_violations(document: dict[object, object] | None) -> list[str]:
    """Return step-level `env` assignments to the public-API version pin."""
    if document is None:
        return []
    jobs = document.get("jobs")
    if not isinstance(jobs, dict):
        return []
    violations: list[str] = []
    for job in jobs.values():
        if not isinstance(job, dict):
            continue
        violations.extend(_job_step_env_violations(job))
    return violations


def _job_step_env_violations(job: dict[object, object]) -> list[str]:
    """Return step `env` pin overrides for one decoded job mapping."""
    steps = job.get("steps")
    if not isinstance(steps, list):
        return []
    violations: list[str] = []
    for step in steps:
        if not isinstance(step, dict):
            continue
        environment = step.get("env")
        if isinstance(environment, dict) and _VERSION_VARIABLE in environment:
            value = environment[_VERSION_VARIABLE]
            rendered = " ".join(f"step env {_VERSION_VARIABLE}={value}".split())
            violations.append(rendered)
    return violations


def executable_lines(script: str) -> list[str]:
    """
    Return the executable lines of *script*, continuations joined.

    Parameters
    ----------
    script : str
        A shell script or workflow text.

    Returns
    -------
    list[str]
        Non-comment lines with backslash continuations joined.
    """
    lines: list[str] = []
    pending = ""
    for raw in script.splitlines():
        if not pending and raw.lstrip().startswith("#"):
            continue
        # A backslash-newline is removed by the shell before tokenization:
        # joining must not insert a space or discard the next line's leading
        # whitespace, or a token split across a continuation changes shape.
        text = raw if not pending else f"{pending}{raw}"
        pending = ""
        if text.endswith("\\"):
            pending = text[:-1]
            continue
        if text.strip():
            lines.append(text)
    if pending.strip():
        lines.append(pending)
    return lines


def _normalize(line: str) -> str:
    """Strip an env prefix, drop quote characters, and collapse whitespace."""
    without_env = _ENV_PREFIX.sub("", line.lstrip())
    return " ".join(without_env.replace('"', "").replace("'", "").split())


def is_exception(line: str) -> bool:
    """Return whether the whole of *line* is the reviewed install command.

    Parameters
    ----------
    line : str
        The executable line to compare with the reviewed exceptions.

    Returns
    -------
    bool
        Whether the normalized line equals a reviewed command.
    """
    normalized = _normalize(line)
    return any(
        normalized == " ".join(expected) for expected, _ in SOURCE_BUILD_EXCEPTIONS
    )


def _line_violation(line: str) -> str | None:
    """Return the violation *line* represents, or `None` when it is permitted.

    Parameters
    ----------
    line : str
        One executable line from a workflow script.

    Returns
    -------
    str | None
        The rendered violation, with whitespace collapsed, or `None`.
    """
    if _VERSION_OVERRIDE.search(line):
        return " ".join(line.split())
    if not _CARGO_INSTALL.search(line) or is_exception(line):
        return None
    return _normalize(line)


def _script_violations(
    document: dict[object, object] | None,
    text: str,
) -> list[str]:
    """Return line violations from every script the workflow could run."""
    return [
        rendered
        for script in _scripts(document, text)
        for line in executable_lines(script)
        if (rendered := _line_violation(line)) is not None
    ]


def _unique_violations(candidates: list[str]) -> list[str]:
    """Return *candidates* in order without duplicates."""
    return list(dict.fromkeys(candidates))


def source_build_violations(text: str) -> list[str]:
    """
    Return source-build commands and version overrides not exempted here.

    Parameters
    ----------
    text : str
        A workflow file's text.

    Returns
    -------
    list[str]
        One entry per executable line that names ``cargo install`` outside the
        reviewed exception or assigns ``CARGO_PUBLIC_API_VERSION``, and one per
        step-level ``env`` entry assigning that variable, with whitespace
        collapsed.
    """
    document = _decoded_workflow(text)
    return _unique_violations([
        *_script_violations(document, text),
        *_step_env_violations(document),
    ])
