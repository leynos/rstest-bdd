//! Outline-specific assembly: row substitution and per-row case attributes.
//!
//! An outline is the only shape whose cases multiply, so its assembly lives
//! apart from the shared dispatch in the parent module. Both helpers here
//! iterate `ExampleTable::cases()`, which is what keeps the substituted steps,
//! the `#[case(...)]` attributes, and the per-row metadata on one compact
//! index after blank separator rows are dropped.

use std::borrow::Cow;

use proc_macro2::TokenStream as TokenStream2;

use super::{
    ContextConfig,
    ExampleHeaders,
    ExampleRow,
    ScenarioConfig,
    ScenarioItem,
    steps_reference_headers,
};
use crate::{
    codegen::scenario::{
        helpers,
        helpers::{generate_indexed_case_attrs, process_steps, process_steps_substituted},
        runtime::{
            ContextIterators,
            OutlineTestTokensConfig,
            ProcessedSteps,
            ScenarioMetadata,
            TestTokensConfig,
            generate_test_tokens,
        },
    },
    parsing::examples::ExampleTable,
};

/// Substitute each surviving Examples row's placeholders into the steps.
///
/// Rows without values are skipped rather than rejected: a blank Examples line
/// is how a table stays readable between groups, and Gherkin itself does not
/// give it meaning. Every consumer numbers cases through `ExampleTable::cases`,
/// so the substituted steps, the case attributes, and the per-row metadata all
/// share one compact index, so a blank row never shifts a later case onto the
/// wrong step array.
fn substituted_outline_steps(
    config: &ScenarioConfig<'_>,
    examples: &ExampleTable,
) -> Vec<helpers::ProcessedStepTokens> {
    let headers = ExampleHeaders::new(examples.headers.clone());
    examples
        .cases()
        .map(|(row, _)| {
            let row = ExampleRow::new(row.to_vec());
            process_steps_substituted(&config.steps, &headers, &row)
        })
        .collect()
}

/// Assemble the body, signature, and case attributes for a scenario outline.
///
/// An outline substitutes each Examples row into the steps and prepends the
/// hidden case-index parameter, so the generated test can select the row's
/// substituted step array at runtime. An outline whose steps reference none of
/// its headers shares one step table: the steps are identical per row, and
/// only the metadata and skip policy vary by case index.
pub(super) fn assemble_outline_scenario<'a, P, I, Q>(
    config: &'a ScenarioConfig<'_>,
    examples: &ExampleTable,
    metadata: ScenarioMetadata<'a>,
    ctx: ContextConfig<P, I, Q>,
) -> ScenarioItem<'a>
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    let step_lines = helpers::process_step_lines(&config.step_lines);
    debug_assert_eq!(
        step_lines.len(),
        config.steps.len(),
        "every generated outline step must carry exactly one source line",
    );
    let body = if steps_reference_headers(&config.steps, &examples.headers) {
        let outline_config = OutlineTestTokensConfig {
            all_rows_steps: substituted_outline_steps(config, examples),
            step_lines,
            metadata,
        };
        generate_test_tokens(
            &outline_config,
            ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
        )
    } else {
        let (keyword_tokens, values, docstrings, tables) = process_steps(&config.steps);
        let test_config = TestTokensConfig {
            processed_steps: ProcessedSteps {
                keyword_tokens,
                values,
                docstrings,
                tables,
                step_lines,
            },
            metadata,
        };
        generate_test_tokens(
            &test_config,
            ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
        )
    };
    let case_attrs = generate_indexed_case_attrs(examples);

    // The hidden index parameter must come first so each `#[case(...)]` can
    // carry the row index ahead of the row's own values.
    let mut signature: Cow<'a, syn::Signature> = Cow::Owned(config.sig.clone());
    let case_idx_param: syn::FnArg = syn::parse_quote! {
        #[case] __rstest_bdd_case_idx: usize
    };
    signature.to_mut().inputs.insert(0, case_idx_param);

    ScenarioItem {
        signature,
        case_attrs,
        body,
    }
}
