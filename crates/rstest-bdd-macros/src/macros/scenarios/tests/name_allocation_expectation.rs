//! Slow first-free oracle and expected allocation order for the `scenarios!`
//! name-allocation property tests.
//!
//! This module stays independent of the production allocator: it re-derives
//! the documented base names, applies the finite tag-filter vocabulary, and
//! models the two-phase reservation and emission order.

use std::collections::HashSet;

use crate::utils::ident::sanitize_ident;

/// One generated scenario case: its title and tags.
pub(super) type GeneratedCase = (String, Vec<String>);

/// One generated feature file: its stem, feature-level cases, and optional
/// named rule with its rule-owned cases.
pub(super) type GeneratedFeature = (
    String,
    Vec<GeneratedCase>,
    Option<(String, Vec<GeneratedCase>)>,
);

/// A slow first-free allocator that restarts at suffix `1` on every call.
#[derive(Default)]
struct FirstFreeOracle {
    /// Names handed out or reserved so far.
    used: HashSet<String>,
}

impl FirstFreeOracle {
    /// Reserve `raw` or mint the first free `{raw}_suffix`.
    fn allocate(&mut self, raw: &str) -> String {
        if self.used.insert(raw.to_owned()) {
            return raw.to_owned();
        }
        let mut suffix = 1usize;
        loop {
            let candidate = format!("{raw}_{suffix}");
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
            suffix += 1;
        }
    }
}

/// Derive the scenario base name independently of the production helper.
fn oracle_base(stem: &str, rule: Option<&str>, scenario: &str) -> String {
    let scenario = sanitize_ident(scenario);
    rule.map_or_else(
        || format!("{stem}_{scenario}"),
        |rule| format!("{stem}_{}_{scenario}", sanitize_ident(rule)),
    )
}

/// Tag filters the property asks production to apply.
pub(super) const FILTERS: [Option<&str>; 6] = [
    None,
    Some("@keep"),
    Some("@drop"),
    Some("not @drop"),
    Some("@keep and @drop"),
    Some("@keep or @drop"),
];

/// Evaluate one of the finite property filters independently of production.
pub(super) fn matches_filter(tags: &[String], filter: Option<&str>) -> bool {
    let has = |tag: &str| tags.iter().any(|candidate| candidate == tag);
    match filter {
        None => true,
        Some("@keep") => has("@keep"),
        Some("@drop") => has("@drop"),
        Some("not @drop") => !has("@drop"),
        Some("@keep and @drop") => has("@keep") && has("@drop"),
        Some("@keep or @drop") => has("@keep") || has("@drop"),
        Some(other) => panic!("unexpected test filter `{other}`"),
    }
}

/// One scenario case together with the feature file and title that own it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct OwnedCase {
    /// Feature stem whose file declares the case.
    pub(super) feature: String,
    /// Scenario title as written in the generated fixture.
    pub(super) title: String,
    /// Generated test identifier the oracle expects for this case.
    pub(super) name: String,
}

/// Sort features by stem, matching the production traversal order.
fn ordered_features(features: &[GeneratedFeature]) -> Vec<&GeneratedFeature> {
    let mut ordered: Vec<&GeneratedFeature> = features.iter().collect();
    ordered.sort_by(|left, right| left.0.cmp(&right.0));
    ordered
}

/// Reserve matching feature-level case names before any rule-owned name.
fn reserved_feature_level_names(
    ordered: &[&GeneratedFeature],
    filter: Option<&str>,
) -> (FirstFreeOracle, Vec<(String, usize, String)>) {
    let mut oracle = FirstFreeOracle::default();
    let mut reserved = Vec::new();
    for (stem, feature_cases, _) in ordered {
        for (index, (title, tags)) in feature_cases.iter().enumerate() {
            if matches_filter(tags, filter) {
                let name = oracle.allocate(&oracle_base(stem, None, title));
                reserved.push(((*stem).clone(), index, name));
            }
        }
    }
    (oracle, reserved)
}

/// Look up the name reserved for one matching feature-level case.
fn reserved_name<'a>(reserved: &'a [(String, usize, String)], stem: &str, index: usize) -> &'a str {
    reserved
        .iter()
        .find(|(reserved_stem, reserved_index, _)| {
            reserved_stem == stem && *reserved_index == index
        })
        .map(|(_, _, name)| name.as_str())
        .expect("every matching feature-level case must be reserved")
}

/// Emit the matching feature-level cases for one feature.
fn feature_level_cases(
    stem: &str,
    feature_cases: &[GeneratedCase],
    filter: Option<&str>,
    reserved: &[(String, usize, String)],
) -> Vec<OwnedCase> {
    feature_cases
        .iter()
        .enumerate()
        .filter(|(_, (_, tags))| matches_filter(tags, filter))
        .map(|(index, (title, _))| OwnedCase {
            feature: stem.to_owned(),
            title: title.clone(),
            name: reserved_name(reserved, stem, index).to_owned(),
        })
        .collect()
}

/// Emit and allocate the matching rule-owned cases for one feature.
fn rule_cases(
    stem: &str,
    rule: Option<&(String, Vec<GeneratedCase>)>,
    filter: Option<&str>,
    oracle: &mut FirstFreeOracle,
) -> Vec<OwnedCase> {
    let Some((rule_name, rule_cases)) = rule else {
        return Vec::new();
    };
    rule_cases
        .iter()
        .filter(|(_, tags)| matches_filter(tags, filter))
        .map(|(title, _)| OwnedCase {
            feature: stem.to_owned(),
            title: title.clone(),
            name: oracle.allocate(&oracle_base(stem, Some(rule_name), title)),
        })
        .collect()
}

/// The ordered cases the oracle expects for one expansion.
///
/// Reservation runs over features in sorted stem order, reserving only
/// matching feature-level cases. Generation then walks features in sorted
/// order, emitting matching feature-level cases (using the reserved name) and
/// matching rule-owned cases (allocating in source order).
pub(super) fn expected_owned_cases(
    features: &[GeneratedFeature],
    filter: Option<&str>,
) -> Vec<OwnedCase> {
    let ordered = ordered_features(features);
    let (mut oracle, reserved) = reserved_feature_level_names(&ordered, filter);
    let mut expected = Vec::new();
    for (stem, feature_cases, rule) in &ordered {
        expected.extend(feature_level_cases(stem, feature_cases, filter, &reserved));
        expected.extend(rule_cases(stem, rule.as_ref(), filter, &mut oracle));
    }
    expected
}
