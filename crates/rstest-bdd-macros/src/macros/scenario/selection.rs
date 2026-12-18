//! Scenario selection for the `#[scenario]` macro.
//!
//! Resolves the `index`/`name` selectors and optional tag filter against a
//! parsed feature, producing the scenario to bind or a compile-time
//! diagnostic explaining why nothing matched.

use proc_macro2::{Span, TokenStream};

use super::{ScenarioLookup, args::ScenarioSelector};
use crate::parsing::feature::{
    ScenarioData,
    extract_scenario_steps,
    scenario_view::{iter_scenarios, scenario_count},
};

/// Provides the internal `ensure_feature_not_empty` operation.
pub(super) fn ensure_feature_not_empty(
    path_lit: &syn::LitStr,
    feature: &gherkin::Feature,
) -> Result<(), syn::Error> {
    if scenario_count(feature) == 0 {
        let msg = format!("feature `{}` contains no scenarios", path_lit.value());
        Err(syn::Error::new(path_lit.span(), msg))
    } else {
        Ok(())
    }
}

/// Provides the internal `resolve_candidate_indices` operation.
pub(super) fn resolve_candidate_indices(
    selector: Option<&ScenarioSelector>,
    feature: &gherkin::Feature,
    _path_lit: &syn::LitStr,
) -> Result<Vec<usize>, syn::Error> {
    match selector {
        Some(ScenarioSelector::Index { value, span }) => {
            resolve_index_selector(*value, *span, feature)
        }
        Some(ScenarioSelector::Name { value, span }) => {
            let idx = find_scenario_by_name(feature, value, *span)?;
            Ok(vec![idx])
        }
        None => Ok((0..scenario_count(feature)).collect()),
    }
}

/// Validate an explicit `index` selector against the flattened case count.
fn resolve_index_selector(
    value: usize,
    span: Span,
    feature: &gherkin::Feature,
) -> Result<Vec<usize>, syn::Error> {
    if value >= scenario_count(feature) {
        let count = scenario_count(feature);
        let message = format!("scenario index out of range: {value} (available: {count})");
        Err(syn::Error::new(span, message))
    } else {
        Ok(vec![value])
    }
}

/// Ensure a selected handwritten outline can produce a test or is the narrow
/// compatibility case pinned by `#1026`.
///
/// A placeholder-free outline whose only blocks are header-only keeps the
/// regular single-test shape. Any other empty outline would otherwise fall
/// through to that same shape with no case values, so it is rejected with a
/// named diagnostic before a signature or body is generated.
pub(super) fn ensure_selected_outline_has_cases(
    data: &ScenarioData,
    path_lit: &syn::LitStr,
) -> Result<(), TokenStream> {
    let Some(examples) = data.examples.as_ref() else {
        return Ok(());
    };
    if examples.has_cases() {
        return Ok(());
    }
    // The merged #1026 compile-pass fixture pins exactly one placeholder-free,
    // header-only block to the regular single-test shape. Do not widen this to
    // tableless or multi-block empty outlines, and never apply it to `scenarios!`.
    let is_placeholder_free_header_only = examples.blocks.len() == 1
        && examples
            .blocks
            .iter()
            .all(|block| !block.headers.is_empty() && block.rows.is_empty())
        && !data.references_example_headers();
    if is_placeholder_free_header_only {
        return Ok(());
    }
    let message = format!(
        "Examples for scenario '{}' contain no data rows; add at least one data row to an Examples block",
        data.name,
    );
    Err(syn::Error::new(path_lit.span(), message).into_compile_error())
}

