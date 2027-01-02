//! Unit tests for the shared deterministic name allocator.
//!
//! Covers both adapters' base and collision rules, namespace separation,
//! explicit exhaustion without counter wrapping, and a differential property
//! against a slow first-free oracle that restarts its suffix search on every
//! call. The oracle and generators live in `oracle.rs`.

use std::collections::HashSet;

use proptest::prelude::*;

use super::{
    NameAllocationError,
    oracle::{
        FirstFreeOracle,
        OUTLINE,
        SCENARIO,
        outline_with_ceiling,
        raw_name,
        request,
        scenario_with_ceiling,
    },
};

#[test]
fn exhaustion_is_explicit_at_the_bounded_ceiling() {
    for policy in [SCENARIO, OUTLINE] {
        let max_suffix = policy.initial + 2;
        let mut allocator = policy.adapter(max_suffix);
        let stem = "same";
        assert_eq!(
            allocator.allocate(stem),
            Ok(stem.to_owned()),
            "{}: first allocation returns the base",
            policy.name,
        );
        for suffix in policy.initial..=max_suffix {
            let expected = format!("{stem}_{suffix}");
            assert_eq!(
                allocator.allocate(stem),
                Ok(expected),
                "{}: suffix {suffix} should be free",
                policy.name,
            );
        }
        let expected_error = || NameAllocationError::Exhausted {
            stem: stem.to_owned(),
            last_suffix: max_suffix,
        };
        assert_eq!(
            allocator.allocate(stem),
            Err(expected_error()),
            "{}: a full suffix space must report exhaustion, not wrap",
            policy.name,
        );
        assert_eq!(
            allocator.allocate(stem),
            Err(expected_error()),
            "{}: a failed allocation must not change the allocator",
            policy.name,
        );
    }
}

#[test]
fn exhaustion_leaves_other_stems_allocatable() {
    let mut allocator = scenario_with_ceiling(1);
    assert_eq!(
        allocator.allocate("same"),
        Ok("same".to_owned()),
        "the fresh base `same` must be allocated before exhaustion",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_1".to_owned()),
        "the only eligible suffix `same_1` must be allocated before exhaustion",
    );
    assert!(
        allocator.allocate("same").is_err(),
        "the exhausted stem must report an error",
    );
    assert_eq!(
        allocator.allocate("other"),
        Ok("other".to_owned()),
        "exhausting one stem must not block another",
    );
}

#[test]
fn exhaustion_message_names_the_stem_and_last_suffix() {
    let error = NameAllocationError::Exhausted {
        stem: "same".to_owned(),
        last_suffix: 7,
    };
    let rendered = error.to_string();
    assert!(
        rendered.contains("same") && rendered.contains('7'),
        "the exhaustion diagnostic must name the stem and last suffix, got `{rendered}`",
    );
}

#[test]
fn exhausted_stem_resumes_from_the_stored_cursor() {
    let mut allocator = scenario_with_ceiling(3);
    assert_eq!(
        allocator.allocate("same"),
        Ok("same".to_owned()),
        "the cursor-resume setup must claim the raw base `same`",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_1".to_owned()),
        "the cursor-resume setup must mint suffix `same_1`",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_2".to_owned()),
        "the cursor-resume setup must mint suffix `same_2`",
    );
    assert_eq!(
        allocator.allocate("same"),
        Ok("same_3".to_owned()),
        "the cursor-resume setup must mint the ceiling suffix `same_3`",
    );
    assert!(
        allocator.allocate("same").is_err(),
        "every suffix through the ceiling is used",
    );
    // Exhaustion must be terminal: a later free suffix below the ceiling
    // would mean the failed allocation rewound or wrapped the counter.
    assert_eq!(
        allocator.allocate("same"),
        Err(NameAllocationError::Exhausted {
            stem: "same".to_owned(),
            last_suffix: 3,
        }),
        "a failed allocation must keep the stem exhausted without wrapping",
    );
}

#[test]
fn exhausted_stem_at_the_initial_suffix_does_not_wrap() {
    let mut allocator = outline_with_ceiling(2);
    assert_eq!(
        allocator.allocate("row"),
        Ok("row".to_owned()),
        "the single-suffix ceiling setup must claim the raw base `row`",
    );
    assert_eq!(
        allocator.allocate("row"),
        Ok("row_2".to_owned()),
        "the single-suffix ceiling setup must mint the initial suffix `row_2`",
    );
    assert_eq!(
        allocator.allocate("row"),
        Err(NameAllocationError::Exhausted {
            stem: "row".to_owned(),
            last_suffix: 2,
        }),
        "a range whose ceiling equals its initial suffix exhausts without wrapping",
    );
}

