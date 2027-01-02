//! Test-only reference allocator for the shared name-allocation suite.
//!
//! This module holds the deliberately slow first-free oracle and the shared
//! policy and request generators used by the unit and property tests. It is
//! compiled only under `cfg(test)` so no reference implementation reaches
//! shipped code.

#![cfg(test)]

use std::collections::HashSet;

use proptest::prelude::*;

use super::{NameAllocationError, OutlineRowNameAllocator, ScenarioNameAllocator};

/// Memoized collision candidates used by the legacy scenario probe model.
///
/// The original `dedupe_name` formats `{stem}_{suffix}` on every probe, which
/// at 10,000 identical requests means 50 million formatting allocations. The
/// probe model memoizes candidates per stem so the same probe counts and
/// outputs stay measurable in test time; [`LegacyScenarioAllocator`] keeps
/// the exact allocate-per-probe behaviour for heap measurements at smaller
/// sizes.
#[derive(Default)]
struct ProbeTable {
    /// Candidate strings per stem, indexed by suffix.
    candidates: std::collections::HashMap<String, Vec<String>>,
    /// Count of membership probes against this table.
    probes: usize,
}

impl ProbeTable {
    /// Return the candidate at `suffix` for `stem`, counting one membership
    /// probe per call, including repeats from an earlier search.
    fn probe(&mut self, stem: &str, suffix: usize) -> &str {
        self.probes += 1;
        let candidates = self.candidates.entry(stem.to_owned()).or_default();
        while candidates.len() <= suffix {
            let next = candidates.len();
            candidates.push(format!("{stem}_{next}"));
        }
        candidates.get(suffix).map_or("", String::as_str)
    }
}

/// The original scenario-only allocator from before issue 1142, verbatim.
///
/// Every collision restarts at suffix `1` and formats each candidate on every
/// probe, so probe counts and heap allocations grow quadratically. Probe
/// counts separate raw-base membership checks from collision-candidate checks.
#[derive(Default)]
pub(super) struct LegacyScenarioAllocator {
    /// Names already handed out.
    used: HashSet<String>,
    /// Count of raw-base membership checks.
    base_probes: usize,
    /// Candidate probes over the suffix sequence.
    suffix_probes: usize,
}

impl LegacyScenarioAllocator {
    /// Allocate the legacy scenario name for `base` and record both probe
    /// counters.
    pub(super) fn allocate(&mut self, base: &str) -> String {
        self.base_probes += 1;
        let mut name = base.to_owned();
        let mut counter = 1usize;
        while self.used.contains(&name) {
            name = format!("{base}_{counter}");
            self.suffix_probes += 1;
            counter += 1;
        }
        self.used.insert(name.clone());
        name
    }

    /// Raw-base membership checks performed so far.
    pub(super) fn base_probes(&self) -> usize { self.base_probes }

    /// Suffix-candidate membership checks performed so far.
    pub(super) fn suffix_probes(&self) -> usize { self.suffix_probes }
}

/// Memoized probe model of the legacy scenario allocator's search.
///
/// It performs the same raw-base check and the same restarted candidate
/// probes as [`LegacyScenarioAllocator`], but reuses memoized candidate
/// strings so 10,000-request runs stay bounded.
#[derive(Default)]
pub(super) struct LegacyScenarioProbeModel {
    /// Names already handed out.
    used: HashSet<String>,
    /// Count of raw-base membership checks.
    base_probes: usize,
    /// Candidate probes over the suffix sequence.
    suffix: ProbeTable,
}

impl LegacyScenarioProbeModel {
    /// Allocate through the restarted-search model and record probe counts.
    pub(super) fn allocate(&mut self, base: &str) -> String {
        self.base_probes += 1;
        if !self.used.contains(base) {
            self.used.insert(base.to_owned());
            return base.to_owned();
        }
        let Self {
            used,
            suffix: table,
            ..
        } = self;
        let mut counter = 1usize;
        loop {
            let candidate = table.probe(base, counter);
            if !used.contains(candidate) {
                let name = candidate.to_owned();
                used.insert(name.clone());
                return name;
            }
            counter += 1;
        }
    }

    /// Raw-base membership checks performed so far.
    pub(super) fn base_probes(&self) -> usize { self.base_probes }

