//! Scenario Outline assembly with per-row steps and display names.
//!
//! An outline substitutes each retained Examples row into the scenario's
//! steps and keeps the title rendered for that same row. The two sequences are
//! built together so the hidden case index cannot select one row's steps with
//! another row's name.

use std::borrow::Cow;

use proc_macro2::TokenStream as TokenStream2;

use super::{
    ContextConfig,
    ScenarioConfig,
    ScenarioItem,
    domain::{ExampleHeaders, ExampleRow},
    helpers::{ProcessedStepTokens, generate_indexed_case_attrs, process_steps_substituted},
    runtime::{ContextIterators, OutlineTestTokensConfig, ScenarioMetadata, generate_test_tokens},
};
use crate::parsing::examples::ExampleTable;

/// Substituted steps and rendered titles for every retained Examples row.
pub(super) struct OutlineRows<'a> {
    /// The filtered table supplying the generated case attributes.
    pub(super) examples: &'a ExampleTable,
    /// One rendered display name per retained row, in case order.
    pub(super) display_names: Vec<String>,
    /// One substituted step array per retained row, in case order.
    pub(super) all_rows_steps: Vec<ProcessedStepTokens>,
}

/// Substitute each value-bearing Examples row's steps and keep its title.
///
/// Returns `None` when the scenario has no Examples table. The inner result is
/// the first substitution failure, because a partially generated `#[rstest]`
/// case list would bind later cases to the wrong row.
pub(super) fn substituted_outline_rows<'a>(
    config: &'a ScenarioConfig<'_>,
) -> Option<Result<OutlineRows<'a>, TokenStream2>> {
    let examples = config.examples.as_ref()?;
    let headers = ExampleHeaders::new(examples.headers.clone());
    let retained: Vec<_> = examples
        .rows
        .iter()
        .filter(|row| row.has_values())
        .collect();

    let display_names = retained
        .iter()
        .map(|row| row.display_name.clone())
        .collect();
    let all_rows_steps = retained
        .iter()
        .map(|row| {
            let row = ExampleRow::new(row.values.clone());
            process_steps_substituted(&config.steps, &headers, &row)
        })
        .collect::<Result<Vec<_>, _>>();

    Some(all_rows_steps.map(|all_rows_steps| OutlineRows {
        examples,
        display_names,
        all_rows_steps,
    }))
}

/// Assemble the body, signature, and case attributes for a scenario outline.
///
/// The outline prepends the hidden case-index parameter so each generated test
/// can select the row's substituted steps and rendered display name at runtime.
pub(super) fn assemble_outline_scenario<'a, P, I, Q>(
    config: &'a ScenarioConfig<'_>,
    metadata: ScenarioMetadata<'a>,
    ctx: ContextConfig<P, I, Q>,
) -> Result<ScenarioItem<'a>, TokenStream2>
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    let Some(rows) = substituted_outline_rows(config) else {
        let error = syn::Error::new(
            proc_macro2::Span::call_site(),
            "Scenario outline examples missing",
        );
        return Err(error.into_compile_error());
    };
    let OutlineRows {
        examples,
        display_names,
        all_rows_steps,
    } = rows?;

    let outline_config = OutlineTestTokensConfig {
        all_rows_steps,
        display_names,
        metadata,
    };
    let case_attrs = generate_indexed_case_attrs(examples);
    let body = generate_test_tokens(
        &outline_config,
        ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
    );

    // The hidden index parameter must come first so each `#[case(...)]` can
    // carry the row index ahead of the row's own values.
    let mut signature: Cow<'a, syn::Signature> = Cow::Owned(config.sig.clone());
    let case_idx_param: syn::FnArg = syn::parse_quote! {
        #[case] __rstest_bdd_case_idx: usize
    };
    signature.to_mut().inputs.insert(0, case_idx_param);

    Ok(ScenarioItem {
        signature,
        case_attrs,
        body,
    })
}
