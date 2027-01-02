//! Negative control N0: the vacuity probe over the real proof tree.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-patterns/src/source/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "n0_probe.rs"]
mod n0_probe;
#[path = "../spec.rs"]
mod spec;

fn main() {}
