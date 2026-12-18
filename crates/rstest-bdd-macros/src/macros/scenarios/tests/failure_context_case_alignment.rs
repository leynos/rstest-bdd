//! `scenarios!` case alignment across Examples blocks and tag filtering.
//!
//! The generated `#[case]` index, substituted step tokens, and diagnostic
//! example-pair constant must all select the same retained rows after a tag
//! filter removes a sibling Examples block and all-empty rows are skipped.

use proc_macro2::Span;
use syn::LitStr;

use super::{scenarios_args, write_feature};
use crate::macros::scenarios::expand_scenarios_tokens;
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{clear_registered_steps_for_tests, register_step},
};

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
    let feature_text = concat!(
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
    let (temp, _feature_path) = write_feature(feature_text).map_err(|error| error.to_string())?;
    let mut args = scenarios_args(temp.path());
    args.tag_filter = Some(LitStr::new("@keep", Span::call_site()));

    let tokens = expand_scenarios_tokens(args).to_string();

    assert!(
        tokens.contains("# [case :: kept_show (0usize , \"show\" , \"42\")]"),
        "the first surviving row must carry compact case index zero: {tokens}",
    );
    assert!(
        tokens.contains("# [case :: kept_next (1usize , \"next\" , \"7\")]"),
        "the second surviving row must carry compact case index one: {tokens}",
    );
    assert!(
        tokens.contains("\"the row says show\""),
        "the first substituted step must use the surviving row's label: {tokens}",
    );
    assert!(
        tokens.contains("\"the row value is 42\""),
        "the first substituted step must use the surviving row's value: {tokens}",
    );
    assert!(
        tokens.contains("\"the row says next\""),
        "the second substituted step must use the surviving row's label: {tokens}",
    );
    assert!(
        tokens.contains("\"the row value is 7\""),
        "the second substituted step must use the surviving row's value: {tokens}",
    );
    assert!(
        tokens.contains(r#"Some (& ["label = \"show\", value = \"42\"" , "label = \"next\", value = \"7\""] as & [& str])"#),
        "diagnostic example pairs must follow the same retained row order: {tokens}",
    );
    assert!(
        !tokens.contains("the row says drop") && !tokens.contains("the row value is 1"),
        "the dropped Examples block must not reach any generated token: {tokens}",
    );
    Ok(())
}

#[cfg(feature = "compile-time-validation")]
struct RegistryGuard;

#[cfg(feature = "compile-time-validation")]
impl Drop for RegistryGuard {
    fn drop(&mut self) { clear_registered_steps_for_tests(); }
}
