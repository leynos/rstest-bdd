//! Negative control N2: a seeded retention step drops the exact cap.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[path = "../../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod real_kernel;
#[path = "n2_kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;
fn main() {}
