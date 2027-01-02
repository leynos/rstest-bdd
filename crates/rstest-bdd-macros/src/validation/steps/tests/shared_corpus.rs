//! Compile-time validation over the shared step-resolution corpus.
//!
//! The definitions, scenarios and expected outcomes live beside the runtime
//! corpus in `crates/rstest-bdd/tests/fixtures/step-resolution-corpus/`. This
//! test parses the corpus definitions directly and drives the production
//! scoped and global validation entry points for every table row, so strict
//! compile-time evidence and runtime execution read the same vocabulary.

use std::collections::HashMap;

use gherkin::{Feature, GherkinEnv};
use serial_test::serial;

use super::{
    super::*,
    support::{clear_registry, create_test_step},
};

/// Corpus source files embedded from the runtime fixture directory.
const STEPS: &str =
    include_str!("../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/steps.rs");
/// Shared tab-separated outcomes.
const OUTCOMES: &str =
    include_str!("../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/outcomes.tsv");
/// Scoped feature corpus.
const SCENARIOS: &str = include_str!(
    "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/scenarios.feature"
);
/// Global feature corpus.
const SCENARIOS_GLOBAL: &str = include_str!(
    "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/scenarios_global.feature"
);

#[path = "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/outcomes.rs"]
mod corpus_outcomes;

use corpus_outcomes::{CorpusOutcome, parse_outcomes};

/// Library selected by the scoped binding, in reversed declaration order.
const SCOPED_LIBRARIES: &[&str] = &["resolution_accounts", "resolution_filesystem"];
/// Global library label used by unscoped validation.
const GLOBAL_LIBRARY: &str = "rstest_bdd::global";

/// Extract the lexical library and step attributes from `steps.rs`.
fn parse_step_definitions() -> Result<Vec<(String, StepKeyword, String)>, syn::Error> {
    let file = syn::parse_file(STEPS)?;
    Ok(collect_definitions(&file.items, GLOBAL_LIBRARY))
}

/// Collect step attributes, descending into `#[step_library]` modules.
fn collect_definitions(items: &[syn::Item], library: &str) -> Vec<(String, StepKeyword, String)> {
    let mut definitions = Vec::new();
    for item in items {
        match item {
            syn::Item::Fn(function) => {
                if let Some((keyword, pattern)) = step_definition(function) {
                    definitions.push((library.to_owned(), keyword, pattern));
                }
            }
            syn::Item::Mod(module) => {
                let Some((_, nested)) = &module.content else {
                    continue;
                };
                let library = if is_step_library(&module.attrs) {
                    module.ident.to_string()
                } else {
                    library.to_owned()
                };
                definitions.extend(collect_definitions(nested, &library));
            }
            _ => {}
        }
    }
    definitions
}

/// Return whether a module carries a `#[step_library]` attribute.
fn is_step_library(attributes: &[syn::Attribute]) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.path().is_ident("step_library"))
}

/// Extract one `#[given]`, `#[when]`, or `#[then]` attribute literal.
fn step_definition(function: &syn::ItemFn) -> Option<(StepKeyword, String)> {
    function.attrs.iter().find_map(|attribute| {
        let keyword = match attribute.path().get_ident()?.to_string().as_str() {
            "given" => StepKeyword::Given,
            "when" => StepKeyword::When,
            "then" => StepKeyword::Then,
            _ => return None,
        };
        let syn::Meta::List(list) = &attribute.meta else {
            return None;
        };
        let literal = syn::parse2::<syn::LitStr>(list.tokens.clone()).ok()?;
        Some((keyword, literal.value()))
    })
}

/// Populate the macro registry from the parsed corpus definitions.
fn register_corpus_definitions() -> Result<(), syn::Error> {
    clear_registry();
    for (library, keyword, pattern) in parse_step_definitions()? {
        let literal = syn::LitStr::new(&pattern, proc_macro2::Span::call_site());
        if library == GLOBAL_LIBRARY {
            register_step(keyword, &literal);
        } else {
            register_step_in_library(keyword, &literal, &library);
        }
    }
    Ok(())
}

/// One extracted scenario step: keyword, text and optional docstring.
type ScenarioStep = (StepKeyword, String, Option<String>);

/// Scenario steps indexed by scenario name.
type ScenarioSteps = HashMap<String, ScenarioStep>;

/// Map scenario names to their step text, keyword and docstring.
fn scenario_steps(source: &str) -> Result<ScenarioSteps, String> {
    let feature = Feature::parse(source, GherkinEnv::default())
        .map_err(|error| format!("corpus feature must parse: {error}"))?;
    feature
        .scenarios
        .iter()
        .map(|scenario| {
            let Some(step) = scenario.steps.first() else {
                return Err(format!("scenario {:?} has no step", scenario.name));
            };
            let keyword = StepKeyword::try_from(step)
                .map_err(|error| format!("scenario {:?}: {error}", scenario.name))?;
            Ok((
                scenario.name.clone(),
                (keyword, step.value.clone(), step.docstring.clone()),
            ))
        })
        .collect()
}

/// Expected outcome for one row after schema validation.
fn validated_rows() -> Result<Vec<CorpusOutcome<'static>>, String> {
    let rows = parse_outcomes(OUTCOMES)?;
    for row in &rows {
        row.validate_schema()?;
    }
    Ok(rows)
}

