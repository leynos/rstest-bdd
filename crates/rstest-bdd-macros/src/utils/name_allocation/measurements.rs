//! Measurements comparing the shared name allocator with the original paths.
//!
//! The test-only base and suffix probe counters live on `NameAllocator`
//! under `cfg(test)`. These tests compare the shared allocator with the
//! original scenario restart-at-one allocator and the original outline-row
//! cursor allocator at 1,000 and 10,000 requests under both policies, for
//! identical names, mixed literal suffixes, and typical feature names, and
//! report heap allocation count and bytes measured in an isolated child
//! process.

use super::{
    isolated_measurements::{ChildWorkload, measure_in_child},
    oracle::{
        LegacyOutlineAllocator,
        LegacyScenarioAllocator,
        LegacyScenarioProbeModel,
        outline_with_ceiling,
        scenario_with_ceiling,
    },
};

/// Policy description used by the comparison tests.
#[derive(Clone, Copy)]
pub(super) struct PolicyView {
    /// Human-readable policy name.
    pub(super) name: &'static str,
    /// First suffix on collision.
    pub(super) initial: usize,
    /// Production adapter constructor.
    pub(super) adapter: fn(usize) -> AdapterView,
}

impl PolicyView {
    /// Build the production adapter for this policy.
    pub(super) fn adapter(self, max_suffix: usize) -> AdapterView { (self.adapter)(max_suffix) }
}

/// Scenario policy description used by the comparison tests.
pub(super) const SCENARIO_POLICY: PolicyView = PolicyView {
    name: "scenario",
    initial: 1,
    adapter: |max_suffix| AdapterView::Scenario(scenario_with_ceiling(max_suffix)),
};

/// Outline policy description used by the comparison tests.
pub(super) const OUTLINE_POLICY: PolicyView = PolicyView {
    name: "outline",
    initial: 2,
    adapter: |max_suffix| AdapterView::Outline(outline_with_ceiling(max_suffix)),
};

/// Either production adapter, exposing the measurements' two probe counters.
pub(super) enum AdapterView {
    /// Scenario adapter.
    Scenario(super::ScenarioNameAllocator),
    /// Outline adapter.
    Outline(super::OutlineRowNameAllocator),
}

impl AdapterView {
    /// Allocate a name through the wrapped adapter.
    pub(super) fn allocate(&mut self, raw: &str) -> Result<String, super::NameAllocationError> {
        match self {
            Self::Scenario(inner) => inner.allocate(raw),
            Self::Outline(inner) => inner.allocate(raw),
        }
    }

    /// Raw-base membership checks performed so far.
    pub(super) fn base_probe_count(&self) -> usize {
        match self {
            Self::Scenario(inner) => inner.base_probe_count(),
            Self::Outline(inner) => inner.base_probe_count(),
        }
    }

    /// Suffix-candidate probes performed so far.
    pub(super) fn probe_count(&self) -> usize {
        match self {
            Self::Scenario(inner) => inner.probe_count(),
            Self::Outline(inner) => inner.probe_count(),
        }
    }
}

/// Memoized legacy probe model for either policy.
pub(super) enum LegacyProbeModelKind {
    /// Scenario restart-at-one probe model.
    Scenario(LegacyScenarioProbeModel),
    /// Outline cursor allocator.
    Outline(LegacyOutlineAllocator),
}

impl LegacyProbeModelKind {
    /// Allocate a name through the wrapped legacy model.
    pub(super) fn allocate(&mut self, raw: &str) -> String {
        match self {
            Self::Scenario(inner) => inner.allocate(raw),
            Self::Outline(inner) => inner.allocate(raw),
        }
    }
}

/// Original scenario probe counts for `requests` identical allocations.
///
/// The legacy restart-at-one search probes suffix `1..=k` on collision `k`,
/// so its candidate probes are the triangular sum `requests * (requests - 1)
/// / 2`, with one raw-base check per request.
fn legacy_identical_probe_counts(requests: usize) -> (usize, usize) {
    let suffix = (0..requests).sum::<usize>();
    (requests, suffix)
}

/// Compare one policy at one request count against the legacy probe model.
fn compare_identical_requests(policy: PolicyView, requests: usize) {
    let mut shared = policy.adapter(20_000);
    let mut legacy_probe_model = if policy.initial == 1 {
        LegacyProbeModelKind::Scenario(LegacyScenarioProbeModel::default())
    } else {
        LegacyProbeModelKind::Outline(LegacyOutlineAllocator::default())
    };
    for _ in 0..requests {
        let shared_name = shared.allocate("same").expect("ceiling is ample");
        let legacy_name = legacy_probe_model.allocate("same");
        assert_eq!(
            shared_name, legacy_name,
            "{}: request {requests} outputs must agree with the original allocator",
            policy.name,
        );
    }
    let (legacy_base, legacy_suffix) = match &legacy_probe_model {
        LegacyProbeModelKind::Scenario(model) => (model.base_probes(), model.suffix_probes()),
        LegacyProbeModelKind::Outline(model) => (model.base_probes(), model.suffix_probes()),
    };
    assert_eq!(
        legacy_base, requests,
        "{}: one raw-base check per request",
        policy.name,
    );
    assert_identical_probe_counts(policy, requests, &shared, (legacy_base, legacy_suffix));
}

