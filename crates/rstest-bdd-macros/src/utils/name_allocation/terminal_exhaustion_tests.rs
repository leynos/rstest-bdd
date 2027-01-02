//! Terminal-exhaustion tests for the shared name allocator.
//!
//! Once a stem's suffix range is exhausted, the cursor records `None` so
//! repeated requests probe no candidate; these tests cover both the claimed
//! maximum and occupied maximum paths, plus fresh-base precedence.

use super::{
    NameAllocationError,
    oracle::{outline_with_ceiling, scenario_with_ceiling},
};

#[test]
fn terminal_exhaustion_after_claiming_the_maximum_probes_no_candidate_again() {
    let mut allocator = scenario_with_ceiling(2);
    assert_eq!(
        allocator.allocate("same"),
        Ok("same".to_owned()),
        "the claimed-maximum setup must first claim the fresh raw base",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_1".to_owned()),
        "the claimed-maximum setup must mint the first collision suffix",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_2".to_owned()),
        "the claimed-maximum setup must claim the maximum suffix",
    );
    let probes_before_error = allocator.probe_count();
    let base_before_error = allocator.base_probe_count();
    let expected = NameAllocationError::Exhausted {
        stem: "same".to_owned(),
        last_suffix: 2,
    };
    assert_eq!(
        allocator.allocate("same"),
        Err(NameAllocationError::Exhausted {
            stem: "same".to_owned(),
            last_suffix: 2,
        }),
        "claiming the maximum suffix must leave the stem exhausted",
    );
    assert_eq!(
        allocator.probe_count(),
        probes_before_error,
        "the exhausted request must probe no suffix candidate",
    );
    assert_eq!(
        allocator.base_probe_count(),
        base_before_error + 1,
        "each request still checks the raw base once",
    );
    let probes_after_first_error = allocator.probe_count();
    assert_eq!(
        allocator.allocate("same"),
        Err(expected),
        "a repeated request keeps reporting the same exhaustion",
    );
    assert_eq!(
        allocator.probe_count(),
        probes_after_first_error,
        "a repeated exhausted request must not re-probe the maximum suffix",
    );
}

#[test]
fn terminal_exhaustion_with_an_occupied_maximum_probes_no_candidate_again() {
    let mut allocator = scenario_with_ceiling(2);
    assert_eq!(
        allocator.allocate("same"),
        Ok("same".to_owned()),
        "the occupied-maximum setup must claim the fresh raw base",
    );
    assert_eq!(
        allocator.allocate("same_1"),
        Ok("same_1".to_owned()),
        "the occupied-maximum setup must occupy the first collision suffix",
    );
    assert_eq!(
        allocator.allocate("same_2"),
        Ok("same_2".to_owned()),
        "the occupied-maximum setup must occupy the maximum suffix",
    );
    let probes_before_error = allocator.probe_count();
    let expected = NameAllocationError::Exhausted {
        stem: "same".to_owned(),
        last_suffix: 2,
    };
    assert_eq!(
        allocator.allocate("same"),
        Err(NameAllocationError::Exhausted {
            stem: "same".to_owned(),
            last_suffix: 2,
        }),
        "an occupied maximum suffix must exhaust the stem",
    );
    assert_eq!(
        allocator.probe_count() - probes_before_error,
        2,
        "the first exhausted request probes the remaining suffixes once",
    );
    let probes_after_first_error = allocator.probe_count();
    assert_eq!(
        allocator.allocate("same"),
        Err(expected),
        "the repeated request keeps reporting exhaustion",
    );
    assert_eq!(
        allocator.probe_count(),
        probes_after_first_error,
        "the repeated exhausted request must not re-probe used suffixes",
    );
}

#[test]
fn exhausted_stem_still_claims_a_fresh_raw_base() {
    let mut allocator = outline_with_ceiling(2);
    assert_eq!(
        allocator.allocate("type_"),
        Ok("type_".to_owned()),
        "the shared-stem setup must first claim the keyword base",
    );
    assert_eq!(
        allocator.allocate("type_"),
        Ok("type_2".to_owned()),
        "the shared-stem setup must exhaust the outline suffix range",
    );
    assert_eq!(
        allocator.allocate("type"),
        Ok("type".to_owned()),
        "a fresh raw base is still preferred even when its stem is exhausted",
    );
    let probes_before_error = allocator.probe_count();
    assert_eq!(
        allocator.allocate("type"),
        Err(NameAllocationError::Exhausted {
            stem: "type".to_owned(),
            last_suffix: 2,
        }),
        "a collision on the exhausted stem reports exhaustion",
    );
    assert_eq!(
        allocator.probe_count(),
        probes_before_error,
        "the exhausted cursor must short-circuit without suffix probes",
    );
}
