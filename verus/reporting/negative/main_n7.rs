//! Negative control N7: one seeded fault in the count table.
//!
//! The real specifications are re-exported, and the bad module replaces only
//! the count table and the lemma that reads it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../spec.rs"]
mod real_spec;
#[path = "n7_spec.rs"]
mod spec;

fn main() {}
