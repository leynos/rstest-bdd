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

/// Assert retained rows carry compact case indices in filter order.
fn assert_case_indices(tokens: &str) {
    assert!(
        tokens.contains("# [case :: kept_show (0usize , \"show\" , \"42\")]"),
        "the first surviving row must carry compact case index zero: {tokens}",
    );
    assert!(
        tokens.contains("# [case :: kept_next (1usize , \"next\" , \"7\")]"),
        "the second surviving row must carry compact case index one: {tokens}",
    );
}

/// Assert each case index selects the complete step and diagnostic-source row.
fn assert_row_sequences(tokens: &str) {
    let path = crate::codegen::rstest_bdd_path();
    let expected_steps = quote! {
        const __RSTEST_BDD_ALL_STEPS: &[&[(
            #path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>
        )]] = &[
            &[
                (#path::StepKeyword::Given, "the row says show", None, None, Some(3)),
                (#path::StepKeyword::When, "the row value is 42", None, None, Some(4))
            ],
            &[
                (#path::StepKeyword::Given, "the row says next", None, None, Some(3)),
                (#path::StepKeyword::When, "the row value is 7", None, None, Some(4))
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
///
/// The cutover moved the per-row example pairs into one `const` array that
/// each generated case indexes by its hidden case index; the retained-row
/// order and the absence of the dropped block are the same contract as before.
fn assert_example_pairs_and_filtered_text(tokens: &str) {
    assert!(
        tokens.contains(
            r#"const __RSTEST_BDD_EXAMPLE_PAIRS : & [& str] = & ["label = \"show\", value = \"42\"" , "label = \"next\", value = \"7\""] ;"#
        ),
        "diagnostic example pairs must follow the same retained row order: {tokens}",
    );
    assert!(
        tokens.contains(
            r#"example_pairs : :: core :: option :: Option :: Some (__RSTEST_BDD_EXAMPLE_PAIRS [__rstest_bdd_case_idx])"#
        ),
        "each case must select its own retained-row example pairs: {tokens}",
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
    let _guard = {
        clear_registered_steps_for_tests();
        let given = LitStr::new("the row says {label}", Span::call_site());
        register_step(StepKeyword::Given, &given);
        let when = LitStr::new("the row value is {value}", Span::call_site());
        register_step(StepKeyword::When, &when);
        RegistryGuard
    };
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

#[cfg(feature = "compile-time-validation")]
struct RegistryGuard;

#[cfg(feature = "compile-time-validation")]
impl Drop for RegistryGuard {
    fn drop(&mut self) { clear_registered_steps_for_tests(); }
}
