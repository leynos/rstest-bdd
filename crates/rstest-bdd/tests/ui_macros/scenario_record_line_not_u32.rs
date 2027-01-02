//! Compile-fail fixture: treating `ScenarioRecord::line()` as a `u32` is
//! rejected because the accessor returns `Option<u32>`.
//!
//! A downstream consumer written against the former `u32` return type fails
//! with E0308, which pins the `Option` return change in the compile-time
//! contract.

use rstest_bdd::reporting::ScenarioRecord;

fn line_number(record: &ScenarioRecord) -> u32 { record.line() }

fn main() { let _ = line_number; }
