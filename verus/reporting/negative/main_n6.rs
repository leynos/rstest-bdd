//! Negative control N6: the vacuity probe.
//!
//! The real reporting proof tree is present, and the probe asserts `false`
//! after applying the sequence-total theorem. A passing probe would mean the
//! proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../spec.rs"]
mod spec;
#[path = "../totals.rs"]
mod totals;
#[path = "../lemmas.rs"]
mod lemmas;
#[path = "../witnesses.rs"]
mod witnesses;
#[path = "n6_probe.rs"]
mod n6_probe;

fn main() {}
