//! Compile-pass fixture: a downstream crate can consume the reporting status
//! shapes introduced with the runner-to-report conversion.
//!
//! `ScenarioStatus` is `#[non_exhaustive]`, so a downstream match carries a
//! wildcard arm and reads each state through its accessors; the payload
//! representations are private and cannot be destructured from outside the
//! crate. `ScenarioRecord::line()` returns `Option<u32>`. The checks are
//! anonymous `const _` items holding closures, as in
//! `runtime_error_shapes_compile.rs`, so the compiler evaluates them even
//! though their values are discarded.

use rstest_bdd::{
    reporting::{ScenarioRecord, ScenarioStatus},
    runner::FailureKind,
};

const _: fn(&ScenarioStatus) -> &'static str = |status| match status {
    ScenarioStatus::Passed => "passed",
    ScenarioStatus::Skipped(skipped) => {
        let _ = skipped.message();
        let _ = skipped.allow_skipped();
        let _ = skipped.forced_failure();
        let _ = skipped.terminal_path();
        let _ = skipped.terminal_line();
        let _ = skipped.terminal_column();
        "skipped"
    }
    ScenarioStatus::Failed(failed) => {
        let _ = failed.kind();
        let _ = failed.scenario_path();
        let _ = failed.scenario_line();
        let _ = failed.terminal_path();
        let _ = failed.terminal_line();
        let _ = failed.terminal_column();
        "failed"
    }
    _ => "unknown",
};

const _: fn(&ScenarioRecord) -> Option<u32> = |record| record.line();

const _: fn(FailureKind) -> &'static str = |kind| match kind {
    FailureKind::Undefined => "undefined",
    FailureKind::MissingFixture => "missing_fixture",
    FailureKind::Assertion => "assertion",
    FailureKind::Panic => "panic",
    FailureKind::Other => "other",
    FailureKind::EmptyPlan => "empty_plan",
    _ => "unknown",
};

fn main() {}
