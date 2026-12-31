//! Negative control N1: a seeded completion predicate accepts read errors.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[path = "../../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod real_kernel;
#[path = "n1_kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;
fn main() {}
