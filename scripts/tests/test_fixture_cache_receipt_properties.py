"""Property tests for the fixture-cache receipt boundary and matching.

Two invariants are easy to break with hand-written examples: loading any JSON
document must either return a receipt or raise ``ReceiptError`` (never another
exception), and a receipt must be reusable exactly when every field the command
compares matches. Hypothesis drives both over generated documents, multi-field
mutations, and manifest-set changes.
"""

import contextlib
import dataclasses
import json
import tempfile
import typing as typ
from pathlib import Path

from fixture_cache_receipt import (
    RECEIPT_SCHEMA_VERSION,
    CacheEnvironment,
    CacheReceipt,
    ManifestDigest,
    manifest_receipt_mismatch,
    receipt_mismatch,
)
from fixture_cache_receipt_io import ReceiptError, load_receipt, write_receipt

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc
from hypothesis import assume, given
from hypothesis import strategies as st

_JSON = st.recursive(
    st.none()
    | st.booleans()
    | st.integers()
    | st.floats(allow_nan=False, allow_infinity=False)
    | st.text(),
    lambda children: st.lists(children) | st.dictionaries(st.text(), children),
    max_leaves=10,
)
_HEX = st.text(alphabet="0123456789abcdef", min_size=64, max_size=64)
_RELATIVE = st.from_regex(r"[A-Za-z0-9_.-]{1,20}", fullmatch=True)
_MANIFEST = st.builds(
    ManifestDigest,
    manifest=_RELATIVE.map(lambda name: f"fixtures/{name}/Cargo.toml"),
    manifest_sha256=_HEX,
    lockfile=_RELATIVE.map(lambda name: f"fixtures/{name}/Cargo.lock"),
    lockfile_sha256=_HEX,
)
_RECEIPT = st.builds(
    CacheReceipt,
    schema_version=st.just(RECEIPT_SCHEMA_VERSION),
    invocation_token=st.text(min_size=1, max_size=20),
    cargo_home=_RELATIVE.map(lambda name: str(Path(name) / "cache")),
    workspace_sha256=_HEX,
    config_sha256=_HEX,
    manifests=st.lists(
        _MANIFEST, max_size=3, unique_by=lambda entry: entry.manifest
    ).map(tuple),
)


def environment_for(receipt: CacheReceipt) -> CacheEnvironment:
    """Return the environment that exactly matches *receipt*."""
    return CacheEnvironment(
        cargo_home=Path(receipt.cargo_home),
        invocation_token=receipt.invocation_token,
        workspace_sha256=receipt.workspace_sha256,
        config_sha256=receipt.config_sha256,
    )


@given(_JSON)
def test_load_receipt_raises_only_receipt_errors(value: object) -> None:
    """Any JSON document is a receipt or a receipt-shaped error."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "receipt.json"
        path.write_text(json.dumps(value), encoding="utf-8")

        with contextlib.suppress(ReceiptError):
            load_receipt(path)


@given(_RECEIPT)
def test_write_receipt_round_trips_generated_evidence(receipt: CacheReceipt) -> None:
    """Every generated valid receipt survives the atomic write boundary."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "receipt.json"

        write_receipt(receipt, path)

        assert load_receipt(path) == receipt, (
            "a written receipt must load back as the same evidence"
        )


@given(_RECEIPT)
def test_an_unchanged_receipt_is_reusable(recorded: CacheReceipt) -> None:
    """A receipt is always reusable for itself."""
    assert receipt_mismatch(recorded, recorded) is None, (
        "identical evidence must be accepted"
    )


def different_from(current: str) -> cabc.Callable[[str], bool]:
    """Return a predicate accepting values other than *current*."""

    def is_different(candidate: str) -> bool:
        """Return whether *candidate* differs from the bound value."""
        return candidate != current

    return is_different


_GLOBAL_FIELDS = st.sampled_from([
    "invocation_token",
    "cargo_home",
    "workspace_sha256",
    "config_sha256",
])


@st.composite
def mutated_receipt(draw: st.DrawFn) -> tuple[CacheReceipt, CacheReceipt]:
    """Draw a receipt and a copy with any non-empty subset of fields changed."""
    recorded = draw(_RECEIPT)
    fields = draw(st.lists(_GLOBAL_FIELDS, min_size=1, max_size=4, unique=True))
    changed = recorded
    for field in fields:
        if field == "cargo_home":
            other = draw(
                _RELATIVE.map(lambda name: str(Path(name) / "other")).filter(
                    different_from(changed.cargo_home)
                )
            )
            changed = dataclasses.replace(changed, cargo_home=other)
        else:
            original = getattr(changed, field)
            value = draw(
                st.text(min_size=1, max_size=20).filter(different_from(original))
            )
            changed = dataclasses.replace(changed, **{field: value})
    return recorded, changed


