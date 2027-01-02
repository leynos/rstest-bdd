//! Compile-fail fixture pinning the shim `#[gpui::test]` signature diagnostic.
//!
//! The workspace `#[gpui::test]` macro handles concrete functions whose
//! parameters are references to `TestAppContext`. A generic function has no
//! concrete context expansion, so the macro rejects it with the stable message
//! pinned in the adjacent `.stderr` snapshot.

#[gpui::test]
fn gpui_test_generic<T>() {}

fn main() {}
