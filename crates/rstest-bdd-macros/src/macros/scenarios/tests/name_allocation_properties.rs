//! Entry-point property tests for `scenarios!` test-name allocation.
//!
//! Each generated property writes feature files into a temporary directory,
//! expands the directory through `expand_scenarios_tokens` with a generated
//! tag filter, extracts each generated test's function name, owning feature
//! path, and scenario title from the token text, and compares the ordered
//! sequence against an independent first-free oracle over the documented
//! scenario rules: sanitized feature stem, optional rule qualification,
//! suffixes starting at `_1`, expansion-wide feature-level reservation before
//! rule-owned names, tag filtering, and distinct feature namespaces.
//!
//! The generated features share one rule block so every case follows the
//! same production path the reservation pass exercises: feature-level cases
//! are reserved across all files first, then rule-owned names are allocated in
//! sorted file order.

use std::{fmt::Write as _, fs, path::Path};

use proc_macro2::Span;
use proptest::prelude::*;
use rstest_bdd_policy::RuntimeMode;
use syn::LitStr;
use tempfile::TempDir;

use super::{
    super::{expand_scenarios_tokens, macro_args::ScenariosArgs},
    name_allocation_expectation::{
        FILTERS,
        GeneratedCase,
        GeneratedFeature,
        OwnedCase,
        expected_owned_cases,
    },
};
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{clear_registered_steps_for_tests, register_step},
};

/// Restores the step registry after a compile-time-validation test.
#[cfg(feature = "compile-time-validation")]
struct RegistryGuard;

#[cfg(feature = "compile-time-validation")]
impl Drop for RegistryGuard {
    fn drop(&mut self) { clear_registered_steps_for_tests(); }
}

/// Register the fixture's single step when compile-time validation is active.
#[cfg(feature = "compile-time-validation")]
fn register_fixture_step() -> RegistryGuard {
    clear_registered_steps_for_tests();
    register_step(
        StepKeyword::Given,
        &LitStr::new("the system works", Span::call_site()),
    );
    RegistryGuard
}

/// Render one case as a Gherkin scenario at `indent`.
fn render_case(case: &GeneratedCase, indent: &str) -> String {
    let (title, tags) = case;
    let mut text = String::new();
    if !tags.is_empty() {
        let _ = writeln!(text, "{indent}{}", tags.join(" "));
    }
    let _ = writeln!(text, "{indent}Scenario: {title}");
    let _ = writeln!(text, "{indent}  Given the system works");
    text
}

/// Render one feature file into Gherkin text.
fn render_feature(feature: &GeneratedFeature) -> String {
    let (stem, feature_cases, rule) = feature;
    let mut text = format!("Feature: {stem}\n");
    for case in feature_cases {
        text.push_str(&render_case(case, ""));
    }
    if let Some((rule_name, rule_cases)) = rule {
        let _ = writeln!(text, "Rule: {rule_name}");
        for case in rule_cases {
            text.push_str(&render_case(case, "  "));
        }
    }
    text
}

/// Generate a valid scenario title.
fn title_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("Pay".to_owned()),
        Just("Shared case".to_owned()),
        Just("5 apples".to_owned()),
        Just("type".to_owned()),
        Just("Crème brûlée".to_owned()),
        Just("Pay invoice".to_owned()),
    ]
}

/// Generate tags from the finite vocabulary.
fn tags_strategy() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec(
        prop_oneof![Just("@keep".to_owned()), Just("@drop".to_owned())],
        0..3,
    )
}

/// Generate a non-empty list of cases.
fn cases_strategy() -> impl Strategy<Value = Vec<GeneratedCase>> {
    proptest::collection::vec((title_strategy(), tags_strategy()), 1..4)
}

/// Generate an optional rule name paired with its rule-owned cases.
fn rule_strategy() -> impl Strategy<Value = Option<(String, Vec<GeneratedCase>)>> {
    let names = prop_oneof![
        Just("Late".to_owned()),
        Just("Late fees".to_owned()),
        Just("type".to_owned()),
    ];
    prop_oneof![Just(None), (names, cases_strategy()).prop_map(Some),]
}

/// Generate one filter plus a feature list for the differential property.
fn filtered_features_strategy()
-> impl Strategy<Value = (Option<&'static str>, Vec<GeneratedFeature>)> {
    (
        proptest::sample::select(FILTERS.to_vec()),
        features_strategy(),
    )
}

/// The feature-file stems a generated expansion may use.
const STEMS: [&str; 3] = ["billing", "billing_late", "billing_extra"];

