//! Private parameter-role evidence extracted while indexing step signatures.
//!
//! The shared binding derivation in `rstest-bdd-patterns` decides which
//! placeholder a parameter claims, once each parameter's role (named capture,
//! excluded Gherkin or harness argument, or `#[step_args]` bundle) is known.
//! The proc-macro classifier derives those roles from `syn` items; this module
//! mirrors that classification for the language server's index so the
//! signature diagnostic can call the same derivation.
//!
//! The order mirrors the macro's extraction pipeline: harness extractors,
//! `#[step_args]`, `#[harness_context]`, the reserved `DataTable`/`DocString`
//! arguments, then the placeholder/fixture fallback. The evidence is
//! deliberately conservative: a parameter whose role cannot be proven from the
//! indexed signature (a receiver, a non-identifier pattern, a malformed
//! marker, a rejected extractor form, conflicting role attributes, or an
//! unrecognized type for a reserved identifier) marks the signature incomplete,
//! and the diagnostic reports nothing for an incomplete signature rather than
//! risking a false arity mismatch.
//!
//! This module keeps the public indexing surface untouched: the evidence
//! travels through crate-private indexing results and the registry's private
//! side map, never through the public `IndexedStepParameter` records.

use rstest_bdd_patterns::{
    binding::{ParameterFacts, ParameterRole},
    step_pattern::compare_key,
};

mod type_shape;

use type_shape::{
    extractor_shape,
    is_cached_table_type,
    is_datatable_type,
    is_string_type,
    ungroup,
};

/// The reserved fixture key for the harness context.
///
/// `rstest_bdd_policy` is not a dependency of the server; this literal mirrors
/// the macro's `HARNESS_CONTEXT_FIXTURE` and is pinned by the evidence tests.
const HARNESS_CONTEXT_FIXTURE: &str = "rstest_bdd_harness_context";

/// Parameter-role evidence for one indexed step function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StepParameterEvidence {
    /// One fact per parameter, in source order.
    parameters: Vec<ParameterFacts>,
    /// Whether every parameter's role was proven from the signature.
    complete: bool,
}

/// Parameter-role evidence for every step function in one indexed file.
///
/// Stores one evidence record per indexed step in source order, so callers
/// that need evidence for a single definition can look it up by its index in
/// the file's step list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileParameterEvidence {
    /// Evidence per step definition, in the same order as the file's steps.
    steps: Vec<StepParameterEvidence>,
}

impl FileParameterEvidence {
    /// Build file evidence from an ordered list of step evidence records.
    pub(super) fn new(steps: Vec<StepParameterEvidence>) -> Self { Self { steps } }

    /// The evidence records in step order.
    pub(crate) fn as_slice(&self) -> &[StepParameterEvidence] { &self.steps }

    /// The number of evidence records.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize { self.steps.len() }
}

impl StepParameterEvidence {
    /// Build evidence for one function signature.
    pub(super) fn classify(
        inputs: &syn::punctuated::Punctuated<syn::FnArg, syn::token::Comma>,
    ) -> Self {
        let mut parameters = Vec::with_capacity(inputs.len());
        let mut complete = true;
        for input in inputs {
            let (facts, proven) = classify_argument(input);
            complete &= proven;
            parameters.push(facts);
        }
        Self {
            parameters,
            complete,
        }
    }

    /// The parameter facts, in source order.
    pub(crate) fn parameters(&self) -> &[ParameterFacts] { &self.parameters }

    /// Whether every parameter's role was proven from the signature.
    pub(crate) const fn is_complete(&self) -> bool { self.complete }
}

/// Classify one parameter, reporting whether its role is proven.
fn classify_argument(input: &syn::FnArg) -> (ParameterFacts, bool) {
    let syn::FnArg::Typed(pat_type) = input else {
        // A receiver is rejected by the macro; it cannot bind a placeholder.
        return (ParameterFacts::unnamed(), false);
    };
    let syn::Pat::Ident(pat_ident) = &*pat_type.pat else {
        return (ParameterFacts::unnamed(), false);
    };
    let ident = pat_ident.ident.to_string();
    classify_typed_argument(pat_type, &ident)
}

/// Classify one named parameter from its attributes and type shape.
fn classify_typed_argument(pat_type: &syn::PatType, ident: &str) -> (ParameterFacts, bool) {
    if let Some(classified) = extractor_stage(pat_type, ident) {
        return classified;
    }
    if let Some(classified) = marked_stage(pat_type, ident, "step_args") {
        return classified;
    }
    if let Some(classified) = marked_stage(pat_type, ident, "harness_context") {
        return classified;
    }
    if let Some(classified) = gherkin_argument_stage(pat_type, ident) {
        return classified;
    }
    terminal_stage(pat_type, ident)
}

