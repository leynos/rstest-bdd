//! Negative control N0: the vacuity probe.
//!
//! The real proof tree is present and the probe asserts `false` after
//! applying the driver theorem to an arbitrary plan. A passing probe would
//! mean the proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod spec;
#[path = "n0_probe.rs"]
mod n0_probe;

fn main() {}
