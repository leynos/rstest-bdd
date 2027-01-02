//! Compile-fail fixture: an exhaustive downstream match on `ScenarioStatus`
//! is rejected because the enum is `#[non_exhaustive]`.
//!
//! Without the wildcard arm the compiler reports E0004 naming the
//! non-exhaustive rule, which pins that a downstream consumer cannot match
//! exhaustively on the reporting status.

use rstest_bdd::reporting::ScenarioStatus;

fn describe(status: &ScenarioStatus) -> &'static str {
    match status {
        ScenarioStatus::Passed => "passed",
        ScenarioStatus::Skipped(_) => "skipped",
        ScenarioStatus::Failed(_) => "failed",
    }
}

fn main() { let _ = describe; }
