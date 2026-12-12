//! Compile-fail fixture: omitting a field from a released runtime-error shape
//! is rejected with E0027.
//!
//! The `scenario_name` field is deliberately missing from the `StepNotFound`
//! pattern. The wildcard arm satisfies the enum's `#[non_exhaustive]` rule, so
//! the only diagnostic is the field omission, which pins that a consumer
//! naming every field is told when one is added.

use rstest_bdd::execution::ExecutionError;

fn shape(error: &ExecutionError) -> &'static str {
    match error {
        ExecutionError::StepNotFound {
            index: _,
            keyword: _,
            text: _,
            feature_path: _,
        } => "step_not_found",
        _ => "other",
    }
}

fn main() { let _ = shape; }
