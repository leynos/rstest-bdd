//! Unit tests for the staged `#[scenario]` expansion.
//!
//! The tests exercise the selection, validation, and fallibility-guard stages
//! directly, so a defect that previously hid inside `try_scenario` now names
//! the stage that owns it.

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs::Dir};
use proc_macro2::Span;
use syn::LitStr;
use tempfile::TempDir;

use super::{resolve_fixture_setup, select_scenario_data, validate_selected_scenario};
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{clear_registered_steps_for_tests, register_step},
};
use crate::{
    codegen::scenario::ScenarioReturnKind,
    macros::scenario::{
        args::{AttributeSelection, ScenarioArgs, ScenarioSelector},
        paths::manifest_relative_feature_path,
        selection::ensure_selected_outline_has_cases,
    },
    parsing::feature::{ScenarioData, extract_scenario_steps},
};

/// Clears the shared step registry when it goes out of scope.
///
/// The registry is process-global, so a test that registers a step must clean
/// up on *every* exit path: a `?`-propagated failure or a panic would otherwise
/// leak its definitions into the next test in the same process.
#[cfg(feature = "compile-time-validation")]
struct ClearRegistryOnDrop;

#[cfg(feature = "compile-time-validation")]
impl Drop for ClearRegistryOnDrop {
    fn drop(&mut self) { clear_registered_steps_for_tests(); }
}

/// Write a feature file inside the crate so rebuild tracking shares its drive.
fn write_feature(contents: &str) -> std::io::Result<(TempDir, Utf8PathBuf)> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let dir = Dir::open_ambient_dir(temp.path(), ambient_authority())?;
    dir.write("example.feature", contents)?;
    let path = Utf8PathBuf::from_path_buf(temp.path().join("example.feature")).map_err(|path| {
        std::io::Error::other(format!("fixture path is not UTF-8: {}", path.display()))
    })?;
    Ok((temp, path))
}

fn scenario_args(path: &Utf8Path, selector: Option<ScenarioSelector>) -> ScenarioArgs {
    ScenarioArgs {
        path: LitStr::new(path.as_str(), Span::call_site()),
        selector,
        tag_filter: None,
        harness: None,
        attributes: AttributeSelection::Omitted,
        libraries: None,
        skip_unless: None,
    }
}

/// Build a case-sensitive scenario-title selector for the given name.
fn named_selector(name: &str) -> ScenarioSelector {
    ScenarioSelector::Name {
        value: name.to_owned(),
        span: Span::call_site(),
    }
}

#[test]
fn selects_the_named_scenario_and_renders_its_feature_path() -> Result<(), String> {
    let (_temp, path) = write_feature(concat!(
        "Feature: demo\n",
        " Scenario: first\n",
        "   Given a step\n",
        " Scenario: second\n",
        "   Given another step\n",
    ))
    .map_err(|error| error.to_string())?;

    let selected = select_scenario_data(&scenario_args(&path, Some(named_selector("second"))))
        .map_err(|tokens| tokens.to_string())?;

    assert_eq!(
        selected.data.name, "second",
        "the name selector should bind the matching scenario"
    );
    // Asserting the exact rendered path, not a suffix, so a regression that
    // embedded a different feature file with the same file name is rejected.
    assert_eq!(
        selected.feature_path,
        manifest_relative_feature_path(path.as_std_path()),
        concat!(
            "the embedded feature path must be the manifest-relative rendering ",
            "of the selected file"
        )
    );
    Ok(())
}

