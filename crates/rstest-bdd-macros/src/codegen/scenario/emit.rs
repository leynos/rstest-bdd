//! Item-level assembly shared by regular and outline scenario generators.
//!
//! Both shapes produce the same test item — fallback diagnostics, trait
//! assertions, test attributes, case attributes, source attributes, the
//! signature, and the body — and differ only in how the body and case
//! attributes were produced. Fixing the assembly order here stops the two
//! generators drifting apart.

use std::borrow::Cow;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    ScenarioConfig,
    adapters::generate_skip_unless_assertion,
    boundary::finalize_scenario_signature,
    runtime::{CaseMetadata, ScenarioMetadata},
    scenario_allows_skip,
};
use crate::codegen::SharedPolicyDiagnostics;

/// Project the per-scenario metadata both generators feed to the runtime.
///
/// Regular and outline scenarios differ only in how their steps are produced;
/// the metadata is the same projection of the configuration in both cases, so
/// it is built once here rather than duplicated at each call site. A scenario
/// with Examples projects one entry per surviving row from that row's effective
/// tags and formatted example values; a scenario without Examples projects its
/// feature/scenario tags.
pub(super) fn scenario_metadata<'a>(
    config: &'a ScenarioConfig<'_>,
    harness_api_path: Option<TokenStream2>,
) -> ScenarioMetadata<'a> {
    // A table with no surviving rows generates no cases, so the metadata keeps
    // the shared shape; the assembly path makes the same choice. Cases and
    // example pairs come from one pass over the compact case sequence.
    let (cases, example_pairs) = config.examples.as_ref().map_or((None, None), |examples| {
        let mut cases = Vec::new();
        let mut example_pairs = Vec::new();
        for (block, row) in examples.cases_with_headers() {
            let tags = block.tags.as_slice();
            cases.push(CaseMetadata {
                tags: tags.to_vec(),
                allow_skipped: scenario_allows_skip(tags),
                display_name: row.display_name().to_owned(),
            });
            example_pairs.push(crate::parsing::examples::format_example_pairs(
                &block.headers,
                row.cells(),
            ));
        }
        if cases.is_empty() {
            (None, None)
        } else {
            (Some(cases), Some(example_pairs))
        }
    });
    ScenarioMetadata {
        feature_path: &config.feature_path,
        scenario_name: &config.scenario_name,
        rule_name: config.rule_name,
        scenario_line: config.line,
        tags: config.tags,
        block: config.block,
        allow_skipped: config.allow_skipped,
        cases,
        example_pairs,
        is_async: config.runtime.is_async(),
        return_kind: config.return_kind,
        harness: config.harness,
        skip_unless: config.skip_unless,
        harness_api_path,
        scope: config.scope.clone(),
    }
}

/// The per-shape inputs to item assembly.
///
/// Regular and outline scenarios produce the same item structure; only the
/// case attributes and the body differ. Grouping them keeps the assembler's
/// parameter list about the item it builds rather than about the shape that
/// produced it.
pub(super) struct ScenarioEmit<'a> {
    /// The boundary's resolved adapter and `rstest` decisions.
    ///
    /// One reference, rather than one per resolved path, so the generated item
    /// consumes exactly the decisions the enclosing boundary made and no
    /// second Cargo read can disagree with them.
    pub(super) resolutions: &'a SharedPolicyDiagnostics,
    /// Attributes generated once per Examples row.
    pub(super) case_attrs: &'a [TokenStream2],
    /// The generated scenario body.
    pub(super) body: TokenStream2,
}

/// Emit the finished test item around an already-generated body.
pub(super) fn emit_scenario_test(
    config: &ScenarioConfig<'_>,
    signature: &mut Cow<'_, syn::Signature>,
    emit: ScenarioEmit<'_>,
) -> TokenStream2 {
    let ScenarioEmit {
        resolutions,
        case_attrs,
        body,
    } = emit;
    let (trait_assertions, test_attrs, underscore_expect, body) =
        finalize_scenario_signature(config, resolutions, signature, body);
    let skip_unless_assertion = generate_skip_unless_assertion(config.skip_unless);
    let fallback_diagnostics = config.fallback_diagnostics;
    let attrs = config.attrs;
    let vis = config.vis;
    quote! {
        #fallback_diagnostics
        #trait_assertions
        #skip_unless_assertion
        #test_attrs
        #(#case_attrs)*
        #(#attrs)*
        #underscore_expect
        #vis #signature { #body }
    }
}
