"""Contract for the release guide's handoff to the guarded publisher.

``docs/releasing-crates.md`` is the operator entry point for publishing. Its
publish step must call the guarded ``make release-publish`` target rather than
a raw ``lading publish --live`` command, and must run qualification before
upload. The Makefile target must invoke the release-train ``publish``
subcommand after the packaging/inspection prerequisite, and the qualification,
admission and registry-verification targets must be present so the guide's
other steps resolve.

Run via ``make test-workflow-contracts``.
"""

import re

from workflow_support import repository_file

GUIDE = "docs/releasing-crates.md"
MAKEFILE = "Makefile"

#: A raw live publish bypasses qualification and admission.
RAW_LIVE = re.compile(r"lading\s+publish\s+[^\n]*--live")


def test_the_guide_uses_the_guarded_release_target() -> None:
    """The guide hands publication to ``make release-publish``, not raw lading."""
    guide = repository_file(GUIDE)

    assert not RAW_LIVE.search(guide), (
        "docs/releasing-crates.md must not tell operators to run "
        "`lading publish --live` directly"
    )
    assert "make release-publish" in guide, (
        "the guide must hand publication to `make release-publish`"
    )
    assert "make release-qualify" in guide, (
        "the guide must run qualification before publication"
    )


def test_qualification_precedes_publish_in_the_guide() -> None:
    """The guide names qualification before the publish step."""
    guide = repository_file(GUIDE)
    qualify = guide.index("make release-qualify")
    publish = guide.index("make release-publish")
    assert qualify < publish, "qualification must be documented before publication"


def test_makefile_release_targets_exist() -> None:
    """Every guarded release target the guide names is a Makefile target."""
    makefile = repository_file(MAKEFILE)
    for target in (
        "release-qualify:",
        "release-admit:",
        "release-publish:",
        "release-qualify-registry:",
    ):
        assert target in makefile, f"Makefile must define {target!r}"


def test_release_publish_invokes_the_guarded_publish_subcommand() -> None:
    """``make release-publish`` calls the release train's ``publish`` command."""
    makefile = repository_file(MAKEFILE)
    body = _target_body(makefile, "release-publish")
    assert "$(RELEASE_TRAIN) publish" in body, (
        f"release-publish must call the guarded publisher, got: {body!r}"
    )
    assert "--live" not in body, "the guarded target must not call lading --live"
    assert "RELEASE_TRAIN := scripts/rc_release_train.py" in makefile, (
        "the Makefile must bind the guarded release train script"
    )


def test_release_qualify_runs_before_any_upload_target_depends_on_it() -> None:
    """Qualification's own recipe runs the ``qualify`` subcommand."""
    body = _target_body(repository_file(MAKEFILE), "release-qualify")
    assert "$(RELEASE_TRAIN) qualify" in body, body
    assert "--graph-only" not in body, (
        "the qualifying target must run the full matrix, not a graph-only rehearsal"
    )


def test_admit_and_publish_do_not_repackage() -> None:
    """Admission and upload are separate from packaging the candidate.

    Transitive prerequisites are checked, not only each recipe: a packaging
    step behind an intermediate target would repackage the candidate during
    admission or upload just as surely as a direct one.
    """
    makefile = repository_file(MAKEFILE)
    for target in ("release-admit", "release-publish"):
        body = _target_body(makefile, target)
        reachable = _reachable_targets(makefile, target)
        assert not any(
            step in {"stage-published-gpui-e2e", "publish-check"} for step in reachable
        ), f"{target} reaches a packaging prerequisite: {sorted(reachable)!r}"
        assert not any(
            "cargo package" in _target_body(makefile, step) for step in reachable
        ), f"{target} reaches a packaging recipe via {sorted(reachable)!r}"
        assert "cargo" not in body, f"{target} must not build or package: {body!r}"
    qualify_deps = _target_line(makefile, "release-qualify")
    assert "stage-published-gpui-e2e" not in qualify_deps, qualify_deps


def test_packaging_prerequisite_is_detected_through_an_intermediate_target() -> None:
    """A packaging step behind an indirect prerequisite is still detected."""
    makefile = (
        "release-publish: build-python\n"
        "\t@echo publish\n"
        "\n"
        "build-python: stage-published-gpui-e2e\n"
        "\t@echo build\n"
        "\n"
        "stage-published-gpui-e2e:\n"
        "\t@echo cargo package\n"
    )

    reachable = _reachable_targets(makefile, "release-publish")

    assert "stage-published-gpui-e2e" in reachable, reachable
    assert "build-python" in reachable, reachable


def test_release_scratch_is_outside_the_checkout() -> None:
    """Consumer workspaces live outside the checkout to avoid its Cargo config."""
    makefile = repository_file(MAKEFILE)
    line = next(
        line for line in makefile.splitlines() if line.startswith("RELEASE_SCRATCH_DIR")
    )
    assert "target/release-qualification" not in line, line
    assert "XDG_CACHE_HOME" in line or "HOME" in line, line


def test_publish_check_is_preserved() -> None:
    """The existing lading dry run target remains in place."""
    body = _target_body(repository_file(MAKEFILE), "publish-check")
    assert (
        "lading publish --workspace-root . --allow-unpublished-workspace-deps" in body
    ), body


def _target_line(makefile: str, target: str) -> str:
    """Return the dependency line of *target* from *makefile* text."""
    for line in makefile.splitlines():
        if line.startswith(f"{target}:"):
            return line
    message = f"Makefile has no {target!r} target"
    raise AssertionError(message)


def _target_prerequisites(makefile: str) -> dict[str, list[str]]:
    """Return each Make target's prerequisite names in declaration order."""
    prerequisites: dict[str, list[str]] = {}
    for line in makefile.splitlines():
        spec = _dependency_line(line)
        if spec is None:
            continue
        name, deps = spec
        prerequisites.setdefault(name, []).extend(deps)
    return prerequisites


def _dependency_line(line: str) -> tuple[str, list[str]] | None:
    """Return ``(target, prerequisites)`` for a target line, else ``None``."""
    if line.startswith("\t") or ":" not in line:
        return None
    name, _, rest = line.partition(":")
    if name.startswith(".") or "=" in name:
        return None
    return name, rest.split("#", 1)[0].split()


def _reachable_targets(makefile: str, start: str) -> set[str]:
    """Return every target reachable through prerequisite lists from *start*."""
    prerequisites = _target_prerequisites(makefile)
    seen: set[str] = set()
    pending = list(prerequisites.get(start, []))
    while pending:
        target = pending.pop()
        if target in seen or target not in prerequisites:
            continue
        seen.add(target)
        pending.extend(prerequisites[target])
    return seen


def _target_body(makefile: str, target: str) -> str:
    """Return the recipe lines of *target* from *makefile* text."""
    lines = makefile.splitlines()
    start = next(
        (i for i, line in enumerate(lines) if line.startswith(f"{target}:")),
        None,
    )
    assert start is not None, f"Makefile has no {target!r} target"
    body: list[str] = [lines[start]]
    for line in lines[start + 1 :]:
        if line and not line.startswith("\t"):
            break
        body.append(line)
    return "\n".join(body)