#[test]
fn rejects_a_scenario_name_that_matches_nothing() -> Result<(), String> {
    let (_temp, path) = write_feature(concat!(
        "Feature: demo\n",
        " Scenario: first\n",
        "   Given a step\n",
    ))
    .map_err(|error| error.to_string())?;

    let Err(error) = select_scenario_data(&scenario_args(&path, Some(named_selector("missing"))))
    else {
        panic!("an unknown scenario name must be rejected");
    };
    let rendered = error.to_string();

    assert!(
        rendered.contains("not found"),
        "the diagnostic should report a missing scenario: {rendered}"
    );
    assert!(
        rendered.contains("available titles"),
        "the diagnostic should list the available titles: {rendered}"
    );
    Ok(())
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
fn accepts_an_outline_whose_placeholders_match_the_headers() -> Result<(), String> {
    // Constructed before `register_step` so cleanup survives a panic inside
    // registration as well as every later `?`.
    #[cfg(feature = "compile-time-validation")]
    let _registry = {
        clear_registered_steps_for_tests();
        let guard = ClearRegistryOnDrop;
        register_step(
            StepKeyword::Given,
            &LitStr::new("a value {value}", Span::call_site()),
        );
        guard
    };
    let (_temp, path) = write_feature(concat!(
        "Feature: demo\n",
        " Scenario Outline: outline\n",
        "   Given a value <value>\n",
        "   Examples:\n",
        "     | value |\n",
        "     | one   |\n",
    ))
    .map_err(|error| error.to_string())?;
    let selected =
        select_scenario_data(&scenario_args(&path, None)).map_err(|tokens| tokens.to_string())?;
    let mut sig: syn::Signature = syn::parse_quote! {
        fn outline(value: &'static str)
    };

    validate_selected_scenario(&selected.data, &mut sig, None)
        .map_err(|tokens| tokens.to_string())?;

    let has_case_attribute = sig.inputs.iter().any(|arg| match arg {
        syn::FnArg::Typed(pat_ty) => pat_ty.attrs.iter().any(|attr| attr.path().is_ident("case")),
        syn::FnArg::Receiver(_) => false,
    });
    assert!(
        has_case_attribute,
        "outline expansion should mark the Examples column parameter with #[case]"
    );
    Ok(())
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
fn accepts_an_undeclared_angle_bracket_reference_as_literal_text() -> Result<(), String> {
    // The `<missing>` token names no Examples header, so it is literal text
    // (ADR-0038) rather than a rejected placeholder. Register the step so the
    // existence check is the only thing that could reject the scenario.
    #[cfg(feature = "compile-time-validation")]
    let _registry = {
        clear_registered_steps_for_tests();
        let guard = ClearRegistryOnDrop;
        register_step(
            StepKeyword::Given,
            &LitStr::new("a value {value}", Span::call_site()),
        );
        guard
    };
    let (_temp, path) = write_feature(concat!(
        "Feature: demo\n",
        " Scenario Outline: outline\n",
        "   Given a value <missing>\n",
        "   Examples:\n",
        "     | value |\n",
        "     | one   |\n",
    ))
    .map_err(|error| error.to_string())?;
    let selected =
        select_scenario_data(&scenario_args(&path, None)).map_err(|tokens| tokens.to_string())?;
    let mut sig: syn::Signature = syn::parse_quote! {
        fn outline(value: &'static str)
    };

    validate_selected_scenario(&selected.data, &mut sig, None)
        .map_err(|tokens| tokens.to_string())?;

    Ok(())
}

#[test]
fn accepts_a_fallible_fixture_with_a_fallible_return() -> Result<(), String> {
    let mut sig: syn::Signature = syn::parse_quote! {
        fn scenario(world: Result<MyWorld, String>) -> Result<(), String>
    };

    let setup = resolve_fixture_setup(&mut sig, ScenarioReturnKind::ResultUnit)
        .map_err(|tokens| tokens.to_string())?;

    assert!(
        setup.has_result_fixtures,
        "the result-typed fixture should be recorded as fallible"
    );
    Ok(())
}

#[test]
fn rejects_a_fallible_fixture_with_a_unit_return() {
    let mut sig: syn::Signature = syn::parse_quote! {
        fn scenario(world: Result<MyWorld, String>)
    };

    let Err(error) = resolve_fixture_setup(&mut sig, ScenarioReturnKind::Unit) else {
        panic!("a result-typed fixture with a unit return must be rejected");
    };
    let rendered = error.to_string();

    assert!(
        rendered.contains("fallible fixtures"),
        "the diagnostic should name fallible fixtures: {rendered}"
    );
    assert!(
        rendered.contains("must return"),
        "the diagnostic should state the required return shape: {rendered}"
    );
}

/// The drop guard clears a *populated* registry when the owning scope unwinds.
///
/// The success-path test proves the guard runs on a normal return; this test
/// proves it also runs on a panic, which is the case a `?` alone cannot cover.
#[test]
#[cfg(feature = "compile-time-validation")]
#[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
fn the_drop_guard_clears_the_registry_during_unwinding() {
    use crate::{
        StepKeyword,
        parsing::feature::ParsedStep,
        validation::steps::validate_steps_exist,
    };

    let step = |text: &str| ParsedStep {
        keyword: StepKeyword::Given,
        source: crate::parsing::feature::StepSource::default(),
        text: text.to_owned(),
        docstring: None,
        table: None,
        span: Span::call_site(),
    };

    clear_registered_steps_for_tests();
    // An outer guard, installed before registration, restores the registry even
    // if this test itself fails before reaching its deliberate panic.
    let _outer_cleanup = ClearRegistryOnDrop;
    register_step(
        StepKeyword::Given,
        &LitStr::new("a registered step", Span::call_site()),
    );

    // The precondition lives *outside* `catch_unwind`, so a failed check fails
    // the test rather than being swallowed as if it were the expected panic.
    assert!(
        validate_steps_exist(&[step("a registered step")], true).is_ok(),
        "the registered step should validate before the guard is exercised"
    );

    // The guard *under test* lives inside the closure, so it drops when the
    // closure exits — by unwinding here, though it would also drop on a normal
    // return. The `expect_err` below is what keeps a normal return from passing.
    let panicked = std::panic::catch_unwind(|| {
        let _guard = ClearRegistryOnDrop;
        panic!("deliberate panic to exercise unwinding cleanup");
    });

    let payload = panicked.expect_err("the deliberate panic must propagate");
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("<non-string panic payload>");
    assert_eq!(
        message, "deliberate panic to exercise unwinding cleanup",
        "the caught panic must be the deliberate one, not an earlier failure"
    );
    assert!(
        validate_steps_exist(&[step("a registered step")], true).is_err(),
        "the guard must have cleared the populated registry during unwinding"
    );
}

/// Parse the first outline of a feature fixture into `ScenarioData`.
fn outline_data(source: &str) -> Result<ScenarioData, String> {
    let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .map_err(|error| error.to_string())?;
    extract_scenario_steps(&feature, Some(0)).map_err(|error| error.to_string())
}

#[test]
fn placeholder_free_header_only_outline_keeps_regular_compatibility() -> Result<(), String> {
    let data = outline_data(concat!(
        "Feature: compatibility\n",
        "  Scenario Outline: Empty examples\n",
        "    Given a precondition\n",
        "    Examples:\n",
        "      | num |\n",
    ))?;
    let path = LitStr::new("outline.feature", Span::call_site());

    ensure_selected_outline_has_cases(&data, &path).map_err(|error| error.to_string())
}

#[rstest::rstest]
#[case::placeholder(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: Empty examples\n",
        "    Given a precondition <num>\n",
        "    Examples:\n",
        "      | num |\n",
    )
)]
#[case::tableless(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: Empty examples\n",
        "    Given a precondition\n",
        "    Examples:\n",
    )
)]
#[case::blank_row(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: Empty examples\n",
        "    Given a precondition\n",
        "    Examples:\n",
        "      | num |\n",
        "      |     |\n",
    )
)]
#[case::two_header_only_blocks(
    concat!(
        "Feature: f\n",
        "  Scenario Outline: Empty examples\n",
        "    Given a precondition\n",
        "    Examples: first\n",
        "      | num |\n",
        "    Examples: second\n",
        "      | other |\n",
    )
)]
fn other_empty_outlines_report_a_named_no_cases_error(#[case] source: &str) -> Result<(), String> {
    let data = outline_data(source)?;
    let path = LitStr::new("outline.feature", Span::call_site());

    let Err(error) = ensure_selected_outline_has_cases(&data, &path) else {
        panic!("empty outline should be rejected");
    };
    let message = error.to_string();
    assert!(
        message.contains("scenario 'Empty examples'") && message.contains("no data rows"),
        "diagnostic should name the scenario and missing rows: {message}",
    );
    Ok(())
}