/// Classify a parameter carrying a marker attribute, if it is valid.
///
/// Returns `None` when the attribute is absent so later stages can run. A
/// repeated attribute, one that takes arguments, or one combined with a
/// conflicting role is reported incomplete.
fn marked_stage(
    pat_type: &syn::PatType,
    ident: &str,
    marker: &str,
) -> Option<(ParameterFacts, bool)> {
    let count = count_attr(pat_type, marker);
    if count == 0 {
        return None;
    }
    let malformed = count > 1
        || pat_type
            .attrs
            .iter()
            .filter(|attr| last_segment_is(attr, marker))
            .any(|attr| !matches!(attr.meta, syn::Meta::Path(_)));
    if malformed {
        return Some((ParameterFacts::unnamed(), false));
    }
    let conflicts: &[&str] = if marker == "step_args" {
        &["from", "harness_context", "datatable"]
    } else {
        &["from", "step_args", "datatable"]
    };
    let rejected = conflicts.iter().any(|name| count_attr(pat_type, name) > 0)
        || matches!(marker, "step_args" if matches!(ungroup(&pat_type.ty), syn::Type::Reference(_)));
    if rejected {
        return Some((ParameterFacts::unnamed(), false));
    }
    let role = if marker == "step_args" {
        ParameterRole::Bundle
    } else {
        ParameterRole::Excluded
    };
    Some((named(ident, role), true))
}

/// Classify a `DataTable` or `DocString` parameter, if recognized.
///
/// Returns `None` when the parameter is neither reserved Gherkin argument, so
/// the terminal stage can treat it as a placeholder or fixture. A recognized
/// parameter whose form the macro rejects is reported incomplete.
fn gherkin_argument_stage(pat_type: &syn::PatType, ident: &str) -> Option<(ParameterFacts, bool)> {
    let marker_count = count_attr(pat_type, "datatable");
    if marker_count > 0 {
        let malformed = marker_count > 1
            || pat_type
                .attrs
                .iter()
                .filter(|attr| last_segment_is(attr, "datatable"))
                .any(|attr| !matches!(attr.meta, syn::Meta::Path(_)));
        let rejected = malformed || ident == "docstring" || count_attr(pat_type, "from") > 0;
        if rejected {
            return Some((ParameterFacts::unnamed(), false));
        }
        return Some((named(ident, ParameterRole::GherkinArgument), true));
    }
    if ident == "datatable" {
        let canonical = is_datatable_type(&pat_type.ty) || is_cached_table_type(&pat_type.ty);
        return Some((named(ident, ParameterRole::GherkinArgument), canonical));
    }
    if ident == "docstring" {
        return Some((
            named(ident, ParameterRole::GherkinArgument),
            is_string_type(&pat_type.ty),
        ));
    }
    None
}

/// Classify a parameter that reaches the terminal placeholder/fixture stage.
///
/// Mirrors the macro: a malformed `#[from]` is rejected, a valid `#[from]`
/// yields a named capture (explicitly named when the payload had an
/// identifier, otherwise using the implicit comparison rule), and any other
/// parameter is a named capture that may claim a placeholder.
fn terminal_stage(pat_type: &syn::PatType, ident: &str) -> (ParameterFacts, bool) {
    match from_attribute(pat_type) {
        Some(FromAttribute::Malformed) => (ParameterFacts::unnamed(), false),
        Some(FromAttribute::Named(Some(explicit))) => (
            ParameterFacts::identifier(ident)
                .with_role(ParameterRole::NamedCapture)
                .with_explicit_name(explicit),
            true,
        ),
        Some(FromAttribute::Named(None)) | None => {
            (named(ident, ParameterRole::NamedCapture), true)
        }
    }
}

/// Classify a parameter recognized by the harness-extractor stage.
///
/// Returns `None` when no extractor shape is recognized, or when `#[from]` or
/// a reserved-key reference spelling makes the parameter opt out so later
/// stages see it. A recognized but rejected extractor is reported incomplete.
fn extractor_stage(pat_type: &syn::PatType, ident: &str) -> Option<(ParameterFacts, bool)> {
    if reads_extractor_opt_out(pat_type) || reserved_key_on_reference(pat_type, ident) {
        return None;
    }
    let shape = extractor_shape(&pat_type.ty)?;
    let rejected = shape.behind_reference
        || ["step_args", "harness_context", "datatable"]
            .iter()
            .any(|name| count_attr(pat_type, name) > 0)
        || has_from_named(pat_type, HARNESS_CONTEXT_FIXTURE)
        || ident == "datatable"
        || ident == "docstring"
        || shape.rejected_lifetime;
    if rejected {
        return Some((ParameterFacts::unnamed(), false));
    }
    Some((named(ident, ParameterRole::Excluded), true))
}

