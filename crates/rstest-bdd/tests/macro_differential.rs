//! Differential agreement between macro-generated scenarios and the oracle.
//!
//! The `#[scenario]` and `scenarios!` macros lower a feature into a
//! `ScenarioPlan` and run it through the parser-neutral runner. These fixtures
//! bind the macros to ordinary scenarios, an outline, filtered suites and
//! custom harnesses, then compare what the macros did — the action log, the
//! reporting record, the runner outcome for the same plan — with what the
//! reference interpreter in `runner_sequence_props/oracle.rs` predicts.
//!
//! # Why the tests call a callable `#[scenario(..., attributes = [])]`
//!
//! A generated test function panics on failure, which would make the test fail
//! before any comparison ran. The callable form emits the same lowered plan
//! and bridge call without a test wrapper, so the fixture executes the scenario
//! under `catch_unwind` itself and inspects the outcome, record and registry
//! afterwards. The outline rows and the `scenarios!`-generated tests still run
//! as generated tests in their own modules, so their ordinary paths are covered
//! too.

// The oracle modules are shared with the sequence property suite, so a few
// items only that suite calls are unused here; they are not dead code but the
// other binary's surface.
#[expect(
    dead_code,
    reason = "the located oracle entry is exercised by runner_sequence_props"
)]
#[path = "runner_sequence_props/oracle.rs"]
mod oracle;

#[path = "runner_sequence_props/oracle_text.rs"]
mod oracle_text;

#[path = "runner_sequence_props/oracle_steps.rs"]
mod oracle_steps;

#[expect(
    dead_code,
    reason = "shared oracle modules are exercised by runner_sequence_props"
)]
#[path = "runner_sequence_props/oracle_check.rs"]
mod oracle_check;

#[expect(
    dead_code,
    unused_imports,
    reason = "shared sequence support is exercised by runner_sequence_props"
)]
#[path = "runner_sequence_props/sequence/mod.rs"]
mod sequence;

#[path = "macro_differential/steps.rs"]
mod steps;

#[path = "macro_differential/macros.rs"]
mod macros;

#[path = "macro_differential/cases.rs"]
mod cases;

#[path = "macro_differential/props.rs"]
mod props;

#[path = "macro_differential/harness_and_suites.rs"]
mod harness_and_suites;

#[path = "macro_differential/oracle_suite.rs"]
mod oracle_suite;
