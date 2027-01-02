//! Negative control N0: vacuity probe for the pipe-capture proof.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[path = "../../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod kernel;
#[path = "../lemmas.rs"]
mod lemmas;
#[path = "../spec.rs"]
mod spec;
#[path = "n0_probe.rs"]
mod n0_probe;
fn main() {}
