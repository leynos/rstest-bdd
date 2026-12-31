"""Discovery tests for workspace library crates outside `crates/`.

Workspace members live under both `crates/` and `examples/`. These tests pin
that a function at an example crate's `lib.rs` belongs to the checked public
surface, including when the crate root re-exports it from a nested module.
"""

import typing as typ

from doc_examples_resolution import public_api_functions
from doc_examples_test_support import write_tree

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_example_crate_root_function_is_discovered(tmp_path: Path) -> None:
    """A `pub fn` defined in an example crate's `lib.rs` is part of the surface."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub struct Demo;\n",
            "examples/demo-app/src/lib.rs": "pub fn run_demo() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.name for item in items] == ["run_demo"], (
        f"the example crate root was not discovered: {[item.name for item in items]}"
    )


def test_nested_module_in_an_example_crate_resolves_its_crate_root(
    tmp_path: Path,
) -> None:
    """A `crate::` re-export inside an example crate resolves to its own root."""
    write_tree(
        tmp_path,
        {
            "examples/app/src/lib.rs": "pub mod api;\npub use api::inner::item;\n",
            "examples/app/src/api.rs": "pub mod inner;\n",
            "examples/app/src/api/inner.rs": "pub use crate::implementation::item;\n",
            "examples/app/src/implementation.rs": "/// Docs.\npub fn item() {}\n",
        },
    )

    items = public_api_functions(tmp_path)
    resolved = [(item.path.name, item.name) for item in items if item.name == "item"]

    assert resolved == [("implementation.rs", "item")], (
        f"the nested `crate::` re-export must resolve: {resolved}"
    )
