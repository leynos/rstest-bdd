//! Verus proof root for the reporting status and `JUnit` count mapping.
//!
//! The reporting pipeline maps a runner outcome to a record status and then
//! to a `(tests, skipped, failures)` contribution. Both mappings are finite
//! tables, and their composition over a sequence of records must therefore
//! equal the sum of the per-record contributions. That sequence law is the
//! unbounded fact this proof establishes: however long a suite is, the suite
//! totals are the sum of what each record contributed.
//!
//! # What is tied to production
//!
//! The status and count tables here are the specification of record. Their
//! correspondence with the Rust implementation is checked by a Rust test in
//! `crates/rstest-bdd/tests/reporting_reporter.rs` (`junit_counts_follow_the_documented_table`)
//! and by the Kani harness `crates/rstest-bdd/src/reporting/conversion/kani.rs`,
//! which read the production tables directly. This proof is the unbounded
//! sequence law over the tables, not a proof of the Rust code itself.
//!
//! # Layout
//!
//! [`spec`] holds the status classes and the count table; [`totals`] defines
//! the recursive sequence totals over that table; [`lemmas`] proves the table
//! and sequence laws; [`witnesses`] instantiates the theorem on concrete
//! suites; [`negative`] holds the seeded controls the Makefile runs.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

mod lemmas;
mod spec;
mod totals;
mod witnesses;

fn main() {}
