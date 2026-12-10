//! Negative controls for the source predicates.
//!
//! The source properties assert that `location_mismatch` and
//! `identity_mismatch` never fire. That is worth nothing unless each predicate
//! *can* fire, so every control here feeds one a value that differs from the
//! plan's in exactly the way the property forbids, and requires it to object.
//! A predicate changed to return `None` unconditionally would pass the
//! properties and fail this file.
//!
//! The last control drives a real run and corrupts each of its source fields in
//! turn, so the corruption is applied to the values a runner actually produced
//! rather than only to hand-built locations.

use rstest_bdd::runner::SourceLocation;

use super::{
    sequence::{
        Arrangement,
        Kind,
        Step,
        located::{LocatedCase, LocatedStep, SCENARIO_LINE, SOURCE, Shape, run_case_located},
    },
    sources_checks::{identity_mismatch, location_mismatch},
};

/// A location the plan supplied, used as the uncorrupted basis.
fn supplied() -> SourceLocation { SourceLocation::new_static(SOURCE, 100, Some(3)) }

/// The control for a terminal record that lost its location.
#[test]
fn the_location_check_rejects_a_missing_step_location() {
    let location = supplied();

    assert!(
        location_mismatch(Some(&location), Some(&location)).is_none(),
        "identical locations are the invariant holding, not a violation",
    );
    assert!(
        location_mismatch(Some(&location), None).is_some(),
        "a record that lost its location must be rejected",
    );
}

/// The control for a record that carries a neighbour's location.
#[test]
fn the_location_check_rejects_a_neighbours_location() {
    let location = supplied();
    let neighbour = SourceLocation::new_static(SOURCE, 110, Some(4));

    assert!(
        location_mismatch(Some(&location), Some(&neighbour)).is_some(),
        "a coordinate copied from another invocation must be rejected",
    );
}

/// The control for a column that was dropped on the way through.
#[test]
fn the_location_check_rejects_a_dropped_column() {
    let location = supplied();
    let dropped = SourceLocation::new_static(SOURCE, 100, None);

    assert!(
        location_mismatch(Some(&location), Some(&dropped)).is_some(),
        "a location that lost its column must be rejected",
    );
}

/// The control for a folded failure given the wrong scenario line.
#[test]
fn the_identity_check_rejects_a_wrong_scenario_line() {
    assert!(
        identity_mismatch(SOURCE, Some(SCENARIO_LINE), SOURCE, Some(SCENARIO_LINE + 1)).is_some(),
        "a failure naming a different scenario line must be rejected",
    );
    assert!(
        identity_mismatch(SOURCE, Some(SCENARIO_LINE), SOURCE, None).is_some(),
        "a failure that lost the scenario line must be rejected",
    );
    assert!(
        identity_mismatch(
            SOURCE,
            Some(SCENARIO_LINE),
            "notes/other.md",
            Some(SCENARIO_LINE)
        )
        .is_some(),
        "a failure naming a different document must be rejected",
    );
    assert!(
        identity_mismatch(SOURCE, Some(SCENARIO_LINE), SOURCE, Some(SCENARIO_LINE)).is_none(),
        "an agreeing identity is not a violation",
    );
}

/// A real run, corrupted in each source field, is rejected by the predicates.
///
/// The run is a forced skip at index zero carrying a line and a column, so the
/// terminal record's location, the skip's own location, and the folded
/// failure's step location are all the same supplied value.
#[test]
fn a_real_run_corrupted_in_each_source_field_is_rejected() {
    let case = LocatedCase {
        steps: vec![LocatedStep {
            step: Step {
                kind: Kind::Skip,
                keyword: Kind::Skip.keyword(),
                line: 1,
            },
            shape: Shape::LineAndColumn,
        }],
        arrangement: Arrangement::OneProbe,
        scenario_line: Some(SCENARIO_LINE),
        allow_skipped: false,
        fail_on_skipped: true,
    };
    let run = run_case_located(&case);
    let expected = case.expected_location(0);

    assert!(
        location_mismatch(expected.as_ref(), run.outcome.terminal_source()).is_none(),
        "the real run must start from agreeing values: {:?}",
        run.outcome,
    );
    assert!(
        location_mismatch(expected.as_ref(), None).is_some(),
        "dropping the real run's terminal location must be rejected",
    );
    let neighbour = SourceLocation::new_static(SOURCE, 110, Some(4));
    assert!(
        location_mismatch(expected.as_ref(), Some(&neighbour)).is_some(),
        "giving the real run a neighbour's location must be rejected",
    );
    let dropped = SourceLocation::new_static(SOURCE, 100, None);
    assert!(
        location_mismatch(expected.as_ref(), Some(&dropped)).is_some(),
        "dropping the real run's column must be rejected",
    );
    let Err(folded) = run.outcome.clone().into_harness_result() else {
        panic!("a forced skip must fold to a failure");
    };
    assert!(
        location_mismatch(expected.as_ref(), folded.step_source()).is_none(),
        "the real fold must carry the supplied location",
    );
    assert!(
        identity_mismatch(
            SOURCE,
            case.scenario_line,
            folded.scenario_path(),
            Some(SCENARIO_LINE + 1),
        )
        .is_some(),
        "a folded failure naming the wrong scenario line must be rejected",
    );
}
