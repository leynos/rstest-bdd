//! Negative control N4: a seeded completion predicate treats a deadline as complete.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[path = "../../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod real_kernel;
#[path = "n4_kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;
fn main() {}
