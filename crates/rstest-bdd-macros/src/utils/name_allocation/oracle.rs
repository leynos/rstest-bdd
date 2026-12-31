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