/// Provides the internal `select_scenario` operation.
pub(super) fn select_scenario(
    lookup: ScenarioLookup<'_>,
    selector: Option<&ScenarioSelector>,
    path_lit: &syn::LitStr,
) -> Result<ScenarioData, TokenStream> {
    let mut examined_tag_sets: Vec<Vec<String>> = Vec::new();

    for &idx in lookup.candidate_indices {
        let mut data = extract_scenario_steps(lookup.feature, Some(idx))?;
        let matches = lookup
            .tag_filter
            .is_none_or(|filter| data.filter_by_tags(&filter.expr));
        if matches {
            return Ok(data);
        }
        if lookup.tag_filter.is_some() {
            // Preserve the feature + scenario tags that callers evaluated so the
            // eventual diagnostic can explain which annotations were available.
            examined_tag_sets.push(data.tags.clone());
        }
    }

    lookup.tag_filter.map_or_else(
        || {
            debug_assert!(
                lookup.candidate_indices.is_empty(),
                "expected default scenario selection to succeed when no tag filter is provided",
            );
            // This branch should be unreachable in practice because
            // `ensure_feature_not_empty` guards empty features. Emit a specific
            // diagnostic if it ever triggers so consumers know the macro input
            // lacked scenarios.
            let message = format!("feature `{}` contains no scenarios", path_lit.value());
            Err(syn::Error::new(path_lit.span(), message).into_compile_error())
        },
        |filter| {
            let available_clause = format_available_tags(&examined_tag_sets);
            let message = match selector {
                Some(ScenarioSelector::Index { value, .. }) => {
                    format!(
                        "scenario at index {} does not match tag expression `{}`; {}",
                        value, filter.raw, available_clause
                    )
                }
                Some(ScenarioSelector::Name { value, .. }) => {
                    format!(
                        "scenario named \"{value}\" does not match tag expression `{}`; {}",
                        filter.raw, available_clause
                    )
                }
                None => format!(
                    "no scenarios matched tag expression `{}`; {}",
                    filter.raw, available_clause
                ),
            };
            Err(syn::Error::new(filter.span, message).into_compile_error())
        },
    )
}

/// Provides the internal `format_available_tags` operation.
fn format_available_tags(tag_sets: &[Vec<String>]) -> String {
    // Multiple scenarios can feed the diagnostic when no selector is supplied;
    // serialize each tag set separately so callers can still spot gaps without
    // losing the original grouping.
    if tag_sets.is_empty() {
        return "available tags: <none>".to_owned();
    }

    let formatted_sets: Vec<String> = tag_sets
        .iter()
        .map(|tags| {
            if tags.is_empty() {
                "<none>".to_owned()
            } else {
                tags.join(", ")
            }
        })
        .collect();

    format!("available tags: {}", formatted_sets.join("; "))
}

/// Provides the internal `find_scenario_by_name` operation.
fn find_scenario_by_name(
    feature: &gherkin::Feature,
    name: &str,
    span: Span,
) -> Result<usize, syn::Error> {
    let mut matches = iter_scenarios(feature)
        .enumerate()
        .map(|(idx, entry)| (idx, entry.scenario()))
        .filter(|(_, scenario)| scenario.name == name);

    match matches.next() {
        None => Err(scenario_not_found_error(feature, name, span)),
        Some((idx, scenario)) => {
            let rest: Vec<(usize, &gherkin::Scenario)> = matches.collect();
            if rest.is_empty() {
                Ok(idx)
            } else {
                let mut all = Vec::with_capacity(rest.len() + 1);
                all.push((idx, scenario));
                all.extend(rest);
                Err(ambiguous_scenario_error(name, &all, span))
            }
        }
    }
}

/// Build the diagnostic for a scenario name that matched nothing.
fn scenario_not_found_error(feature: &gherkin::Feature, name: &str, span: Span) -> syn::Error {
    let available: Vec<String> = iter_scenarios(feature)
        .map(|entry| format!("\"{}\"", entry.scenario().name))
        .collect();
    let message = if available.is_empty() {
        format!("scenario named \"{name}\" not found; feature contains no scenarios")
    } else {
        let options = available.join(", ");
        format!("scenario named \"{name}\" not found; available titles: {options}")
    };
    syn::Error::new(span, message)
}

