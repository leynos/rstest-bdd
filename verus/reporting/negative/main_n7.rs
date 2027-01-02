//! Negative control N7: one seeded fault in the count table.
//!
//! The real totals and the real lemmas are compiled against a faulty table:
//! a forced skip is counted with no skip. The real
//! `forced_skip_counts_in_all_three` postcondition must then fail, which is
//! what shows the theorem depends on the row the fault changes.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../spec.rs"]
mod real_spec;
#[path = "n7_spec.rs"]
mod spec;
#[path = "../totals.rs"]
mod totals;
#[path = "../lemmas.rs"]
mod lemmas;

fn main() {}
