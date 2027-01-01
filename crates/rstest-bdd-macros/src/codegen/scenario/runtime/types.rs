//! Shared data structures used by the runtime code generator.

use proc_macro2::TokenStream as TokenStream2;

use super::case_policy::CasePolicyTokens;
use crate::codegen::scenario::{
    FeaturePath,
    ScenarioName,
    ScenarioReturnKind,
    helpers::ProcessedStepTokens,
};

/// Grouped tokens for scenario steps.
#[derive(Debug)]
pub(crate) struct ProcessedSteps {
    /// Stores the internal `keyword_tokens` value.
    pub(crate) keyword_tokens: Vec<TokenStream2>,
    /// Stores the internal `values` value.
    pub(crate) values: Vec<TokenStream2>,
    /// Stores the internal `docstrings` value.
    pub(crate) docstrings: Vec<TokenStream2>,
    /// Stores the internal `tables` value.
    pub(crate) tables: Vec<TokenStream2>,
    /// One `Option<u32>` token per step, aligned with the other vectors.
    pub(crate) step_lines: Vec<TokenStream2>,
    /// One `(authored keyword, executed text)` token tuple per step.
    pub(crate) step_sources: Vec<TokenStream2>,
}

impl ProcessedSteps {
    /// Assemble the runtime step bundle from canonical processed steps and
    /// their source-line tokens.
    pub(crate) fn from_tokens(tokens: ProcessedStepTokens, step_lines: Vec<TokenStream2>) -> Self {
        let ProcessedStepTokens {
            keyword_tokens,
            values,
            docstrings,
            tables,
            step_sources,
        } = tokens;
        Self {
            keyword_tokens,
            values,
            docstrings,
            tables,
            step_lines,
            step_sources,
        }
    }
}

/// Effective tags and skip permission for one generated Examples row.
///
/// A row's tags are the union of the feature, scenario, and the `Examples:`
/// block that produced it, computed at macro-expansion time. Sibling blocks
/// never contribute to one another's cases. When macro execution migrates to
/// the runner, this is the value set that populates
/// `ScenarioPlanBuilder::tag` and `ScenarioPlanBuilder::allow_skipped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaseMetadata {
    /// Effective tags for this row.
    pub(crate) tags: Vec<String>,
    /// Whether this row's own effective tags permit skipping.
    pub(crate) allow_skipped: bool,
    /// Scenario title rendered against this row's values.
    ///
    /// The declaration template is substituted once per row at macro-expansion
    /// time, so the runtime reports the concrete case name rather than the
    /// `<placeholder>` text. Rows share one entry per generated case, so the
    /// hidden case index selects this row's title just as it selects its tags.
    pub(crate) display_name: String,
}

/// Shared metadata for scenario test generation.
#[derive(Debug, Clone)]
pub(crate) struct ScenarioMetadata<'a> {
    /// Stores the internal `feature_path` value.
    pub(crate) feature_path: &'a FeaturePath,
    /// Stores the internal `scenario_name` value.
    pub(crate) scenario_name: &'a ScenarioName,
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    pub(crate) rule_name: Option<&'a str>,
    /// Stores the internal `scenario_line` value.
    pub(crate) scenario_line: u32,
    /// Stores the internal `tags` value.
    pub(crate) tags: &'a [String],
    /// Stores the internal `block` value.
    pub(crate) block: &'a syn::Block,
    /// Scenario-wide skip permission for shapes without Examples.
    pub(crate) allow_skipped: bool,
    /// Per-row metadata for a scenario outline, in generated case order.
    pub(crate) cases: Option<Vec<CaseMetadata>>,
    /// Rendered `header = "value"` pairs per outline case, in case order.
    pub(crate) example_pairs: Option<Vec<String>>,
    /// Whether to generate async step execution code.
    pub(crate) is_async: bool,
    /// Expected return kind for the scenario body.
    pub(crate) return_kind: ScenarioReturnKind,
    /// Optional harness adapter type path for execution delegation.
    pub(crate) harness: Option<&'a syn::Path>,
    /// Optional `fn() -> Result<(), E>` guard evaluated before the first step.
    pub(crate) skip_unless: Option<&'a syn::Path>,
    /// Base harness API path selected once at the expansion boundary.
    pub(crate) harness_api_path: Option<TokenStream2>,
    /// Closed step-library scope for this scenario.
    pub(crate) scope: TokenStream2,
}

impl ScenarioMetadata<'_> {
    /// Borrow the metadata as the literal-producing input for code generation.
    ///
    /// The returned input borrows the per-case metadata from `self`, so its
    /// lifetime is the borrow's rather than the metadata's `'a`. The other
    /// fields are copied references that shorten to the same borrow.
    pub(crate) fn literals_input(&self) -> ScenarioLiteralsInput<'_> {
        ScenarioLiteralsInput {
            feature_path: self.feature_path,
            scenario_name: self.scenario_name,
            scenario_line: self.scenario_line,
            tags: self.tags,
            allow_skipped: self.allow_skipped,
            cases: self.cases.as_deref(),
        }
    }
}

/// Configuration for generating test tokens.
#[derive(Debug)]
pub(crate) struct TestTokensConfig<'a> {
    /// Stores the internal `processed_steps` value.
    pub(crate) processed_steps: ProcessedSteps,
    /// Stores the internal `metadata` value.
    pub(crate) metadata: ScenarioMetadata<'a>,
}

