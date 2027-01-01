//! Negative control A0: the vacuity probe for the name-allocation proof tree.
//!
//! The real proof tree is present, and the probe asserts `false` after using
//! the allocation lemmas on a concrete state. A passing probe would mean the
//! proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "a0_probe.rs"]
mod a0_probe;
#[path = "../../../crates/rstest-bdd-macros/src/utils/name_allocation/kernel.rs"]
mod kernel;
#[path = "../preserve.rs"]
mod preserve;
#[path = "../spec.rs"]
mod spec;

fn main() {}