/// Feature source for one row's scope.
fn feature_source(row: &CorpusOutcome<'static>) -> Result<&'static str, String> {
    match row.scope {
        "scoped" => Ok(SCENARIOS),
        "global" => Ok(SCENARIOS_GLOBAL),
        other => Err(format!("unknown corpus scope {other:?}")),
    }
}

/// Parse the feature scenario matching one outcome row.
fn row_step(
    row: &CorpusOutcome<'static>,
    features: &HashMap<&'static str, ScenarioSteps>,
) -> Result<ScenarioStep, String> {
    let source = feature_source(row)?;
    let Some(steps) = features.get(source) else {
        return Err(format!(
            "feature source for {:?} was not parsed",
            row.scenario
        ));
    };
    let Some(step) = steps.get(row.scenario) else {
        return Err(format!(
            "scenario {:?} is absent from the corpus",
            row.scenario
        ));
    };
    if step.0.as_str() != row.keyword || step.1 != row.phrase {
        return Err(format!(
            "scenario {:?} has {:?} {:?}, expected {:?} {:?}",
            row.scenario, step.0, step.1, row.keyword, row.phrase
        ));
    }
    Ok(step.clone())
}

/// Build a parsed step carrying the corpus keyword, text and docstring.
fn parsed_step(keyword: StepKeyword, text: &str, docstring: Option<String>) -> ParsedStep {
    let mut step = create_test_step(keyword, text);
    step.docstring = docstring;
    step
}

/// Assert the error is an ambiguity naming every expected identity.
fn check_ambiguity(row: &CorpusOutcome<'static>, error: &syn::Error) -> Result<(), String> {
    let message = error.to_string();
    if !message.contains("Ambiguous step definition") {
        return Err(format!(
            "missing ambiguity marker for {:?}: {message}",
            row.phrase
        ));
    }
    if !message.contains("Selected libraries: [resolution_accounts, resolution_filesystem]") {
        return Err(format!(
            "ambiguity must render the selected libraries in declaration order: {message}"
        ));
    }
    let mut last_position = None;
    for (library, pattern) in &row.identities {
        let entry = format!("  - {library}: '{pattern}'");
        let Some(position) = message.find(&entry) else {
            return Err(format!("ambiguity must list {entry:?}: {message}"));
        };
        if last_position.is_some_and(|previous| position < previous) {
            return Err(format!(
                "ambiguity entries must be sorted canonically: {message}"
            ));
        }
        last_position = Some(position);
    }
    Ok(())
}

/// Assert the error is a scoped miss with unselected hints when relevant.
fn check_scoped_missing(row: &CorpusOutcome<'static>, error: &syn::Error) -> Result<(), String> {
    let message = error.to_string();
    let expected = format!(
        "No matching step definition found for '{} {}'. Selected libraries: [resolution_accounts, resolution_filesystem]",
        row.keyword, row.phrase
    );
    if !message.contains(&expected) {
        return Err(format!(
            "scoped miss must format the selected scope: {message}"
        ));
    }
    let mentions_global = message.contains("unselected libraries");
    if row.phrase == "corpus global apple" && !mentions_global {
        return Err(format!(
            "unselected global definition must be hinted: {message}"
        ));
    }
    Ok(())
}

/// Assert a scoped validation outcome matches the row's expected status.
fn check_scoped_row(row: &CorpusOutcome<'static>, steps: &[ParsedStep]) -> Result<(), String> {
    let libraries: Vec<Box<str>> = SCOPED_LIBRARIES
        .iter()
        .map(|library| Box::<str>::from(*library))
        .collect();
    match (
        row.status,
        validate_steps_exist_in_scope(steps, &libraries, true),
    ) {
        ("unique", Ok(())) => Ok(()),
        ("missing", Err(error)) => check_scoped_missing(row, &error),
        ("tied", Err(error)) => check_ambiguity(row, &error),
        (status, outcome) => Err(format!(
            "row {:?} status {status} gave {outcome:?}",
            row.phrase
        )),
    }
}

/// Assert a global validation outcome matches the row's expected status.
fn check_global_row(row: &CorpusOutcome<'static>, steps: &[ParsedStep]) -> Result<(), String> {
    match (row.status, validate_steps_exist(steps, true)) {
        ("unique", Ok(())) => Ok(()),
        ("missing", Err(error)) if row.phrase != "corpus global apple" => {
            let message = error.to_string();
            if message.contains("No matching step definition found") {
                Ok(())
            } else {
                Err(format!("global miss must explain absence: {message}"))
            }
        }
        (status, outcome) => Err(format!(
            "global row {:?} status {status} gave {outcome:?}",
            row.phrase
        )),
    }
}

/// Validate one corpus row through the production scoped or global entry point.
fn check_macro_row(row: &CorpusOutcome<'static>) -> Result<(), String> {
    let features = HashMap::from([
        (SCENARIOS, scenario_steps(SCENARIOS)?),
        (SCENARIOS_GLOBAL, scenario_steps(SCENARIOS_GLOBAL)?),
    ]);
    let (keyword, text, docstring) = row_step(row, &features)?;
    let steps = [parsed_step(keyword, &text, docstring)];
    match row.scope {
        "scoped" => check_scoped_row(row, &steps),
        "global" => check_global_row(row, &steps),
        other => Err(format!("unknown scope {other:?}")),
    }
}

#[test]
#[serial]
fn shared_corpus_matches_compile_time_validation() -> Result<(), String> {
    register_corpus_definitions()
        .map_err(|error| format!("corpus definitions must parse: {error}"))?;
    for row in validated_rows()? {
        check_macro_row(&row)?;
    }
    clear_registry();
    Ok(())
}
