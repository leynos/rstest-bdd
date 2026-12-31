//! Entry-point property tests for `scenarios!` test-name allocation.
//!
//! Each generated property writes feature files into a temporary directory,
//! expands the directory through `expand_scenarios_tokens`, extracts the
//! generated test function names from the token text, and compares the
//! complete sequence against an independent first-free oracle over the
//! documented scenario rules: sanitized feature stem, optional rule
//! qualification, suffixes starting at `_1`, expansion-wide feature-level
//! reservation before rule-owned names, and distinct feature namespaces.
//!
//! The generated features share one rule block so every case follows the
//! same production path the reservation pass exercises: feature-level cases
//! are reserved across all files first, then rule-owned names are allocated in
//! sorted file order.

use std::{collections::HashSet, fmt::Write as _, fs, path::Path};

use proc_macro2::Span;
use proptest::prelude::*;
use rstest_bdd_policy::RuntimeMode;
use syn::LitStr;
use tempfile::TempDir;

use super::super::{expand_scenarios_tokens, macro_args::ScenariosArgs};
use crate::utils::ident::sanitize_ident;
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

/// One generated scenario case: its title and tags.
type GeneratedCase = (String, Vec<String>);

/// One generated feature file: its stem, feature-level cases, and optional
/// named rule with its rule-owned cases.
type GeneratedFeature = (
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

/// Expand a feature directory with no filter.
fn expand(dir: &Path) -> String {
    let args = ScenariosArgs {
        dir: LitStr::new(&dir.display().to_string(), Span::call_site()),
        tag_filter: None,
        fixtures: Vec::new(),
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
        libraries: None,
    };
    expand_scenarios_tokens(args).to_string()
}

/// One scenario case together with the feature file that owns it.
#[derive(Debug)]
struct OwnedCase {
    /// Feature stem whose file declares the case.
    feature: String,
    /// Generated test identifier the oracle expects for this case.
    name: String,
}

/// Map each generated function name to the feature file whose test body
/// embeds it. The generated body declares `__RSTEST_BDD_FEATURE_PATH` as a
/// string literal, so the association is observable at the token boundary.
fn generated_associations(tokens: &str) -> Vec<(String, String)> {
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
        associations.push((feature, name.to_owned()));
        rest = tail;
    }
    associations
}

/// Allocate the rule-owned cases of one feature, if it has a rule.
fn rule_owned_cases(
    oracle: &mut FirstFreeOracle,
    stem: &str,
    rule: Option<&(String, Vec<GeneratedCase>)>,
) -> Vec<OwnedCase> {
    let Some((rule_name, rule_cases)) = rule else {
        return Vec::new();
    };
    rule_cases
        .iter()
        .map(|(title, _)| OwnedCase {
            feature: stem.to_owned(),
            name: oracle.allocate(&oracle_base(stem, Some(rule_name), title)),
        })
        .collect()
}

/// The cases the oracle expects for one expansion, keyed by owning feature.
fn expected_owned_cases(features: &[GeneratedFeature]) -> Vec<OwnedCase> {
    // Production discovers feature files in sorted path order. Filenames are
    // `<stem>.feature`, so sorting by stem reproduces that order.
    let mut ordered: Vec<&GeneratedFeature> = features.iter().collect();
    ordered.sort_by(|left, right| left.0.cmp(&right.0));
    let mut oracle = FirstFreeOracle::default();
    // 1. Reserve every feature-level name across all files first.
    let mut cases = Vec::new();
    for (stem, feature_cases, _) in &ordered {
        cases.extend(feature_cases.iter().map(|(title, _)| OwnedCase {
            feature: (*stem).clone(),
            name: oracle.allocate(&oracle_base(stem, None, title)),
        }));
    }
    // 2. Then allocate rule-owned names in file and source order.
    for (stem, _, rule) in &ordered {
        cases.extend(rule_owned_cases(&mut oracle, stem, rule.as_ref()));
    }
    cases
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

    /// Expansion produces exactly the oracle's names for colliding titles,
    /// rules, keywords and numeric prefixes across feature files.
    #[test]
    #[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
    fn expansion_matches_the_slow_first_free_oracle(
        features in features_strategy(),
    ) {
        #[cfg(feature = "compile-time-validation")]
        let _guard = register_fixture_step();
        let temp = write_fixtures(&features).expect("fixture directory should be writable");
        let tokens = expand(temp.path());
        prop_assert!(
            !tokens.contains("compile_error"),
            "generated features must not produce compile errors: {tokens}",
        );
        let mut actual: Vec<(String, String)> = generated_associations(&tokens)
            .into_iter()
            .map(|(feature, name)| (feature_file_key(Path::new(&feature)), name))
            .collect();
        let mut expected: Vec<(String, String)> = expected_owned_cases(&features)
            .into_iter()
            .map(|case| (case.feature, case.name))
            .collect();
        actual.sort();
        expected.sort();
        prop_assert_eq!(
            actual,
            expected,
            "generated names must match the first-free oracle per owning feature",
        );
    }
}