#[test]
fn debug_output_reports_the_allocator_bounds_and_state() {
    let mut allocator = scenario_with_ceiling(4);
    allocator.allocate("same").expect("base is free");
    let rendered = format!("{allocator:?}");
    assert!(
        rendered.contains("ScenarioNameAllocator")
            && rendered.contains("max_suffix: 4")
            && rendered.contains("same"),
        "debug output must identify the adapter, ceiling, and used names, got `{rendered}`",
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Under both adapters, any sequence of requests produces exactly the
    /// names a slow first-free oracle produces when it restarts at the
    /// initial suffix every time.
    #[test]
    fn allocator_matches_the_slow_first_free_oracle(
        scenario_requests in proptest::collection::vec(request(), 0..12),
        outline_requests in proptest::collection::vec(request(), 0..12),
    ) {
        for (policy, requests) in [(SCENARIO, &scenario_requests), (OUTLINE, &outline_requests)] {
            let cap = 10_000;
            let mut allocator = policy.adapter(cap);
            let mut oracle = FirstFreeOracle::default();
            for request in requests {
                for _ in 0..request.repeats {
                    let got = allocator
                        .allocate(&request.raw)
                        .expect("bounded request counts never exhaust the suffix space");
                    let want = oracle
                        .allocate(policy, &request.raw, cap)
                        .expect("the oracle has the same suffix space");
                    prop_assert_eq!(
                        &got,
                        &want,
                        "{}: raw `{}` diverged from the first-free oracle",
                        policy.name,
                        request.raw,
                    );
                }
            }
        }
    }

    /// Pre-existing suffixed names, whether allocated naturally or reserved
    /// by an earlier request, are skipped exactly as the oracle skips them.
    #[test]
    fn preexisting_suffixes_are_skipped(
        pre in proptest::collection::vec("[a-z]{1,3}", 0..4),
        raw in raw_name(),
        count in 2usize..8,
    ) {
        for policy in [SCENARIO, OUTLINE] {
            let cap = 10_000;
            let mut allocator = policy.adapter(cap);
            let mut oracle = FirstFreeOracle::default();
            // Allocate the `_initial` and `_{initial+1}` names naturally so
            // they sit inside the collision range before the repeated raw
            // name is requested.
            let stem = policy.stem(&raw);
            for offset in 0..2usize {
                let seeded = format!("{stem}_{}", policy.initial + offset);
                let got = allocator.allocate(&seeded).expect("seeded name is fresh");
                let want = oracle
                    .allocate(policy, &seeded, cap)
                    .expect("oracle has the same suffix space");
                prop_assert_eq!(
                    &got,
                    &want,
                    "{}: seeded allocation diverged",
                    policy.name,
                );
            }
            for name in &pre {
                let got = allocator.allocate(name).expect("pre name is fresh");
                let want = oracle
                    .allocate(policy, name, cap)
                    .expect("oracle has the same suffix space");
                prop_assert_eq!(
                    &got,
                    &want,
                    "{}: pre allocation diverged",
                    policy.name,
                );
            }
            for _ in 0..count {
                let got = allocator
                    .allocate(&raw)
                    .expect("short runs never exhaust");
                let want = oracle
                    .allocate(policy, &raw, cap)
                    .expect("oracle has the same suffix space");
                prop_assert_eq!(
                    &got,
                    &want,
                    "{}: raw `{}` must skip pre-existing suffixes",
                    policy.name,
                    raw,
                );
            }
        }
    }

    /// Distinct raw inputs that share a collision stem never receive the
    /// same name.
    #[test]
    fn distinct_raw_inputs_sharing_a_stem_stay_unique(
        base in "[a-z]{1,4}",
        count in 1usize..10,
    ) {
        for policy in [SCENARIO, OUTLINE] {
            let mut allocator = policy.adapter(10_000);
            let mut seen = HashSet::new();
            for index in 0..count {
                let raw = match index.checked_rem(3) {
                    Some(0) => format!("{base}_"),
                    Some(1) => base.clone(),
                    _ => format!("{base}__"),
                };
                let allocated = allocator
                    .allocate(&raw)
                    .expect("short runs never exhaust");
                prop_assert!(
                    seen.insert(allocated.clone()),
                    "{}: raw `{}` reused `{}`",
                    policy.name,
                    raw,
                    allocated,
                );
            }
        }
    }

    /// Allocation is deterministic: replaying a sequence on a fresh adapter
    /// reproduces the same names in the same order.
    #[test]
    fn allocation_is_deterministic(
        scenario_requests in proptest::collection::vec(request(), 0..10),
        outline_requests in proptest::collection::vec(request(), 0..10),
    ) {
        for (policy, requests) in [(SCENARIO, &scenario_requests), (OUTLINE, &outline_requests)] {
            let run = || {
                let mut allocator = policy.adapter(10_000);
                let mut names = Vec::new();
                for request in requests {
                    for _ in 0..request.repeats {
                        names.push(
                            allocator
                                .allocate(&request.raw)
                                .expect("short runs never exhaust"),
                        );
                    }
                }
                names
            };
            prop_assert_eq!(
                run(),
                run(),
                "{}: replaying must be deterministic",
                policy.name,
            );
        }
    }
}
