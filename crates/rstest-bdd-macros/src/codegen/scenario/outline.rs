//! Outline-specific assembly: row substitution and per-row case attributes.
//!
//! An outline is the only shape whose cases multiply, so its assembly lives
//! apart from the shared dispatch in the parent module. Both helpers here
//! iterate `ExampleTable::cases()`, which is what keeps the substituted steps,
//! the `#[case(...)]` attributes, and the per-row metadata on one compact
//! index after blank separator rows are dropped.
//!
//! Each row is substituted against its own block's headers. Gherkin lets an
//! `Examples:` block reorder columns or add columns no step uses, so a row's
//! cells must be resolved by header name within its block, never against a
//! table-wide header vector.

use std::borrow::Cow;

use proc_macro2::TokenStream as TokenStream2;

use super::{ContextConfig, ScenarioConfig, ScenarioItem};
use crate::{
    codegen::scenario::{
        helpers,
        helpers::{
            case_binding_columns,
            generate_indexed_case_attrs,
            process_outline_steps,
            process_steps,
        },
        runtime::{
            ContextIterators,
            OutlineTestTokensConfig,
            ProcessedSteps,
            ScenarioMetadata,
            TestTokensConfig,
            generate_test_tokens,
        },
    },
    parsing::{
        examples::{ExampleBlock, ExampleTable},
        feature::steps_reference_any_headers,
        outline_substitution::SubstitutionPlan,
    },
};

/// Substitute each surviving Examples row's placeholders into the steps.
///
/// Rows without values are skipped rather than rejected: a blank Examples line
/// is how a table stays readable between groups, and Gherkin itself does not
/// give it meaning. Every consumer numbers cases through `ExampleTable::cases`,
/// so the substituted steps, the case attributes, and the per-row metadata all
/// share one compact index, so a blank row never shifts a later case onto the
/// wrong step array.
///
/// Each row is substituted against its own block's headers, which is what lets
/// a later block reorder columns or add a column the steps never reference.
fn substituted_outline_steps(
    config: &ScenarioConfig<'_>,
    examples: &ExampleTable,
) -> Result<Vec<helpers::ProcessedStepTokens>, TokenStream2> {
    let mut rendered = Vec::new();
    for block in examples.blocks.iter().filter(|block| block.has_cases()) {
        rendered.extend(substituted_block_steps(config, block)?);
    }
    Ok(rendered)
}

/// Render every emitted row of one Examples block against that block's plan.
///
/// The plan is built once for the block, so each template's match list is
/// shared across the block's rows. The row index is carried from the
/// iteration, which keeps the one-based, header-inclusive row number aligned
/// with the source without searching the block again.
fn substituted_block_steps(
    config: &ScenarioConfig<'_>,
    block: &ExampleBlock,
) -> Result<Vec<helpers::ProcessedStepTokens>, TokenStream2> {
    let mut plan = SubstitutionPlan::for_block(block);
    let mut rendered = Vec::new();
    for (index, row) in block.rows.iter().enumerate() {
        if row.as_case().is_some() {
            rendered.push(process_outline_steps(
                &config.steps,
                &mut plan,
                row.cells(),
                index + 2,
            )?);
        }
    }
    Ok(rendered)
}

/// Assemble the body, signature, and case attributes for a scenario outline.
///
/// An outline substitutes each Examples row into the steps and prepends the
/// hidden case-index parameter, so the generated test can select the row's
/// substituted step array at runtime. An outline whose steps reference none of
/// its blocks' headers shares one step table: the steps are identical per row,
/// and only the metadata and skip policy vary by case index.
pub(super) fn assemble_outline_scenario<'a, P, I, Q>(
    config: &'a ScenarioConfig<'_>,
    examples: &ExampleTable,
    metadata: ScenarioMetadata<'a>,
    ctx: ContextConfig<P, I, Q>,
) -> Result<ScenarioItem<'a>, TokenStream2>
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
    let body = if steps_reference_any_headers(&config.steps, examples) {
        let outline_config = OutlineTestTokensConfig {
            all_rows_steps: substituted_outline_steps(config, examples)?,
            step_lines,
            metadata,
        };
        generate_test_tokens(
            &outline_config,
            ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
        )
    } else {
        let processed_steps = process_steps(&config.steps);
        let test_config = TestTokensConfig {
            processed_steps: ProcessedSteps::from_tokens(processed_steps, step_lines),
            metadata,
        };
        generate_test_tokens(
            &test_config,
            ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
        )
    };
    let columns = case_binding_columns(config.sig)?;
    let case_attrs = generate_indexed_case_attrs(examples, &columns)?;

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