/// Generate one feature without its stem; the caller assigns a unique stem.
fn feature_body_strategy()
-> impl Strategy<Value = (Vec<GeneratedCase>, Option<(String, Vec<GeneratedCase>)>)> {
    (cases_strategy(), rule_strategy())
}

/// Generate a list of features with distinct stems so filenames stay unique.
fn features_strategy() -> impl Strategy<Value = Vec<GeneratedFeature>> {
    proptest::collection::vec(feature_body_strategy(), 1..4).prop_map(|bodies| {
        bodies
            .into_iter()
            .enumerate()
            .map(|(index, (cases, rule))| {
                let stem = STEMS
                    .get(index)
                    .copied()
                    .unwrap_or("billing_extra")
                    .to_owned();
                (stem, cases, rule)
            })
            .collect()
    })
}

/// Build a temporary feature directory containing the generated features.
fn write_fixtures(features: &[GeneratedFeature]) -> Result<TempDir, String> {
    let temp =
        tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).map_err(|error| error.to_string())?;
    for feature in features {
        let (stem, ..) = feature;
        let path = temp.path().join(format!("{stem}.feature"));
        fs::write(path, render_feature(feature)).map_err(|error| error.to_string())?;
    }
    Ok(temp)
}

/// Expand a feature directory with an optional tag filter.
fn expand(dir: &Path, filter: Option<&str>) -> String {
    let args = ScenariosArgs {
        dir: LitStr::new(&dir.display().to_string(), Span::call_site()),
        tag_filter: filter.map(|text| LitStr::new(text, Span::call_site())),
        fixtures: Vec::new(),
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
        libraries: None,
    };
    expand_scenarios_tokens(args).to_string()
}

/// Map each generated function name to the feature file and scenario title
/// its body embeds, preserving generated token order.
///
/// The generated body declares `__RSTEST_BDD_FEATURE_PATH` and binds
/// `__rstest_bdd_scenario_name` as string literals, so both the feature
/// association and the scenario identity are observable at the token
/// boundary.
fn generated_associations(tokens: &str) -> Vec<(String, String, String)> {
    let marker = "[rstest :: rstest] fn ";
    let mut associations = Vec::new();
    let mut rest = tokens;
    while let Some((_, after)) = rest.split_once(marker) {
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let (name, tail) = after.split_at(end);
        let body = tail.split_once(marker).map_or(tail, |(body, _)| body);
        let feature = body
            .split_once("__RSTEST_BDD_FEATURE_PATH : & str = \"")
            .and_then(|(_, remainder)| remainder.split_once('"'))
            .map(|(path, _)| path.to_owned())
            .unwrap_or_default();
        let title = body
            .split_once("let __rstest_bdd_scenario_name : & 'static str = \"")
            .and_then(|(_, remainder)| remainder.split_once('"'))
            .map(|(title, _)| title.to_owned())
            .unwrap_or_default();
        associations.push((feature, title, name.to_owned()));
        rest = tail;
    }
    associations
}

/// The feature path a generated test body embeds, reduced to its file name.
/// The generated literal is absolute, so compare only the file name.
fn feature_file_key(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map_or_else(|| path.display().to_string(), str::to_owned)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Expansion produces exactly the oracle's names, associated with the
    /// right feature and scenario title, for colliding titles, rules,
    /// keywords, numeric prefixes, and generated tag filters across feature
    /// files.
    #[test]
    #[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
    fn expansion_matches_the_slow_first_free_oracle(
        (filter, features) in filtered_features_strategy(),
    ) {
        #[cfg(feature = "compile-time-validation")]
        let _guard = register_fixture_step();
        let temp = write_fixtures(&features).expect("fixture directory should be writable");
        let tokens = expand(temp.path(), filter);
        let expected = expected_owned_cases(&features, filter);
        let all_filtered =
            tokens.contains("compile_error") && tokens.contains("no scenarios matched");
        prop_assert!(
            !tokens.contains("compile_error") || all_filtered,
            "generated features must expand or report an all-filtered expansion for filter {filter:?}: {tokens}",
        );
        if all_filtered {
            prop_assert!(
                expected.is_empty(),
                "an all-filtered expansion must agree with an empty oracle expectation; expected cases: {expected:?}",
            );
            prop_assert!(
                generated_associations(&tokens).is_empty(),
                "an all-filtered expansion must emit no tests",
            );
            return Ok(());
        }
        let actual: Vec<OwnedCase> = generated_associations(&tokens)
            .into_iter()
            .map(|(feature, title, name)| OwnedCase {
                feature: feature_file_key(Path::new(&feature)),
                title,
                name,
            })
            .collect();
        prop_assert_eq!(
            actual,
            expected,
            "generated names must match the first-free oracle in identity order for filter {:?}",
            filter,
        );
    }
}
