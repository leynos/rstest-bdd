//! Negative control N0: the vacuity probe.
//!
//! The real proof tree is present, and the probe asserts `false` after using
//! T1-T3 on an arbitrary sequence. A passing probe would mean the proof context
//! is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../neutrality_lemmas.rs"]
mod neutrality_lemmas;
#[path = "../spec.rs"]
mod spec;
#[path = "n0_probe.rs"]
mod n0_probe;

fn main() {}
