//! Negative control N0: the vacuity probe.
//!
//! The real proof tree is present, and the probe asserts `false` after using
//! the kernel contracts on an arbitrary deletion list. A passing probe would
//! mean the proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-patterns/src/docstring/kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;
#[path = "n0_probe.rs"]
mod n0_probe;

fn main() {}
