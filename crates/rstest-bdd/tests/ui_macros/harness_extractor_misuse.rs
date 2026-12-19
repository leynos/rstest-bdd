//! Compile-fail fixture for the targeted harness-extractor diagnostics.
//!
//! Each step expresses one rejected combination from D5, D15, or D18.

// `Ctx` is constructed in `main`, so no dead-code allowance is needed.

use rstest_bdd::{Harness, HarnessMut};
use rstest_bdd_macros::{given, when};

/// The harness context type.
struct Ctx;

#[when("a marker is placed on an extractor")]
fn marker_on_extractor(#[harness_context] cx: Harness<Ctx>) { let _ = cx; }

#[when("the legacy key is placed on an extractor")]
fn legacy_on_extractor(#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>) { let _ = cx; }

#[when("an extractor is written behind a shared reference")]
fn behind_shared_reference(cx: &Harness<Ctx>) { let _ = cx; }

#[when("an exclusive extractor is written behind a mutable reference")]
fn behind_mut_reference(cx: &mut HarnessMut<Ctx>) { let _ = cx; }

#[when("an extractor binds a step placeholder {value}")]
fn extractor_binds_placeholder(value: Harness<Ctx>) { let _ = value; }

#[when("a data table attribute is placed on an extractor")]
fn datatable_on_extractor(#[datatable] cx: Harness<Ctx>) { let _ = cx; }

#[when("a step args attribute is placed on an extractor")]
fn step_args_on_extractor(#[step_args] cx: Harness<Ctx>) { let _ = cx; }

#[when("the reserved data-table name is used for an extractor")]
fn reserved_datatable_name(datatable: Harness<Ctx>) { let _ = datatable; }

#[when("the reserved doc-string name is used for an extractor")]
fn reserved_docstring_name(docstring: Harness<Ctx>) { let _ = docstring; }

#[when("an extractor asks for an unsized context")]
fn unsized_context(cx: Harness<str>) { let _ = cx; }

#[given("a wildcard ordinary fixture keeps today's error")]
fn wildcard_ordinary(_: Ctx) {}

fn main() { let _ = Ctx; }
