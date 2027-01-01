"""Validation coverage for the authoritative Verus proof registry."""

import typing as typ
from pathlib import Path

import pytest
from verus_proof_fixtures import first_root, minimal_registry, write_registry
from verus_proof_registry import RegistryError, load_registry

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPO_ROOT = Path(__file__).resolve().parents[2]
EXPECTED_CONTROL_IDS = "N0 N1 N2 N3 N4 N5 S0 S1 S2 S3 S4"


def _mutate(
    tmp_path: Path,
    mutate: cabc.Callable[[Path, dict[str, object]], None] | None,
) -> None:
    """Write the minimal tree, apply a mutation, and write the registry."""
    document = minimal_registry(tmp_path)
    if mutate is not None:
        mutate(tmp_path, document)
    write_registry(tmp_path, document)


def _duplicate_proof_input(_root: Path, document: dict[str, object]) -> None:
    """Append an existing proof input to duplicate it."""
    inputs = first_root(document)["proof_inputs"]
    assert isinstance(inputs, list), inputs
    inputs.append("verus/demo/spec.rs")


def _duplicate_shared_trigger(_root: Path, document: dict[str, object]) -> None:
    """Append an existing shared trigger to duplicate it."""
    triggers = document["shared_trigger_paths"]
    assert isinstance(triggers, list), triggers
    triggers.append("verus/**")


def _duplicate_root(_root: Path, document: dict[str, object]) -> None:
    """Append a copy of the first root to duplicate its identifier."""
    roots = document["roots"]
    assert isinstance(roots, list), roots
    roots.append(dict(first_root(document)))


def _duplicate_proof_root_path(_root: Path, document: dict[str, object]) -> None:
    """Append a second root reusing the first root's proof path."""
    roots = document["roots"]
    assert isinstance(roots, list), roots
    roots.append({
        **first_root(document),
        "id": "other",
        "proof_root": "verus/demo/main.rs",
    })


def test_repository_registry_loads_every_root_and_control() -> None:
    """The checked-in registry covers both proof roots and all eleven controls."""
    registry = load_registry(REPO_ROOT)
    assert registry.proof_roots == (
        "verus/harness_borrow/main.rs",
        "verus/step_resolution/main.rs",
    ), registry.proof_roots
    controls = " ".join(control.id for _, control in registry.controls)
    assert controls == EXPECTED_CONTROL_IDS, controls
    triggers = registry.trigger_paths()
    assert "scripts/verus_bridge_common.py" in triggers, triggers
    assert (
        "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
        in triggers
    ), triggers
    n5 = next(control for _, control in registry.controls if control.id == "N5")
    assert n5.region_path == "verus/harness_borrow/model_lemmas.rs", n5.region_path
    assert "negative/../model_lemmas.rs" in n5.region, n5.region


def test_minimal_registry_loads(tmp_path: Path) -> None:
    """The minimal linked fixture is accepted."""
    _mutate(tmp_path, None)
    registry = load_registry(tmp_path)
    assert registry.proof_roots == ("verus/demo/main.rs",), registry.proof_roots


def test_missing_registry_is_refused(tmp_path: Path) -> None:
    """A repository without the registry cannot run any proof gate."""
    with pytest.raises(RegistryError, match="does not exist"):
        load_registry(tmp_path)


@pytest.mark.parametrize(
    ("content", "match"),
    [
        ("{", "unreadable"),
        ("[]", "JSON object"),
        ('{"schema_version": 2}', "schema_version"),
    ],
)
def test_malformed_registry_is_refused(
    tmp_path: Path, content: str, match: str
) -> None:
    """Malformed, non-object, and wrong-schema documents are refused."""
    path = tmp_path / "tools/verus/roots.json"
    path.parent.mkdir(parents=True)
    path.write_text(content, encoding="utf-8")
    with pytest.raises(RegistryError, match=match):
        load_registry(tmp_path)


def test_missing_proof_root_file_is_refused(tmp_path: Path) -> None:
    """A registered proof root must exist before a tool is invoked."""
    document = minimal_registry(tmp_path)
    (tmp_path / "verus/demo/main.rs").unlink()
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="does not exist"):
        load_registry(tmp_path)


def test_missing_control_entry_is_refused(tmp_path: Path) -> None:
    """A missing negative control cannot silently pass as a negative check."""
    document = minimal_registry(tmp_path)
    (tmp_path / "verus/demo/negative/main_n0.rs").unlink()
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="control N0 entry does not exist"):
        load_registry(tmp_path)


def test_missing_witness_symbols_is_refused(tmp_path: Path) -> None:
    """A root must name the contract symbols its witness module asserts."""
    document = minimal_registry(tmp_path)
    first_root(document)["witness_symbols"] = []
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="at least one witness symbol"):
        load_registry(tmp_path)


def test_invalid_witness_symbol_is_refused(tmp_path: Path) -> None:
    """A non-identifier witness symbol is refused."""
    document = minimal_registry(tmp_path)
    first_root(document)["witness_symbols"] = ["not a symbol"]
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="Rust identifier"):
        load_registry(tmp_path)


def test_unknown_bridge_check_is_refused(tmp_path: Path) -> None:
    """A root must select a registered bridge-check implementation."""
    document = minimal_registry(tmp_path)
    first_root(document)["bridge_check"] = "missing_handler"
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="unknown bridge check"):
        load_registry(tmp_path)


@pytest.mark.parametrize(
    "field",
    ["production_sources", "proof_inputs", "controls"],
)
def test_empty_required_root_list_is_refused(tmp_path: Path, field: str) -> None:
    """Production sources, proof inputs, and controls cannot be empty."""
    document = minimal_registry(tmp_path)
    first_root(document)[field] = []
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError):
        load_registry(tmp_path)


