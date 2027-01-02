//! `scenarios!` case alignment across Examples blocks and tag filtering.
//!
//! The generated `#[case]` index, substituted step tokens, and diagnostic
//! example-pair constant must all select the same retained rows after a tag
//! filter removes a sibling Examples block and all-empty rows are skipped.

use proc_macro2::Span;
use quote::quote;
use syn::LitStr;

use super::{scenarios_args, write_feature};
use crate::macros::scenarios::expand_scenarios_tokens;
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{clear_registered_steps_for_tests, register_step},
};

const ALIGNMENT_FEATURE: &str = concat!(
    "Feature: aligned diagnostic rows\n",
    "  Scenario Outline: filtered row\n",
    "    Given the row says <label>\n",
    "    When the row value is <value>\n",
    "    @drop\n",
    "    Examples: dropped\n",
    "      | label | value |\n",
    "      | drop  | 1     |\n",
    "    @keep\n",
    "    Examples: kept\n",
    "      | label | value |\n",
    "      |       |       |\n",
    "      | show  | 42    |\n",
    "      | next  | 7     |\n",
);

const REORDERED_HEADERS_FEATURE: &str = concat!(
    "Feature: reordered diagnostic rows\n",
    "  Scenario Outline: reordered headers\n",
    "    Given the row says <label>\n",
    "    When the row value is <value>\n",
    "    Examples: ordered\n",
    "      | label | value |\n",
    "      | alpha | 1     |\n",
    "    Examples: reordered with extra\n",
    "      | extra | value | label |\n",
    "      | note  | 2     | beta  |\n",
);

/// Assert retained rows carry compact case indices in filter order.
///
/// `scenarios!` synthesizes no Examples-derived Rust parameters, so each case
/// attribute carries only its compact index.
fn assert_case_indices(tokens: &str) {
    assert!(
        tokens.contains("# [case :: kept_show (0usize)]"),
        "the first surviving row must carry compact case index zero: {tokens}",
    );
    assert!(
        tokens.contains("# [case :: kept_next (1usize)]"),
        "the second surviving row must carry compact case index one: {tokens}",
    );
}

/// Assert each case index selects the complete step and diagnostic-source row.
fn assert_row_sequences(tokens: &str) {
    let path = crate::codegen::rstest_bdd_path();
    let expected_steps = quote! {
        const __RSTEST_BDD_ALL_STEPS: &[&[(
            #path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>
        )]] = &[
            &[
                (#path::StepKeyword::Given, "the row says show", None, None),
                (#path::StepKeyword::When, "the row value is 42", None, None)
            ],
            &[
                (#path::StepKeyword::Given, "the row says next", None, None),
                (#path::StepKeyword::When, "the row value is 7", None, None)
            ]
        ];
    }
    .to_string();
    assert!(
        tokens.contains(&expected_steps),
        "each case index must select a complete substituted step sequence in retained-row order; expected {expected_steps:?}; generated tokens: {tokens}",
    );
    let expected_sources = quote! {
        const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[
            &[
                ("Given", "the row says show"),
                ("When", "the row value is 42")
            ],
            &[
                ("Given", "the row says next"),
                ("When", "the row value is 7")
            ]
        ];
    }
    .to_string();
    assert!(
        tokens.contains(&expected_sources),
        "diagnostic sources must follow each row's complete step sequence; expected {expected_sources:?}; generated tokens: {tokens}",
    );
}

/// Assert example pairs and omitted rows match the retained sequence.
fn assert_example_pairs_and_filtered_text(tokens: &str) {
    assert!(
        tokens.contains(r#"Some (& ["label = \"show\", value = \"42\"" , "label = \"next\", value = \"7\""] as & [& str])"#),
        "diagnostic example pairs must follow the same retained row order: {tokens}",
    );
    assert!(
        !tokens.contains("the row says drop") && !tokens.contains("the row value is 1"),
        "the dropped Examples block must not reach any generated token: {tokens}",
    );
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
fn filtered_examples_keep_case_index_step_text_and_example_pairs_aligned() -> Result<(), String> {
    #[cfg(feature = "compile-time-validation")]
    let _guard = register_alignment_steps();
    let (temp, _feature_path) =
        write_feature(ALIGNMENT_FEATURE).map_err(|error| error.to_string())?;
    let mut args = scenarios_args(temp.path());
    args.tag_filter = Some(LitStr::new("@keep", Span::call_site()));

    let tokens = expand_scenarios_tokens(args).to_string();

    assert_case_indices(&tokens);
    assert_row_sequences(&tokens);
    assert_example_pairs_and_filtered_text(&tokens);
    Ok(())
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial_test::serial)]
fn reordered_headers_keep_example_pairs_block_local() -> Result<(), String> {
    #[cfg(feature = "compile-time-validation")]
    let _guard = register_alignment_steps();
    let (temp, _feature_path) =
        write_feature(REORDERED_HEADERS_FEATURE).map_err(|error| error.to_string())?;
    let args = scenarios_args(temp.path());

    let tokens = expand_scenarios_tokens(args).to_string();

    assert!(
        tokens.contains(
            r#"Some (& ["label = \"alpha\", value = \"1\"" , "extra = \"note\", value = \"2\", label = \"beta\""] as & [& str])"#
        ),
        "each diagnostic row must pair its own cells with its block's headers: {tokens}",
    );
    assert!(
        tokens.contains("the row says beta") && tokens.contains("the row value is 2"),
        "reordered columns must substitute by header name: {tokens}",
    );
    Ok(())
}

/// Register the step patterns used by the example-header fixtures.
#[cfg(feature = "compile-time-validation")]
fn register_alignment_steps() -> RegistryGuard {
    clear_registered_steps_for_tests();
    let given = LitStr::new("the row says {label}", Span::call_site());
    register_step(StepKeyword::Given, &given);
    let when = LitStr::new("the row value is {value}", Span::call_site());
    register_step(StepKeyword::When, &when);
    RegistryGuard
}

#[cfg(feature = "compile-time-validation")]
struct RegistryGuard;

#[cfg(feature = "compile-time-validation")]
impl Drop for RegistryGuard {
    fn drop(&mut self) { clear_registered_steps_for_tests(); }
}
