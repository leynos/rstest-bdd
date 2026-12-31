//! Negative control N3: a seeded retention step clears the sticky discard flag.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[path = "../../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod real_kernel;
#[path = "n3_kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;
fn main() {}
