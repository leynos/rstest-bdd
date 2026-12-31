//! Name reservation for `scenarios!` expansions.
//!
//! Every feature file discovered by one `scenarios!` invocation shares a
//! single set of used test names. Rule-owned identifiers include the rule
//! name, so a rule case in one file can produce the same base name as a
//! feature-level case in another (for example, `billing.feature`'s
//! `Rule: Late` / `Scenario: Pay` and a feature-level `Scenario: Pay` in
//! `billing_late.feature`).
//!
//! Processing files in sorted order would let the earlier rule-owned name
//! claim the feature-level name, renaming an existing feature-level test with
//! a numeric suffix. This module reserves every feature-level name across the
//! whole expansion first, so rule-owned names can only take suffixes of their
//! own.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use proc_macro2::{Span, TokenStream as TokenStream2};

use crate::{
    parsing::{
        feature::{extract_scenario_steps, parse_and_load_feature, scenario_view::iter_scenarios},
        tags::TagExpression,
    },
    utils::{
        errors::error_to_tokens,
        ident::sanitize_ident,
        name_allocation::{NameAllocationError, ScenarioNameAllocator},
    },
};

/// Derive the undeduplicated test function name for a scenario.
///
/// A rule-owned case is qualified by its rule so two cases that share a title
/// (one feature-level, one rule-owned) keep distinct generated names. Names of
/// cases outside any rule are unchanged.
/// ```rust,ignore
/// assert_eq!(
///     scenario_test_base_name("billing", None, "Pay"),
///     "billing_pay",
///     "a feature-level name stays unqualified",
/// );
/// assert_eq!(
///     scenario_test_base_name("billing", Some("Late fees"), "Pay"),
///     "billing_late_fees_pay",
///     "a rule-owned name is qualified by its rule",
/// );
/// ```
pub(super) fn scenario_test_base_name(
    feature_stem: &str,
    rule_name: Option<&str>,
    scenario_name: &str,
) -> String {
    let scenario = sanitize_ident(scenario_name);
    rule_name.map_or_else(
        || format!("{feature_stem}_{scenario}"),
        |rule| format!("{feature_stem}_{}_{scenario}", sanitize_ident(rule)),
    )
}

/// Render an allocation failure as proc-macro error tokens.
///
/// Exhaustion is a configuration defect in the feature set (every suffix up
/// to `usize::MAX` is in use), so it is reported as a compile error rather
/// than allowed to wrap a counter.
pub(super) fn allocation_error_tokens(error: &NameAllocationError) -> TokenStream2 {
    error_to_tokens(&syn::Error::new(Span::call_site(), error.to_string()))
}

/// Resolve a discovered feature file to its manifest-relative path.
pub(super) fn manifest_relative_path(abs_path: &Path, manifest_dir: &Path) -> PathBuf {
    abs_path
        .strip_prefix(manifest_dir)
        .map_or_else(|_| abs_path.to_path_buf(), Path::to_path_buf)
}

/// Derive the sanitized feature-file stem used in generated identifiers.
pub(super) fn feature_stem(rel_path: &Path) -> String {
    sanitize_ident(
        rel_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("feature"),
    )
}

/// The per-feature context shared by every feature-level reservation.
struct FeatureReservation<'a> {
    /// Parsed feature whose entries are reserved.
    feature: &'a gherkin::Feature,
    /// Sanitized feature stem used in generated names.
    stem: &'a str,
    /// Optional tag expression deciding which entries reserve a name.
    tag_filter: Option<&'a TagExpression>,
}

impl FeatureReservation<'_> {
    /// Reserve the feature-level name of one scenario entry.
    ///
    /// Rule-owned entries, entries whose steps cannot be extracted, and entries
    /// excluded by `tag_filter` reserve nothing and return `Ok(None)`. A
    /// matching feature-level entry allocates its base name and returns the
    /// reserved name.
    fn reserve_entry(
        &self,
        index: usize,
        names: &mut ScenarioNameAllocator,
    ) -> Result<Option<String>, TokenStream2> {
        let Some(entry) = iter_scenarios(self.feature).nth(index) else {
            return Ok(None);
        };
        if entry.rule_name().is_some() {
            return Ok(None);
        }
        let Ok(mut data) = extract_scenario_steps(self.feature, Some(index)) else {
            return Ok(None);
        };
        let matches = self
            .tag_filter
            .is_none_or(|filter| data.filter_by_tags(filter));
        if !matches {
            return Ok(None);
        }
        let base = scenario_test_base_name(self.stem, None, &entry.scenario().name);
        names
            .allocate(&base)
            .map(Some)
            .map_err(|error| allocation_error_tokens(&error))
    }
}

/// Reserve every feature-level test name before rule-owned names are assigned.
///
/// Returns the reserved name for each feature-level case, keyed by the
/// feature's manifest-relative path and ordered by flattened case index.
/// Rule-owned entries are `None`; their names are deduplicated during
/// generation, after this reservation. A case excluded by the tag filter also
/// reserves nothing, preserving names when a filter removes it. A feature that
/// fails to parse is skipped here because the generation pass reports its
/// error.
///
/// # Errors
///
/// Returns proc-macro error tokens when a feature-level name cannot be
/// allocated because its suffix space is exhausted.
pub(super) fn reserve_feature_level_names(
    feature_paths: &[PathBuf],
    manifest_dir: &Path,
    tag_filter: Option<&TagExpression>,
    names: &mut ScenarioNameAllocator,
) -> Result<HashMap<PathBuf, Vec<Option<String>>>, TokenStream2> {
    let mut reserved = HashMap::new();
    for abs_path in feature_paths {
        let rel_path = manifest_relative_path(abs_path, manifest_dir);
        let Ok(entry) = parse_and_load_feature(rel_path.as_path()) else {
            continue;
        };
        let feature = &entry.feature;
        let stem = feature_stem(&rel_path);
        let reservation = FeatureReservation {
            feature,
            stem: &stem,
            tag_filter,
        };
        let entries = (0..iter_scenarios(feature).count())
            .map(|index| reservation.reserve_entry(index, names))
            .collect::<Result<Vec<_>, _>>()?;
        reserved.insert(rel_path, entries);
    }
    Ok(reserved)
}