/// Build the diagnostic for a scenario name shared by several scenarios.
fn ambiguous_scenario_error(
    name: &str,
    matches: &[(usize, &gherkin::Scenario)],
    span: Span,
) -> syn::Error {
    let indexes = matches
        .iter()
        .map(|(index, _)| index.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let lines = matches
        .iter()
        .map(|(_, matched_scenario)| matched_scenario.position.line.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let message = format!(
        "found multiple scenarios named \"{name}\"; use the `index` selector to disambiguate (matching indexes: {indexes}; lines: {lines})",
    );
    syn::Error::new(span, message)
}

#[cfg(test)]
mod tests {
    //! Unit tests for scenario-name resolution and selection diagnostics.

    use gherkin::{Feature, GherkinEnv};
    use proc_macro2::Span;
    use rstest::rstest;

    use super::{
        ensure_feature_not_empty,
        find_scenario_by_name,
        format_available_tags,
        scenario_not_found_error,
    };

    const TWO_SCENARIOS: &str = concat!(
        "Feature: demo\n",
        " Scenario: first\n",
        "   Given a step\n",
        " Scenario: second\n",
        "   Given a step\n",
    );

    const DUPLICATE_SCENARIOS: &str = concat!(
        "Feature: demo\n",
        " Scenario: twin\n",
        "   Given a step\n",
        " Scenario: twin\n",
        "   Given a step\n",
    );

    const WITH_RULE: &str = concat!(
        "Feature: demo\n",
        " Scenario: feature case\n",
        "   Given a step\n",
        " Rule: late fees\n",
        "   Scenario: rule case\n",
        "     Given a step\n",
    );

    const RULE_ONLY: &str = concat!(
        "Feature: demo\n",
        " Rule: late fees\n",
        "   Scenario: rule case\n",
        "     Given a step\n",
    );

    fn parse_feature(source: &str) -> Result<Feature, gherkin::ParseError> {
        Feature::parse(source, GherkinEnv::default())
    }

    #[test]
    fn finds_a_uniquely_named_scenario() {
        let feature = parse_feature(TWO_SCENARIOS).expect("test setup should succeed");
        let index = find_scenario_by_name(&feature, "second", Span::call_site())
            .expect("uniquely named scenario should resolve");
        assert_eq!(index, 1);
    }

    #[test]
    fn finds_a_rule_owned_scenario_by_name_after_feature_cases() {
        let feature = parse_feature(WITH_RULE).expect("test setup should succeed");
        let index = find_scenario_by_name(&feature, "rule case", Span::call_site())
            .expect("rule-owned scenario should resolve by name");
        assert_eq!(
            index, 1,
            "rule-owned cases must follow feature-level cases in the flattened order",
        );
    }

    #[test]
    fn rule_only_features_are_not_empty() {
        let feature = parse_feature(RULE_ONLY).expect("test setup should succeed");
        let path = syn::LitStr::new("rule_only.feature", Span::call_site());
        assert!(
            ensure_feature_not_empty(&path, &feature).is_ok(),
            "a feature whose only scenario is rule-owned must not be rejected as empty",
        );
    }

    #[rstest]
    #[case::missing_name(
        TWO_SCENARIOS,
        "third",
        [
            "scenario named \"third\" not found",
            "available titles: \"first\", \"second\"",
        ],
    )]
    #[case::duplicate_name(
        DUPLICATE_SCENARIOS,
        "twin",
        [
            "found multiple scenarios named \"twin\"",
            "matching indexes: 0, 1",
        ],
    )]
    fn rejected_scenario_names_produce_relevant_diagnostics(
        #[case] source: &str,
        #[case] scenario_name: &str,
        #[case] expected_fragments: [&str; 2],
    ) -> Result<(), gherkin::ParseError> {
        let feature = parse_feature(source)?;
        let Err(err) = find_scenario_by_name(&feature, scenario_name, Span::call_site()) else {
            panic!("scenario name should be rejected");
        };
        let message = err.to_string();
        for expected_fragment in expected_fragments {
            assert!(
                message.contains(expected_fragment),
                "diagnostic should contain {expected_fragment:?}: {message}"
            );
        }
        Ok(())
    }

    #[test]
    fn missing_name_diagnostic_notes_empty_features() {
        let feature = parse_feature("Feature: demo\n").expect("test setup should succeed");
        let message = scenario_not_found_error(&feature, "any", Span::call_site()).to_string();
        assert!(
            message.contains("feature contains no scenarios"),
            "diagnostic should note the empty feature: {message}"
        );
    }

    #[test]
    fn available_tags_placeholder_covers_no_examined_scenarios() {
        assert_eq!(format_available_tags(&[]), "available tags: <none>");
    }

    #[test]
    fn available_tags_serialize_each_examined_set() {
        let tag_sets = vec![vec!["@fast".to_owned(), "@ui".to_owned()], Vec::new()];
        assert_eq!(
            format_available_tags(&tag_sets),
            "available tags: @fast, @ui; <none>"
        );
    }
}
