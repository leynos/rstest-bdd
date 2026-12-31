//! Probe-count measurements for the shared name allocator.
//!
//! The test-only probe counter lives on `NameAllocator` under `cfg(test)`.
//! These tests demonstrate the properties issue 1142 requires: every
//! additional collision advances the stem cursor by one probe instead of
//! restarting at the initial suffix, and mixed literal suffixes do not
//! trigger re-scans.

use super::oracle::{outline_with_ceiling, scenario_with_ceiling};

#[test]
fn each_additional_identical_name_probes_exactly_one_new_suffix() {
    let scenario: Vec<usize> = [1usize, 2, 50, 200, 800]
        .into_iter()
        .map(|count| {
            let mut allocator = scenario_with_ceiling(10_000);
            for _ in 0..count {
                allocator
                    .allocate("same")
                    .expect("the ceiling is far above the allocation count");
            }
            allocator.probe_count()
        })
        .collect();
    let outline: Vec<usize> = [1usize, 2, 50, 200, 800]
        .into_iter()
        .map(|count| {
            let mut allocator = outline_with_ceiling(10_000);
            for _ in 0..count {
                allocator
                    .allocate("same")
                    .expect("the ceiling is far above the allocation count");
            }
            allocator.probe_count()
        })
        .collect();
    assert_eq!(
        scenario,
        [0, 1, 49, 199, 799],
        "scenario probes grow by exactly one per additional collision after the base",
    );
    assert_eq!(
        outline,
        [0, 1, 49, 199, 799],
        "outline probes grow by exactly one per additional collision after the base",
    );
}

#[test]
fn mixed_literal_suffixes_do_not_restart_the_suffix_search() {
    let mut allocator = scenario_with_ceiling(10_000);
    for suffix in 1..=50usize {
        allocator
            .allocate(&format!("same_{suffix}"))
            .expect("literal suffix allocation is free");
    }
    let before = allocator.probe_count();
    for _ in 0..400 {
        allocator.allocate("same").expect("suffix range is ample");
    }
    let probes = allocator.probe_count() - before;
    assert_eq!(
        probes, 449,
        concat!(
            "the first `same` allocation claims the unused base without probing, ",
            "then 449 collisions probe each pre-used suffix and each new suffix ",
            "exactly once",
        ),
    );
}

#[test]
fn typical_feature_name_allocations_are_linear() {
    let mut allocator = scenario_with_ceiling(10_000);
    let bases = [
        "billing_pay",
        "billing_late_fees_pay",
        "billing_late_pay",
        "cart_checkout",
        "cart_checkout_total",
        "account_sign_in",
    ];
    let mut allocated = Vec::new();
    for base in bases {
        allocated.push(allocator.allocate(base).expect("base is free"));
        allocated.push(allocator.allocate(base).expect("suffix is free"));
    }
    assert_eq!(
        allocated,
        [
            "billing_pay",
            "billing_pay_1",
            "billing_late_fees_pay",
            "billing_late_fees_pay_1",
            "billing_late_pay",
            "billing_late_pay_1",
            "cart_checkout",
            "cart_checkout_1",
            "cart_checkout_total",
            "cart_checkout_total_1",
            "account_sign_in",
            "account_sign_in_1",
        ],
        "typical feature names keep their exact first-free names",
    );
    assert_eq!(
        allocator.probe_count(),
        bases.len(),
        "one collision per distinct base probes one candidate each",
    );
}
