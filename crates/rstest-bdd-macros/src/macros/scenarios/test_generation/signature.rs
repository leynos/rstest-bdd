//! Signature and fixture assembly for generated scenario tests.
//!
//! Naming, signature construction, and test emission are separate stages.
//! Keeping this stage apart keeps each one small enough to review.

use std::collections::HashSet;

use proc_macro2::TokenStream as TokenStream2;
use quote::format_ident;

use super::{
    super::{
        macro_args::{RuntimeMode, runtime_compatibility_alias},
        naming::{dedupe_name, scenario_test_base_name},
    },
    ScenarioTestContext,
    build_example_params,
    build_fixture_params,
    build_test_signature,
    resolve_effective_runtime,
    resolve_scenario_return_kind,
};
use crate::{
    codegen::scenario::ScenarioReturnKind,
    parsing::{examples::ExampleTable, feature::ScenarioData},
    utils::fixtures::{FixtureBindingCode, bind_wildcard_fixtures, extract_function_fixtures},
};

/// Signature materials resolved for one generated scenario test.
pub(super) struct ScenarioSignature {
    /// The generated test signature.
    pub(super) sig: syn::Signature,
    /// How the generated body returns its result.
    pub(super) return_kind: ScenarioReturnKind,
    /// Fixture preparation, insertion, and restoration statements.
    pub(super) fixture_setup: FixtureBindingCode,
    /// Effective runtime after compatibility aliases are applied.
    pub(super) effective_runtime: RuntimeMode,
}

/// Resolve the generated test identifier, honouring a reserved name.
pub(super) fn resolve_test_ident(
    ctx: &ScenarioTestContext<'_>,
    data: &ScenarioData,
    used_names: &mut HashSet<String>,
    reserved_name: Option<&str>,
) -> syn::Ident {
    let fn_name = reserved_name.map_or_else(
        || {
            let base_name =
                scenario_test_base_name(ctx.feature_stem, data.rule_name.as_deref(), &data.name);
            dedupe_name(&base_name, used_names)
        },
        str::to_owned,
    );
    format_ident!("{}", fn_name)
}

/// Build the signature, return kind, and fixture setup for one scenario test.
pub(super) fn build_scenario_signature(
    ctx: &ScenarioTestContext<'_>,
    fn_ident: &syn::Ident,
    examples: Option<&ExampleTable>,
) -> Result<ScenarioSignature, TokenStream2> {
    let fixture_params = build_fixture_params(ctx.fixtures);
    let example_params = build_example_params(examples);
    let alias = runtime_compatibility_alias(ctx.runtime);
    // The effective harness is constant across the expansion, so it is
    // resolved once at the `scenarios!` boundary alongside its diagnostic.
    let effective_runtime = resolve_effective_runtime(ctx.runtime, alias, ctx.harness);
    let mut sig = build_test_signature(
        fn_ident,
        &fixture_params,
        &example_params,
        effective_runtime.is_async(),
    );
    bind_wildcard_fixtures(&mut sig).map_err(|err| err.to_compile_error())?;
    let (_args, fixture_setup) =
        extract_function_fixtures(&mut sig).map_err(|err| err.to_compile_error())?;
    let return_kind =
        resolve_scenario_return_kind(&mut sig, fixture_setup.has_result_fixtures, ctx.fixtures);

    Ok(ScenarioSignature {
        sig,
        return_kind,
        fixture_setup,
        effective_runtime,
    })
}