@given(mutated_receipt())
def test_any_changed_global_field_invalidates_the_receipt(
    case: tuple[CacheReceipt, CacheReceipt],
) -> None:
    """Reuse is refused when any global evidence field differs."""
    recorded, changed = case

    assert receipt_mismatch(recorded, changed) is not None, (
        "a changed global field must invalidate the receipt"
    )


@given(_RECEIPT, _MANIFEST)
def test_a_new_manifest_invalidates_the_receipt(
    recorded: CacheReceipt, extra: ManifestDigest
) -> None:
    """A manifest set that gained an entry is not the validated set."""
    assume(extra.manifest not in {entry.manifest for entry in recorded.manifests})
    changed = dataclasses.replace(recorded, manifests=(*recorded.manifests, extra))

    assert receipt_mismatch(recorded, changed) is not None, (
        "an added manifest must invalidate the receipt"
    )


@given(_RECEIPT)
def test_a_matching_environment_and_entry_are_accepted(
    recorded: CacheReceipt,
) -> None:
    """One command accepts its own manifest on matching global evidence."""
    assume(bool(recorded.manifests))
    wanted = recorded.manifests[0]

    reason = manifest_receipt_mismatch(recorded, environment_for(recorded), wanted)

    assert reason is None, "matching global evidence and entry must be reusable"


@st.composite
def changed_global_case(
    draw: st.DrawFn,
) -> tuple[CacheReceipt, CacheEnvironment, ManifestDigest]:
    """Draw a receipt with a non-empty subset of global fields changed."""
    recorded = draw(_RECEIPT)
    assume(bool(recorded.manifests))
    fields = draw(st.lists(_GLOBAL_FIELDS, min_size=1, max_size=4, unique=True))
    environment = environment_for(recorded)
    for field in fields:
        if field == "cargo_home":
            other = draw(
                _RELATIVE.map(lambda name: str(Path(name) / "other")).filter(
                    different_from(str(environment.cargo_home))
                )
            )
            environment = dataclasses.replace(environment, cargo_home=Path(other))
        else:
            original = getattr(recorded, field)
            changed = draw(
                st.text(min_size=1, max_size=20).filter(different_from(original))
            )
            environment = dataclasses.replace(environment, **{field: changed})
    return recorded, environment, recorded.manifests[0]


@given(changed_global_case())
def test_a_changed_global_field_rejects_reuse(
    case: tuple[CacheReceipt, CacheEnvironment, ManifestDigest],
) -> None:
    """Per-command reuse is refused when global evidence differs."""
    recorded, environment, wanted = case

    assert manifest_receipt_mismatch(recorded, environment, wanted) is not None, (
        "a changed global field must reject this command's reuse"
    )


@st.composite
def changed_entry_case(
    draw: st.DrawFn,
) -> tuple[CacheReceipt, CacheEnvironment, ManifestDigest]:
    """Draw a receipt whose own manifest entry has changed."""
    recorded = draw(_RECEIPT)
    assume(bool(recorded.manifests))
    entry = recorded.manifests[0]
    kind = draw(st.sampled_from(["manifest_sha256", "lockfile", "lockfile_sha256"]))
    if kind == "lockfile":
        changed = dataclasses.replace(entry, lockfile=entry.lockfile + "-other")
    else:
        original = getattr(entry, kind)
        changed = dataclasses.replace(
            entry,
            **{kind: draw(_HEX.filter(lambda value: value != original))},
        )
    return recorded, environment_for(recorded), changed


@given(changed_entry_case())
def test_a_changed_entry_rejects_reuse(
    case: tuple[CacheReceipt, CacheEnvironment, ManifestDigest],
) -> None:
    """A changed digest or lockfile path is that manifest's own failure."""
    recorded, environment, wanted = case

    assert manifest_receipt_mismatch(recorded, environment, wanted) is not None, (
        "a changed manifest entry must reject reuse"
    )


@given(_RECEIPT, _MANIFEST)
def test_another_manifests_change_does_not_affect_this_entry(
    recorded: CacheReceipt, other: ManifestDigest
) -> None:
    """A command is responsible only for its own manifest's entry."""
    assume(bool(recorded.manifests))
    wanted = recorded.manifests[0]
    others = tuple(
        entry for entry in recorded.manifests if entry.manifest != wanted.manifest
    )
    changed = dataclasses.replace(recorded, manifests=(wanted, *others, other))

    reason = manifest_receipt_mismatch(changed, environment_for(recorded), wanted)

    assert reason is None, "another manifest's entry must not invalidate this command"