/// Configuration for generating test tokens for scenario outlines.
#[derive(Debug)]
pub(crate) struct OutlineTestTokensConfig<'a> {
    /// Processed steps for each retained Examples row (one set per row).
    pub(crate) all_rows_steps: Vec<ProcessedStepTokens>,
    /// One `Option<u32>` token per step; substitution leaves lines unchanged,
    /// so every row shares this array.
    pub(crate) step_lines: Vec<TokenStream2>,
    /// Metadata shared by each generated outline case.
    pub(crate) metadata: ScenarioMetadata<'a>,
}

#[derive(Debug)]
/// Internal data used by the macros implementation.
pub(super) struct ScenarioLiterals {
    /// Compile-time tag sets and skip decisions for this scenario's cases.
    pub(super) case_policy: super::case_policy::CasePolicyLiterals,
    /// Stores the internal `feature_literal` value.
    pub(super) feature_literal: syn::LitStr,
    /// Declaration title from the feature file, still containing any outline
    /// template placeholders.
    pub(super) declaration_name_literal: syn::LitStr,
    /// Per-row rendered titles for an Examples outline.
    ///
    /// `None` for a regular scenario or a placeholder-free outline, where the
    /// declaration title is already the runtime display name.
    pub(super) display_name_literals: Option<Vec<syn::LitStr>>,
    /// Stores the internal `scenario_line_literal` value.
    pub(super) scenario_line_literal: syn::LitInt,
}

#[derive(Debug, Clone, Copy)]
/// Internal data used by the macros implementation.
pub(crate) struct ScenarioLiteralsInput<'a> {
    /// Stores the internal `feature_path` value.
    pub(super) feature_path: &'a FeaturePath,
    /// Declaration title of the scenario.
    pub(super) scenario_name: &'a ScenarioName,
    /// Stores the internal `scenario_line` value.
    pub(super) scenario_line: u32,
    /// Scenario-wide tags for shapes without Examples.
    pub(super) tags: &'a [String],
    /// Scenario-wide skip permission for shapes without Examples.
    pub(super) allow_skipped: bool,
    /// Per-row metadata when the scenario has Examples.
    pub(super) cases: Option<&'a [CaseMetadata]>,
}

#[derive(Debug)]
/// Internal data used by the macros implementation.
pub(crate) struct CodeComponents {
    /// Stores the internal `step_executor` value.
    pub(super) step_executor: TokenStream2,
    /// Stores the internal `skip_extractor` value.
    pub(super) skip_extractor: TokenStream2,
    /// Stores the internal `scenario_guard` value.
    pub(super) scenario_guard: TokenStream2,
    /// Step declarations the guard and loop share (`__rstest_bdd_steps` etc.).
    pub(super) step_declarations: TokenStream2,
    /// Stores the internal `step_executor_loop` value.
    pub(super) step_executor_loop: TokenStream2,
    /// Stores the internal `skip_handler` value.
    pub(super) skip_handler: TokenStream2,
    /// Precondition binding evaluated before the fixture prelude or adapter.
    pub(super) skip_precondition: TokenStream2,
    /// Return shape expected from the scenario body.
    pub(super) return_kind: crate::codegen::scenario::ScenarioReturnKind,
    /// Steps declared outside the fixture prelude for precondition diagnostics.
    pub(super) precondition_steps: TokenStream2,
    /// Deferred failure publication and panic after the step loop.
    pub(super) failure_handler: TokenStream2,
}

/// Compile-time token inputs shared by plain and harness-delegated assembly.
///
/// The literals and the generated case policy are resolved once per expansion
/// and travel together: the policy's tag expressions refer to the metadata the
/// literals embed, so assembling one without the other cannot produce a valid
/// test.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScenarioTokenInputs<'a> {
    /// Feature path, scenario name, line, and case-policy literals.
    pub(super) literals: &'a ScenarioLiterals,
    /// Generated declarations, bindings, and tag expressions.
    pub(super) policy: &'a CasePolicyTokens,
}

#[derive(Debug, Clone, Copy)]
/// Internal data used by the macros implementation.
pub(super) struct TokenAssemblyContext<'a> {
    /// Stores the internal `ctx_prelude` value.
    pub(super) ctx_prelude: &'a [TokenStream2],
    /// Stores the internal `ctx_inserts` value.
    pub(super) ctx_inserts: &'a [TokenStream2],
    /// Stores the internal `ctx_postlude` value.
    pub(super) ctx_postlude: &'a [TokenStream2],
    /// Stores the internal `block` value.
    pub(super) block: &'a TokenStream2,
    /// Whether the direct (non-harness) assembly must report body completion
    /// before the guard can record a pass.
    ///
    /// Set for an awaited scenario placed directly in an `async fn`: the
    /// generated body is a future a caller may drop at a suspension point, so
    /// the guard records a pass only after `complete` has run. Harness bodies
    /// report completion inside the closure instead, and a blocking function
    /// cannot be abandoned.
    pub(super) complete_before_drop: bool,
}

impl<'a> TokenAssemblyContext<'a> {
    /// Documents the internal `new` item.
    pub(super) fn new(
        ctx_prelude: &'a [TokenStream2],
        ctx_inserts: &'a [TokenStream2],
        ctx_postlude: &'a [TokenStream2],
        block: &'a TokenStream2,
        complete_before_drop: bool,
    ) -> Self {
        Self {
            ctx_prelude,
            ctx_inserts,
            ctx_postlude,
            block,
            complete_before_drop,
        }
    }
}