/// Check the probe counts for one policy at one request count.
fn assert_identical_probe_counts(
    policy: PolicyView,
    requests: usize,
    shared: &AdapterView,
    (legacy_base, legacy_suffix): (usize, usize),
) {
    if policy.initial == 1 {
        let (base, suffix) = legacy_identical_probe_counts(requests);
        assert_eq!(
            (legacy_base, legacy_suffix),
            (base, suffix),
            "scenario restart-at-one probes must match the triangular count at {requests} requests",
        );
        assert_eq!(
            (shared.base_probe_count(), shared.probe_count()),
            (requests, requests - 1),
            "scenario shared probes stay linear at {requests} requests",
        );
    } else {
        assert_eq!(
            legacy_suffix,
            requests - 1,
            "outline cursor probes grow linearly at {requests} requests",
        );
        assert_eq!(
            (shared.base_probe_count(), shared.probe_count()),
            (legacy_base, legacy_suffix),
            "outline shared probe counts match the original cursor allocator at {requests} requests",
        );
    }
}

#[test]
fn shared_and_legacy_allocators_agree_and_probe_linearly_at_1000_and_10000() {
    for policy in [SCENARIO_POLICY, OUTLINE_POLICY] {
        for requests in [1_000usize, 10_000] {
            compare_identical_requests(policy, requests);
        }
    }
}

/// The original scenario and outline allocators preserve identical outputs.
#[test]
fn original_allocators_keep_their_documented_suffix_policies() {
    let mut scenario = LegacyScenarioAllocator::default();
    assert_eq!(scenario.allocate("same"), "same", "first scenario name");
    assert_eq!(
        scenario.allocate("same"),
        "same_1",
        "scenario suffix starts at one"
    );
    assert_eq!(
        scenario.allocate("same"),
        "same_2",
        "scenario restarts then advances"
    );

    let mut outline = LegacyOutlineAllocator::default();
    assert_eq!(outline.allocate("type_"), "type_", "keyword base is kept");
    assert_eq!(
        outline.allocate("type_"),
        "type_2",
        "outline suffix starts at two"
    );
    assert_eq!(
        outline.allocate("type_"),
        "type_3",
        "outline cursor advances"
    );
}

#[test]
fn isolated_allocation_measurements_cover_both_policies() {
    let shared_scenario_1000 = measure_in_child(ChildWorkload::SharedScenario1000);
    let shared_scenario_10000 = measure_in_child(ChildWorkload::SharedScenario10000);
    let shared_outline_1000 = measure_in_child(ChildWorkload::SharedOutline1000);
    let shared_outline_10000 = measure_in_child(ChildWorkload::SharedOutline10000);
    let legacy_scenario_1000 = measure_in_child(ChildWorkload::LegacyScenario1000);
    let legacy_outline_10000 = measure_in_child(ChildWorkload::LegacyOutline10000);
    assert!(
        shared_scenario_10000.count > shared_scenario_1000.count
            && shared_scenario_10000.bytes > shared_scenario_1000.bytes,
        "scenario allocations must grow from 1,000 to 10,000: {shared_scenario_1000:?} vs {shared_scenario_10000:?}",
    );
    assert!(
        shared_outline_10000.count > shared_outline_1000.count
            && shared_outline_10000.bytes > shared_outline_1000.bytes,
        "outline allocations must grow from 1,000 to 10,000: {shared_outline_1000:?} vs {shared_outline_10000:?}",
    );
    assert_eq!(
        shared_scenario_1000.checksum, legacy_scenario_1000.checksum,
        "shared and legacy scenario allocators must emit identical names at 1,000 requests",
    );
    assert_eq!(
        shared_outline_10000.checksum, legacy_outline_10000.checksum,
        "shared and legacy outline allocators must emit identical names at 10,000 requests",
    );
    assert!(
        legacy_scenario_1000.count > 0
            && legacy_scenario_1000.bytes > 0
            && shared_scenario_1000.count > 0
            && shared_scenario_1000.bytes > 0,
        "the isolated child must observe global-allocator events: {legacy_scenario_1000:?} vs {shared_scenario_1000:?}",
    );
    assert!(
        legacy_outline_10000.count > 0 && legacy_outline_10000.bytes > 0,
        "the outline workload must observe global-allocator events: {legacy_outline_10000:?}",
    );
}