@pytest.mark.parametrize(
    ("mutate", "match"),
    [
        (_duplicate_proof_input, "duplicate proof input"),
        (_duplicate_shared_trigger, "duplicate shared trigger path"),
        (_duplicate_root, "duplicate root id"),
        (_duplicate_proof_root_path, "duplicate proof root|escapes|must be"),
    ],
)
def test_duplicate_registry_entries_are_refused(
    tmp_path: Path,
    mutate: cabc.Callable[[Path, dict[str, object]], None],
    match: str,
) -> None:
    """Duplicated identifiers, roots, inputs, and triggers are refused."""
    _mutate(tmp_path, mutate)
    with pytest.raises(RegistryError, match=match):
        load_registry(tmp_path)


def test_duplicate_control_id_is_refused(tmp_path: Path) -> None:
    """A control id is globally unique."""
    document = minimal_registry(tmp_path)
    root = first_root(document)
    controls = root["controls"]
    assert isinstance(controls, list), controls
    controls.append({
        "id": "N0",
        "entry": "verus/demo/negative/main_n0.rs",
        "region": "verus/demo/negative/n0_probe.rs:1-2",
    })
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="duplicate control id"):
        load_registry(tmp_path)


def test_unregistered_proof_file_is_refused(tmp_path: Path) -> None:
    """Every positive proof file under a root tree must be registered."""
    _mutate(tmp_path, None)
    (tmp_path / "verus/demo/lemmas.rs").write_text(
        "proof fn extra() {}\n", encoding="utf-8"
    )
    with pytest.raises(RegistryError, match="unregistered proof input file"):
        load_registry(tmp_path)


def test_unregistered_negative_entry_is_refused(tmp_path: Path) -> None:
    """Every negative main_*.rs file must be registered as a control."""
    _mutate(tmp_path, None)
    (tmp_path / "verus/demo/negative/main_n9.rs").write_text(
        "fn main() {}\n", encoding="utf-8"
    )
    with pytest.raises(RegistryError, match="unregistered negative control entry"):
        load_registry(tmp_path)


@pytest.mark.parametrize(
    ("entry", "region", "match"),
    [
        (
            "verus/other/negative/main_n0.rs",
            "verus/other/negative/n0_probe.rs:1-2",
            "must match verus/demo/negative/main_",
        ),
        (
            "verus/demo/negative/main_n0.rs",
            "verus/other/negative/n0_probe.rs:1-2",
            "outside verus/demo/",
        ),
        (
            "verus/demo/negative/main_n0.rs",
            "verus/demo/negative/n0_probe.rs:1-99",
            "exceeds",
        ),
        (
            "verus/demo/negative/main_n0.rs",
            "verus/demo/negative/n0_probe.rs:2-1",
            "invalid line range",
        ),
        (
            "verus/demo/negative/main_n0.rs",
            "not-a-region",
            "must be path",
        ),
    ],
)
def test_misrouted_control_is_refused(
    tmp_path: Path, entry: str, region: str, match: str
) -> None:
    """Misrouted entries and regions outside the owning kernel are refused."""
    document = minimal_registry(tmp_path)
    other = tmp_path / "verus/other/negative"
    other.mkdir(parents=True)
    (other / "main_n0.rs").write_text("fn main() {}\n", encoding="utf-8")
    (other / "n0_probe.rs").write_text("proof fn probe() {}\n", encoding="utf-8")
    controls = first_root(document)["controls"]
    assert isinstance(controls, list), controls
    control = controls[0]
    assert isinstance(control, dict), control
    control["entry"] = entry
    control["region"] = region
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match=match):
        load_registry(tmp_path)


def test_proof_input_outside_root_tree_is_refused(tmp_path: Path) -> None:
    """A proof input must sit inside its own proof tree."""
    document = minimal_registry(tmp_path)
    outside = tmp_path / "verus/other/leak.rs"
    outside.parent.mkdir(parents=True)
    outside.write_text("proof fn leak() {}\n", encoding="utf-8")
    inputs = first_root(document)["proof_inputs"]
    assert isinstance(inputs, list), inputs
    inputs.append("verus/other/leak.rs")
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="outside its proof tree"):
        load_registry(tmp_path)


def test_escaped_proof_input_is_refused(tmp_path: Path) -> None:
    """A proof input escaping through .. cannot pass as inside its tree."""
    document = minimal_registry(tmp_path)
    shared = tmp_path / "shared.rs"
    shared.write_text("proof fn shared() {}\n", encoding="utf-8")
    inputs = first_root(document)["proof_inputs"]
    assert isinstance(inputs, list), inputs
    inputs.append("verus/demo/../../shared.rs")
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="outside its proof tree"):
        load_registry(tmp_path)


def test_negative_tree_proof_input_is_refused(tmp_path: Path) -> None:
    """A positive proof input may not live in its negative-control tree."""
    document = minimal_registry(tmp_path)
    leak = tmp_path / "verus/demo/negative/leak.rs"
    leak.write_text("proof fn leak() {}\n", encoding="utf-8")
    inputs = first_root(document)["proof_inputs"]
    assert isinstance(inputs, list), inputs
    inputs.append("verus/demo/negative/leak.rs")
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match="negative control tree"):
        load_registry(tmp_path)


def test_invalid_trigger_pattern_is_refused(tmp_path: Path) -> None:
    """A trigger pattern must point at repository-relative existing paths."""
    document = minimal_registry(tmp_path)
    document["shared_trigger_paths"] = ["missing/**"]
    write_registry(tmp_path, document)
    with pytest.raises(RegistryError, match=r"matches nothing|does not exist"):
        load_registry(tmp_path)