    /// Suffix-candidate membership checks performed so far.
    pub(super) fn suffix_probes(&self) -> usize { self.suffix.probes }
}

#[cfg(test)]
mod probe_table_tests {
    //! Regression tests for the memoized probe table's suffix indexing.

    use super::ProbeTable;

    #[test]
    fn probe_returns_the_candidate_at_the_requested_suffix_after_a_restart() {
        let mut table = ProbeTable::default();
        assert_eq!(
            table.probe("same", 1),
            "same_1",
            "the first probe at suffix 1 must return the cached `same_1`",
        );
        assert_eq!(
            table.probe("same", 2),
            "same_2",
            "the probe at suffix 2 must return the cached `same_2`",
        );
        assert_eq!(
            table.probe("same", 1),
            "same_1",
            "restarting at suffix 1 must return `same_1`, not the last cached candidate",
        );
    }
}

/// The original outline-row allocator (`CaseNamer`) from before issue 1142.
///
/// It shares the monotone cursor policy with the outline adapter, so its
/// probe counts match the shared allocator; the reference keeps the original
/// formatting behaviour to compare outputs, probes, and allocations.
#[derive(Default)]
pub(super) struct LegacyOutlineAllocator {
    /// Names already handed out.
    used: HashSet<String>,
    /// Next suffix per trimmed stem.
    next_suffix: std::collections::HashMap<String, usize>,
    /// Count of raw-base membership checks.
    base_probes: usize,
    /// Candidate probes over the suffix sequence.
    suffix_probes: usize,
}

impl LegacyOutlineAllocator {
    /// Allocate the legacy row label for `base` and record both probe
    /// counters.
    pub(super) fn allocate(&mut self, base: &str) -> String {
        self.base_probes += 1;
        if self.used.insert(base.to_owned()) {
            return base.to_owned();
        }
        let stem = base.trim_end_matches('_').to_owned();
        let mut suffix = self.next_suffix.get(&stem).copied().unwrap_or(2);
        loop {
            let candidate = format!("{stem}_{suffix}");
            self.suffix_probes += 1;
            suffix += 1;
            if self.used.insert(candidate.clone()) {
                self.next_suffix.insert(stem, suffix);
                return candidate;
            }
        }
    }

    /// Raw-base membership checks performed so far.
    pub(super) fn base_probes(&self) -> usize { self.base_probes }

    /// Suffix-candidate membership checks performed so far.
    pub(super) fn suffix_probes(&self) -> usize { self.suffix_probes }
}

/// One name-allocation policy expressed as initial suffix plus stem rule.
#[derive(Clone, Copy)]
pub(super) struct Policy {
    /// Human-readable policy name used in assertion messages.
    pub(super) name: &'static str,
    /// First suffix the adapter probes on collision.
    pub(super) initial: usize,
    /// Whether the collision stem drops trailing underscores.
    pub(super) drops_trailing_underscores: bool,
    /// Whether the adapter is the scenario builder or the outline-row builder.
    pub(super) is_scenario: bool,
}

impl Policy {
    /// Allocate through the production adapter for this policy.
    pub(super) fn adapter(self, max_suffix: usize) -> Adapter {
        if self.is_scenario {
            Adapter::Scenario(scenario_with_ceiling(max_suffix))
        } else {
            Adapter::Outline(outline_with_ceiling(max_suffix))
        }
    }

    /// Derive the collision stem as the production adapter does.
    pub(super) fn stem(self, raw: &str) -> &str {
        if self.drops_trailing_underscores {
            raw.trim_end_matches('_')
        } else {
            raw
        }
    }
}

/// Scenario identifier policy: suffix `_1`, stem kept verbatim.
pub(super) const SCENARIO: Policy = Policy {
    name: "scenario",
    initial: 1,
    drops_trailing_underscores: false,
    is_scenario: true,
};

/// Outline row-label policy: suffix `_2`, stem trims trailing underscores.
pub(super) const OUTLINE: Policy = Policy {
    name: "outline",
    initial: 2,
    drops_trailing_underscores: true,
    is_scenario: false,
};

/// Either production adapter, so one test body can drive both policies.
pub(super) enum Adapter {
    /// Scenario identifier namespace.
    Scenario(ScenarioNameAllocator),
    /// Outline row-label namespace.
    Outline(OutlineRowNameAllocator),
}

