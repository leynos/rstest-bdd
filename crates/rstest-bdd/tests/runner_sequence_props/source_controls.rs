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
    sources_checks::{
        Projection,
        check_projection,
        check_sourced,
        identity_mismatch,
        location_mismatch,
    },
};

/// A location the plan supplied, used as the uncorrupted basis.
fn supplied() -> SourceLocation { SourceLocation::new_static(SOURCE, 100, Some(3)) }

/// A one-step plan whose single invocation is `kind`, with a line and column.
///
/// The two cases below differ only in the kind and the skip policy, so the
/// plan's shape lives here once; a drift between the pairs would make the
/// controls disagree about the very coordinates they corrupt.
fn one_step_case(kind: Kind, allow_skipped: bool, fail_on_skipped: bool) -> LocatedCase {
    LocatedCase {
        steps: vec![LocatedStep {
            step: Step {
                kind,
                keyword: kind.keyword(),
                line: 1,
            },
            shape: Shape::LineAndColumn,
        }],
        arrangement: Arrangement::OneProbe,
        scenario_line: Some(SCENARIO_LINE),
        allow_skipped,
        fail_on_skipped,
    }
}

/// A two-step plan whose second invocation fails, both steps located.
///
/// The first record supplies a real neighbour: the neighbour control copies
/// record 1's location onto record 0, which is the corruption the plan names.
/// The failure is at index 1, so the terminal and join-key checks read the
/// second invocation's supplied coordinate.
fn two_step_case() -> LocatedCase {
    let located = |kind: Kind, line: u32| LocatedStep {
        step: Step {
            kind,
            keyword: kind.keyword(),
            line,
        },
        shape: Shape::LineAndColumn,
    };
    LocatedCase {
        steps: vec![located(Kind::Pass, 1), located(Kind::HandlerError, 2)],
        arrangement: Arrangement::OneProbe,
        scenario_line: Some(SCENARIO_LINE),
        allow_skipped: true,
        fail_on_skipped: false,
    }
}

/// A one-step plan whose skip is forced to fail.
///
/// The terminal record's location, the skip's own location, and the folded
/// failure's step location are all one supplied value, so a corruption of any
/// one of them is visible to the checks that own it.
fn forced_skip_case() -> LocatedCase { one_step_case(Kind::Skip, false, true) }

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
    let case = forced_skip_case();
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

/// The composed checker rejects each specified corrupted projection.
///
/// The controls above prove the predicates object; they do not prove that
/// `check_sourced` calls them. These rows take a projection from one real run
/// and corrupt exactly one field each — the failure's step location, a
/// record's location, a column, and the folded failure's scenario line — then
/// require the composed checker to fail with the message owned by the record,
/// terminal, or fold check. Removing one of those three checks turns its
/// control red; the join-key, identity, and exclusivity checks have no
/// dedicated corruption here and are exercised by the properties instead.
#[test]
fn the_composed_checker_rejects_each_corrupted_projection() {
    let case = two_step_case();
    let run = run_case_located(&case);
    check_sourced(&case, &run).expect("the real run is the invariant");
    let clean = Projection::of(&run);

    let mut missing = clean.clone();
    missing.failure_step_source = None;
    let error = check_projection(&case, &missing)
        .expect_err("a failure that lost its step location must be rejected");
    assert!(
        format!("{error}").contains("the terminal record disagrees"),
        "the terminal comparison must be the stage that objects; got {error}",
    );

    let mut neighbour = clean.clone();
    let neighbour_location = clean.records.get(1).cloned().flatten();
    let Some(record) = neighbour.records.first_mut() else {
        panic!("the fixture has exactly two records");
    };
    *record = neighbour_location;
    let error = check_projection(&case, &neighbour)
        .expect_err("a record given its neighbour's location must be rejected");
    let rendered = format!("{error}");
    assert!(
        rendered.contains("record 0 lost its location") && rendered.contains("line: 110"),
        "the record check must see the neighbour's line; got {error}",
    );

    let mut dropped = clean.clone();
    let Some(record) = dropped.records.first_mut() else {
        panic!("the fixture has exactly two records");
    };
    *record = Some(SourceLocation::new_static(SOURCE, 100, None));
    let error = check_projection(&case, &dropped)
        .expect_err("a record that lost its column must be rejected");
    assert!(
        format!("{error}").contains("record 0 lost its location"),
        "the record check must be the stage that objects; got {error}",
    );

    let mut displaced = clean;
    let Some(folded) = displaced.folded.as_mut() else {
        panic!("a failing step must fold to a failure");
    };
    folded.scenario_line = Some(SCENARIO_LINE + 1);
    let error = check_projection(&case, &displaced)
        .expect_err("a folded failure with the wrong scenario line must be rejected");
    assert!(
        format!("{error}").contains("the fold changed the scenario identity"),
        "the fold check must be the stage that objects; got {error}",
    );
}