/// Build facts for a named parameter with a role.
fn named(ident: &str, role: ParameterRole) -> ParameterFacts {
    ParameterFacts::identifier(ident).with_role(role)
}

/// Result of inspecting the `#[from]` attributes on a parameter.
enum FromAttribute {
    /// Exactly one bare `#[from]` or `#[from(name)]`.
    Named(Option<String>),
    /// More than one `#[from]`, or one with an unexpected payload.
    Malformed,
}

/// Inspect every `#[from]` attribute on a parameter without mutating it.
fn from_attribute(pat_type: &syn::PatType) -> Option<FromAttribute> {
    let mut seen = 0usize;
    let mut named: Option<String> = None;
    let mut malformed = false;
    for attr in &pat_type.attrs {
        if !attr.path().is_ident("from") {
            continue;
        }
        seen += 1;
        if seen > 1 {
            malformed = true;
            continue;
        }
        match &attr.meta {
            syn::Meta::Path(_) => {}
            syn::Meta::List(_) => match attr.parse_args::<syn::Ident>() {
                Ok(ident) => named = Some(ident.to_string()),
                Err(_) => malformed = true,
            },
            syn::Meta::NameValue(_) => malformed = true,
        }
    }
    if seen == 0 {
        return None;
    }
    if malformed {
        Some(FromAttribute::Malformed)
    } else {
        Some(FromAttribute::Named(named))
    }
}

/// Whether `attr`'s final path segment is `name`.
fn last_segment_is(attr: &syn::Attribute, name: &str) -> bool {
    attr.path()
        .segments
        .last()
        .is_some_and(|segment| segment.ident == name)
}

/// Count the attributes on `pat_type` whose final path segment is `name`.
fn count_attr(pat_type: &syn::PatType, name: &str) -> usize {
    pat_type
        .attrs
        .iter()
        .filter(|attr| last_segment_is(attr, name))
        .count()
}

/// Whether `pat_type` carries a `#[from(<name>)]` attribute naming `name`.
fn has_from_named(pat_type: &syn::PatType, name: &str) -> bool {
    pat_type.attrs.iter().any(|attr| {
        attr.path().is_ident("from")
            && matches!(attr.meta, syn::Meta::List(_))
            && attr
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == name)
    })
}

/// Whether this parameter opted out of extractor recognition with `#[from]`.
///
/// Mirrors the macro: a bare `#[from]`, a malformed payload, or
/// `#[from(other)]` keeps the parameter out of the extractor stage; only the
/// reserved harness-context name keeps it there.
fn reads_extractor_opt_out(pat_type: &syn::PatType) -> bool {
    pat_type
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("from"))
        .any(|attribute| match &attribute.meta {
            syn::Meta::Path(_) | syn::Meta::NameValue(_) => true,
            syn::Meta::List(_) => !attribute
                .parse_args::<syn::Ident>()
                .is_ok_and(|name| name == HARNESS_CONTEXT_FIXTURE),
        })
}

/// Whether `arg` names the harness context through a reserved-key spelling on
/// a reference type.
///
/// Mirrors the macro: a reference whose referent happens to end in `Harness` or
/// `HarnessMut` keeps its legacy meaning when the parameter carries
/// `#[harness_context]`, `#[from(rstest_bdd_harness_context)]`, or is itself
/// named `rstest_bdd_harness_context` after the shared comparison key.
fn reserved_key_on_reference(pat_type: &syn::PatType, ident: &str) -> bool {
    if !matches!(ungroup(&pat_type.ty), syn::Type::Reference(_)) {
        return false;
    }
    let has_marker = count_attr(pat_type, "harness_context") > 0;
    let has_reserved_from = has_from_named(pat_type, HARNESS_CONTEXT_FIXTURE);
    let named_reserved = compare_key(ident) == HARNESS_CONTEXT_FIXTURE;
    has_marker || has_reserved_from || named_reserved
}

#[cfg(test)]
mod role_props;
#[cfg(test)]
mod tests;
