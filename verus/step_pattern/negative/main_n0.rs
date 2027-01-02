//! Negative control N0: vacuity probe for the step-pattern proof tree.
//!
//! The real proof tree is present, and the probe asserts `false` after
//! instantiating the scan contract on an arbitrary sequence. A passing probe
//! would mean the proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../balance_spec.rs"]
mod balance_spec;
#[path = "../../../crates/rstest-bdd-patterns/src/pattern/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../projection_lemmas.rs"]
mod projection_lemmas;
#[path = "../projection_spec.rs"]
mod projection_spec;
#[path = "n0_probe.rs"]
mod n0_probe;
#[path = "../run_lemmas.rs"]
mod run_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