impl Adapter {
    /// Allocate through the wrapped adapter.
    pub(super) fn allocate(&mut self, raw: &str) -> Result<String, NameAllocationError> {
        match self {
            Self::Scenario(inner) => inner.allocate(raw),
            Self::Outline(inner) => inner.allocate(raw),
        }
    }
}

/// A slow reference allocator whose search restarts at `initial` on every call.
#[derive(Default)]
pub(super) struct FirstFreeOracle {
    /// Names already allocated or reserved.
    used: HashSet<String>,
}

impl FirstFreeOracle {
    /// Allocate the first free name for `raw` at or below `cap`.
    pub(super) fn allocate(&mut self, policy: Policy, raw: &str, cap: usize) -> Option<String> {
        if !self.used.contains(raw) {
            self.used.insert(raw.to_owned());
            return Some(raw.to_owned());
        }
        let stem = policy.stem(raw);
        for suffix in policy.initial..=cap {
            let candidate = format!("{stem}_{suffix}");
            if !self.used.contains(&candidate) {
                self.used.insert(candidate.clone());
                return Some(candidate);
            }
        }
        None
    }
}

/// Typical feature base names used by the probe and allocation measurements.
pub(super) const TYPICAL_BASES: [&str; 6] = [
    "billing_pay",
    "billing_late_fees_pay",
    "billing_late_pay",
    "cart_checkout",
    "cart_checkout_total",
    "account_sign_in",
];

/// Typical feature requests: each base requested twice, producing one
/// collision per base.
pub(super) fn typical_requests() -> Vec<String> {
    let mut requests = Vec::with_capacity(TYPICAL_BASES.len() * 2);
    for base in TYPICAL_BASES {
        requests.push(base.to_owned());
        requests.push(base.to_owned());
    }
    requests
}

/// Mixed request sequence: literal suffixes occupying the early collision
/// range, repeated identical names, and typical feature bases.
pub(super) fn mixed_requests(initial: usize) -> Vec<String> {
    let mut requests: Vec<String> = (initial..initial + 50)
        .map(|suffix| format!("same_{suffix}"))
        .collect();
    requests.extend(std::iter::repeat_n("same".to_owned(), 400));
    requests.extend(typical_requests());
    requests
}

/// One raw base name together with how many times it is requested.
#[derive(Debug)]
pub(super) struct Request {
    /// Raw base passed to the allocator.
    pub(super) raw: String,
    /// Number of consecutive allocations for this raw base.
    pub(super) repeats: u8,
}

/// Generators for raw names that exercise keywords, digits, non-ASCII text,
/// literal numeric suffixes, and the empty string.
pub(super) fn raw_name() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("same".to_owned()),
        Just("Same".to_owned()),
        Just("same_2".to_owned()),
        Just("same_3".to_owned()),
        Just("type".to_owned()),
        Just("gen".to_owned()),
        Just("5".to_owned()),
        Just("row".to_owned()),
        "[a-z]{0,3}".prop_map(|text| text),
        "[A-Za-z0-9_]{0,5}".prop_map(|text| text),
        "\\PC{0,3}".prop_map(|text| text),
        any::<u8>().prop_map(|byte| format!("same_{byte}")),
    ]
    .prop_map(|text| text.to_ascii_lowercase())
}

/// A generated request with one to three repeats.
pub(super) fn request() -> impl Strategy<Value = Request> {
    (raw_name(), 1u8..4).prop_map(|(raw, repeats)| Request { raw, repeats })
}

/// Build a scenario adapter and assert its requested suffix ceiling.
pub(super) fn scenario_with_ceiling(max_suffix: usize) -> ScenarioNameAllocator {
    let allocator = ScenarioNameAllocator::with_max_suffix(max_suffix);
    assert_eq!(
        allocator.max_suffix(),
        max_suffix,
        "scenario with_max_suffix must retain the requested ceiling",
    );
    allocator
}

/// Build an outline-row adapter and assert its requested suffix ceiling.
pub(super) fn outline_with_ceiling(max_suffix: usize) -> OutlineRowNameAllocator {
    let allocator = OutlineRowNameAllocator::with_max_suffix(max_suffix);
    assert_eq!(
        allocator.max_suffix(),
        max_suffix,
        "outline with_max_suffix must retain the requested ceiling",
    );
    allocator
}
