//! Mixed-name measurement comparison for the shared and original allocators.
//!
//! This companion to `measurements.rs` compares literal suffixes occupying the
//! collision range, repeated identical names, and typical feature bases under
//! both suffix policies.

use super::{
    measurements::{
        AdapterView,
        LegacyProbeModelKind,
        OUTLINE_POLICY,
        PolicyView,
        SCENARIO_POLICY,
    },
    oracle::{LegacyOutlineAllocator, LegacyScenarioAllocator, LegacyScenarioProbeModel},
};

/// Build the mixed request sequence: literal suffixes occupying the early
/// collision range, repeated identical names, and typical feature bases.
fn mixed_requests(initial: usize) -> Vec<String> {
    let mut requests: Vec<String> = (initial..initial + 50)
        .map(|suffix| format!("same_{suffix}"))
        .collect();
    requests.extend(std::iter::repeat_n("same".to_owned(), 400));
    for base in [
        "billing_pay",
        "billing_late_fees_pay",
        "billing_late_pay",
        "cart_checkout",
        "cart_checkout_total",
        "account_sign_in",
    ] {
        requests.push(base.to_owned());
        requests.push(base.to_owned());
    }
    requests
}

/// Legacy model selected for one policy.
fn legacy_probe_model(initial: usize) -> LegacyProbeModelKind {
    if initial == 1 {
        LegacyProbeModelKind::Scenario(LegacyScenarioProbeModel::default())
    } else {
        LegacyProbeModelKind::Outline(LegacyOutlineAllocator::default())
    }
}

/// Original allocator selected for one policy.
enum LegacyAllocatorKind {
    /// Scenario restart-at-one allocator.
    Scenario(LegacyScenarioAllocator),
    /// Outline cursor allocator.
    Outline(LegacyOutlineAllocator),
}

impl LegacyAllocatorKind {
    /// Build the original allocator for `initial`.
    fn new(initial: usize) -> Self {
        if initial == 1 {
            Self::Scenario(LegacyScenarioAllocator::default())
        } else {
            Self::Outline(LegacyOutlineAllocator::default())
        }
    }

    /// Allocate through the original allocator.
    fn allocate(&mut self, raw: &str) -> String {
        match self {
            Self::Scenario(inner) => inner.allocate(raw),
            Self::Outline(inner) => inner.allocate(raw),
        }
    }

    /// Return `(base, suffix)` probe counts for the original allocator.
    fn probe_counts(&self) -> (usize, usize) {
        match self {
            Self::Scenario(inner) => (inner.base_probes(), inner.suffix_probes()),
            Self::Outline(inner) => (inner.base_probes(), inner.suffix_probes()),
        }
    }
}

/// Return probe counts for the memoized legacy model.
fn model_probe_counts(model: &LegacyProbeModelKind) -> (usize, usize) {
    match model {
        LegacyProbeModelKind::Scenario(inner) => (inner.base_probes(), inner.suffix_probes()),
        LegacyProbeModelKind::Outline(inner) => (inner.base_probes(), inner.suffix_probes()),
    }
}

/// One mixed-stream comparison across shared, original, and probe model.
struct MixedRun {
    /// Shared production adapter.
    shared: AdapterView,
    /// Original allocator.
    legacy: LegacyAllocatorKind,
    /// Memoized legacy probe model.
    model: LegacyProbeModelKind,
}

impl MixedRun {
    /// Build all three allocators for one policy.
    fn new(policy: PolicyView) -> Self {
        Self {
            shared: policy.adapter(20_000),
            legacy: LegacyAllocatorKind::new(policy.initial),
            model: legacy_probe_model(policy.initial),
        }
    }

    /// Compare one mixed request stream across the shared and original paths.
    fn assert_allocations(&mut self, policy: PolicyView, requests: &[String]) {
        for raw in requests {
            let got = self.shared.allocate(raw).expect("ceiling is ample");
            let want = self.legacy.allocate(raw);
            assert_eq!(
                got, want,
                "{}: raw `{raw}` must match the original allocator",
                policy.name,
            );
            let model_name = self.model.allocate(raw);
            assert_eq!(
                got, model_name,
                "{}: raw `{raw}` must match the probe model",
                policy.name,
            );
        }
    }

    /// Check the mixed-stream probe expectations for one policy.
    fn assert_probe_counts(&self, policy: PolicyView, requests: usize) {
        let (legacy_base, legacy_suffix) = self.legacy.probe_counts();
        let (model_base, model_suffix) = model_probe_counts(&self.model);
        let expected_shared = (requests, 455usize);
        assert_eq!(
            (self.shared.base_probe_count(), self.shared.probe_count()),
            expected_shared,
            "{}: the shared allocator probes each eligible suffix at most once",
            policy.name,
        );
        assert_eq!(
            (model_base, model_suffix),
            (legacy_base, legacy_suffix),
            "{}: the memoized probe model must match the original probe counts",
            policy.name,
        );
        if policy.initial == 1 {
            assert!(
                legacy_suffix > expected_shared.1,
                "the original scenario allocator must repeat probes: {legacy_suffix} vs {}",
                expected_shared.1,
            );
        } else {
            assert_eq!(
                (legacy_base, legacy_suffix),
                expected_shared,
                "the original outline cursor allocator must match the shared probe counts",
            );
        }
        assert_eq!(
            self.shared.base_probe_count(),
            requests,
            "{}: every request checks the raw base once",
            policy.name,
        );
    }
}

#[test]
fn mixed_literal_suffixes_and_typical_features_match_the_original_allocators() {
    for policy in [SCENARIO_POLICY, OUTLINE_POLICY] {
        let requests = mixed_requests(policy.initial);
        let mut run = MixedRun::new(policy);
        run.assert_allocations(policy, &requests);
        run.assert_probe_counts(policy, requests.len());
    }
}
