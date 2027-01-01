"""Build minimal Verus proof trees for registry and runner tests."""

import json
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

PRODUCTION_LIB = "mod kernel;\n"
PRODUCTION_SOURCE = """\
verus! {
pub struct HarnessAccess { pub index: usize }
pub struct BorrowConflict { pub first: usize }
}
#[cfg(not(verus_keep_ghost))]
pub struct HarnessAccess { pub index: usize }
#[cfg(not(verus_keep_ghost))]
pub struct BorrowConflict { pub first: usize }
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(result => ensures crate::spec::kernel_contract(requests@, result))
)]
#[must_use]
pub fn first_harness_conflict(requests: &[u8]) -> bool {
    let _ = requests;
    true
}
"""
PROOF_MAIN = """\
#[path = "../../crates/demo/src/kernel.rs"]
mod kernel;
mod spec;
mod witnesses;

fn main() {}
"""
PROOF_SPEC = """\
pub open spec fn kernel_contract(requests: Seq<u8>, result: bool) -> bool {
    requests.len() >= 0 && result
}
"""
PROOF_WITNESSES = """\
use crate::spec::kernel_contract;

proof fn witness() {
    assert(kernel_contract(Seq::empty(), true));
}
"""
CONTROL_ENTRY = """\
#[path = "n0_probe.rs"]
mod n0_probe;

fn main() {}
"""
CONTROL_PROBE = "proof fn probe() {\n    assert(false);\n}\n"


def write_file(root: Path, relative: str, content: str) -> Path:
    """Write one repository file, creating its parents."""
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    return path


def minimal_registry(root: Path, *, root_id: str = "demo") -> dict[str, object]:
    """Write a minimal linked proof tree and return its registry document."""
    write_file(root, "crates/demo/src/lib.rs", PRODUCTION_LIB)
    write_file(root, "crates/demo/src/kernel.rs", PRODUCTION_SOURCE)
    write_file(root, f"verus/{root_id}/main.rs", PROOF_MAIN)
    write_file(root, f"verus/{root_id}/spec.rs", PROOF_SPEC)
    write_file(root, f"verus/{root_id}/witnesses.rs", PROOF_WITNESSES)
    entry = f"verus/{root_id}/negative/main_n0.rs"
    probe = f"verus/{root_id}/negative/n0_probe.rs"
    write_file(root, entry, CONTROL_ENTRY)
    write_file(root, probe, CONTROL_PROBE)
    return {
        "schema_version": 1,
        "shared_trigger_paths": ["verus/**"],
        "roots": [
            {
                "id": root_id,
                "module_entry": "crates/demo/src/lib.rs",
                "production_sources": ["crates/demo/src/kernel.rs"],
                "proof_root": f"verus/{root_id}/main.rs",
                "bridge_check": "harness_borrow",
                "witness_symbols": ["kernel_contract"],
                "proof_inputs": [
                    f"verus/{root_id}/main.rs",
                    f"verus/{root_id}/spec.rs",
                    f"verus/{root_id}/witnesses.rs",
                ],
                "controls": [
                    {
                        "id": "N0",
                        "entry": entry,
                        "region": f"{probe}:1-2",
                    }
                ],
            }
        ],
    }


def write_registry(root: Path, document: cabc.Mapping[str, object]) -> Path:
    """Write a registry document beneath *root* and return its path."""
    path = root / "tools/verus/roots.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    return path


def first_root(document: dict[str, object]) -> dict[str, object]:
    """Return the first mutable root entry from a registry document."""
    roots = document["roots"]
    if not isinstance(roots, list) or not isinstance(roots[0], dict):
        msg = "fixture registry has no root object"
        raise TypeError(msg)
    return roots[0]
