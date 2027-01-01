//! Classifier for typed harness-context extractor parameters (roadmap 12.2.1).
//!
//! A parameter whose type is `Harness<T>` or `HarnessMut<T>` requests the
//! harness-provided context stored under the reserved fixture key, with a
//! shared or exclusive borrow respectively. Recognizing the type here, before
//! `#[step_args]` and before the placeholder short-circuit, lets one stage own
//! every spelling and reject the combinations that would otherwise be consumed
//! by an earlier classifier.
//!
//! Recognition is syntactic (the macro sees tokens, not resolved types). A
//! foreign type that merely looks like an extractor fails to compile through
//! the sealed `HarnessView` trait, whose `on_unimplemented` diagnostic names
//! the `#[from(..)]` opt-out. An owned lookalike type with a reserved-key
//! spelling stays in this stage under the D40 compatibility exception; migrate
//! it with a non-extractor-shaped type alias to reach the legacy classifier.
//! Aliases and renamed imports are unsupported and documented as such.
//!
//! This module is a thin shell over `lifetimes`, which owns the type parsing
//! and rewriting.

use std::collections::HashSet;

use proc_macro2::Span;

use super::{super::ungroup_type, Arg, ExtractedArgs, normalize_param_name};

pub(crate) mod lifetimes;

#[cfg(test)]
mod docstring_precedence_tests;
#[cfg(test)]
mod grouped_reference_tests;
#[cfg(test)]
mod lifetime_tests;
#[cfg(test)]
mod precedence_tests;
#[cfg(test)]
mod tests;

use super::super::harness_borrow::HarnessAccess;

/// Diagnostic for `#[step_args]` combined with a harness extractor.
const WITH_STEP_ARGS_ERROR: &str =
    "`#[step_args]` cannot be combined with a harness extractor parameter";

/// Diagnostic for `#[harness_context]` combined with a harness extractor.
const WITH_MARKER_ERROR: &str = concat!(
    "`#[harness_context]` cannot be combined with a harness ",
    "extractor parameter; the extractor type already requests the ",
    "harness context",
);

/// Diagnostic for `#[datatable]` combined with a harness extractor.
const WITH_DATATABLE_ERROR: &str =
    "`#[datatable]` cannot be combined with a harness extractor parameter";

/// Diagnostic for the reserved `#[from(..)]` name on a harness extractor.
const WITH_RESERVED_FROM_ERROR: &str = concat!(
    "`#[from(rstest_bdd_harness_context)]` cannot be combined with a ",
    "harness extractor parameter",
);

/// Diagnostic for an extractor written behind a reference.
const BEHIND_REFERENCE_ERROR: &str = concat!(
    "a harness extractor is taken by reference; write `Harness<T>` ",
    "rather than `&Harness<T>` (`Harness` is `Copy`) or ",
    "`HarnessMut<T>` rather than `&mut HarnessMut<T>`",
);

/// Diagnostic for an extractor bound to a step-pattern placeholder.
const PLACEHOLDER_ERROR: &str = concat!(
    "a harness extractor parameter cannot bind a step-argument ",
    "placeholder",
);

/// Diagnostic for an extractor named after a reserved Gherkin parameter.
const RESERVED_NAME_ERROR: &str = concat!(
    "parameter name `{name}` is reserved for the {kind} argument; ",
    "rename the harness extractor",
);

/// How a harness-context parameter was written.
#[derive(Clone, PartialEq)]
pub(crate) enum HarnessForm {
    /// `Harness<T>` or `HarnessMut<T>`, carrying the context type.
    Extractor {
        /// The context type, emitted verbatim by code generation.
        ///
        /// Boxed so the classifier's request stays small; `syn::Type` is large
        /// and this is the only variant that carries one.
        inner: Box<syn::Type>,
    },
    /// A shared reference `&T`.
    Reference,
    /// An exclusive reference `&mut T`.
    MutReference,
    /// An owned `T`.
    Owned,
}

/// One extractor parameter's identifying data.
///
/// Grouped so the classifier stage takes one value per parameter rather than
/// a widening argument list.
pub(crate) struct ExtractorRequest<'a> {
    /// The parameter's diagnostic label.
    pub(crate) label: ParamLabel,
    /// The borrow request the written type expresses.
    pub(crate) request: HarnessRequest,
    /// Every placeholder the step pattern declared.
    pub(crate) declared: &'a HashSet<String>,
}

/// A classified request for the harness context.
#[derive(Clone, PartialEq)]
pub(crate) struct HarnessRequest {
    /// How the parameter borrows the context.
    pub(crate) access: HarnessAccess,
    /// The spelling the author used.
    pub(crate) form: HarnessForm,
}

/// A diagnostic label for one classified parameter.
///
/// Wildcards have no identifier; several may appear in one signature, so the
/// label carries the parameter's one-based position instead.
#[derive(Clone, Debug)]
pub(crate) enum ParamLabel {
    /// A named parameter, displayed as `` `cx` ``.
    Named(syn::Ident),
    /// A wildcard parameter, displayed as `` `_` (parameter 3) ``.
    Wildcard {
        /// One-based position among the step's parameters.
        position: usize,
        /// The wildcard's span, for diagnostics.
        span: Span,
    },
}

impl PartialEq for ParamLabel {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(left), Self::Named(right)) => left == right,
            (
                Self::Wildcard { position: left, .. },
                Self::Wildcard {
                    position: right, ..
                },
            ) => left == right,
            (Self::Named(_), Self::Wildcard { .. }) | (Self::Wildcard { .. }, Self::Named(_)) => {
                false
            }
        }
    }
}

impl std::fmt::Display for ParamLabel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Named(ident) => formatter.write_str(&ident.to_string()),
            Self::Wildcard { .. } => formatter.write_str("_"),
        }
    }
}

impl ParamLabel {
    /// The span diagnostics are reported at.
    pub(crate) fn span(&self) -> Span {
        match self {
            Self::Named(ident) => ident.span(),
            Self::Wildcard { span, .. } => *span,
        }
    }

    /// The label as it appears inside a diagnostic.
    pub(crate) fn display(&self) -> String {
        match self {
            Self::Named(ident) => format!("`{ident}`"),
            Self::Wildcard { position, .. } => format!("`_` (parameter {position})"),
        }
    }
}

/// Describe `ty` if it asks for the harness context through an extractor type.
///
/// Recognizes a path type whose final segment is exactly `Harness` or
/// `HarnessMut` with one context type and at most one outer lifetime, including
/// the same type behind a reference (which the classifier rejects with a
/// targeted diagnostic). Parenthesized and macro-forwarded referents are
/// unwrapped so the reference form is still recognized. Macro-forwarded `$ty`
/// fragments arrive inside an invisible group and are unwrapped before the
/// shape check.
pub(crate) fn extractor_shape(ty: &syn::Type) -> Option<HarnessRequest> {
    let ty = ungroup_type(ty);
    if let syn::Type::Reference(reference) = ty {
        let shape = lifetimes::parse(ungroup_type(&reference.elem))?;
        let access = if shape.is_mut {
            HarnessAccess::Exclusive
        } else {
            HarnessAccess::Shared
        };
        let form = if reference.mutability.is_some() {
            HarnessForm::MutReference
        } else {
            HarnessForm::Reference
        };
        return Some(HarnessRequest { access, form });
    }
    let shape = lifetimes::parse(ty)?;
    let access = if shape.is_mut {
        HarnessAccess::Exclusive
    } else {
        HarnessAccess::Shared
    };
    Some(HarnessRequest {
        access,
        form: HarnessForm::Extractor {
            inner: Box::new(shape.context),
        },
    })
}

/// Build the borrow request for a non-extractor harness-context spelling.
///
/// The marker, legacy, and parameter-named spellings borrow through a plain
/// reference or an owned clone; their access mode is read from the type.
/// Macro-forwarded `$ty` fragments arrive inside an invisible group and are
/// unwrapped before the reference check.
pub(crate) fn harness_request_for_type(ty: &syn::Type) -> HarnessRequest {
    match ungroup_type(ty) {
        syn::Type::Reference(reference) => {
            let form = if reference.mutability.is_some() {
                HarnessForm::MutReference
            } else {
                HarnessForm::Reference
            };
            let access = if reference.mutability.is_some() {
                HarnessAccess::Exclusive
            } else {
                HarnessAccess::Shared
            };
            HarnessRequest { access, form }
        }
        _ => HarnessRequest {
            access: HarnessAccess::Shared,
            form: HarnessForm::Owned,
        },
    }
}

/// Whether this parameter opted out of extractor recognition with `#[from]`.
///
/// A bare `#[from]` and `#[from(other_name)]` both mean "ordinary fixture, as
/// `#[from]` means everywhere else". Only the reserved harness-context name
/// keeps the parameter in the extractor stage, where it is rejected. Malformed
/// payloads are also treated as an opt-out, so the terminal classifier keeps
/// reporting them with its existing diagnostic.
pub(crate) fn reads_opt_out(arg: &syn::PatType) -> bool {
    arg.attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("from"))
        .any(|attribute| match &attribute.meta {
            syn::Meta::Path(_) | syn::Meta::NameValue(_) => true,
            syn::Meta::List(_) => attribute.parse_args::<syn::Ident>().map_or(true, |name| {
                name != rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE
            }),
        })
}

/// Classify a harness-extractor parameter, or report why it cannot be one.
///
/// The caller has already established that the type is extractor-shaped and
/// that no opt-out applies. On success this rewrites the parameter's type in
/// place (inserting `'_` for an elided outer lifetime), records the parameter
/// as the reserved-key fixture, and returns the inner context type for code
/// generation.
///
/// # Errors
///
/// Returns a targeted diagnostic for every combination the design rejects: a
/// reserved attribute or reserved `#[from(..)]` name, a placeholder binding, a
/// reserved parameter name, a reference to an extractor, a `'static` outer
/// lifetime, a named lifetime in the context type, or an unsized context.
pub(crate) fn classify_harness_extractor(
    st: &mut ExtractedArgs,
    arg: &mut syn::PatType,
    extractor: ExtractorRequest<'_>,
) -> syn::Result<()> {
    let ExtractorRequest {
        label,
        request,
        declared,
    } = extractor;
    if matches!(
        request.form,
        HarnessForm::Reference | HarnessForm::MutReference
    ) {
        return Err(syn::Error::new_spanned(&*arg.ty, BEHIND_REFERENCE_ERROR));
    }
    validate_attributes(arg)?;
    validate_label(&label, declared)?;
    let shape = lifetimes::parse(ungroup_type(&arg.ty)).ok_or_else(|| {
        syn::Error::new_spanned(&*arg.ty, "recognized extractor type could not be parsed")
    })?;
    lifetimes::validate_context(&shape)?;
    let user_ty = lifetimes::user_type(&shape)?;
    let wrapper_ty = lifetimes::wrapper_type(&shape)?;
    *arg.ty = user_ty;
    let name = syn::Ident::new(rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE, label.span());
    st.push(Arg::Fixture {
        pat: label,
        name,
        ty: wrapper_ty,
        harness: Some(request),
    });
    Ok(())
}

/// Reject the attributes that mean something else on a step parameter.
fn validate_attributes(arg: &syn::PatType) -> syn::Result<()> {
    for (attribute, message) in [
        ("step_args", WITH_STEP_ARGS_ERROR),
        ("harness_context", WITH_MARKER_ERROR),
        ("datatable", WITH_DATATABLE_ERROR),
    ] {
        if arg
            .attrs
            .iter()
            .any(|candidate| candidate.path().is_ident(attribute))
        {
            return Err(syn::Error::new_spanned(arg, message));
        }
    }
    let reserved_from = arg
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("from"))
        .any(|attribute| {
            matches!(&attribute.meta, syn::Meta::List(_))
                && attribute
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|name| name == rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE)
        });
    if reserved_from {
        return Err(syn::Error::new_spanned(arg, WITH_RESERVED_FROM_ERROR));
    }
    Ok(())
}

/// Reject a wildcard or placeholder binding that the extraction cannot support.
fn validate_label(label: &ParamLabel, placeholders: &HashSet<String>) -> syn::Result<()> {
    let ParamLabel::Named(pat) = label else {
        return Ok(());
    };
    if placeholders.contains(normalize_param_name(&pat.to_string())) {
        return Err(syn::Error::new(
            pat.span(),
            format!("{PLACEHOLDER_ERROR}: `{pat}`"),
        ));
    }
    for (name, kind) in [("datatable", "data-table"), ("docstring", "doc-string")] {
        if pat == name {
            return Err(syn::Error::new(
                pat.span(),
                RESERVED_NAME_ERROR
                    .replace("{name}", name)
                    .replace("{kind}", kind),
            ));
        }
    }
    Ok(())
}

/// The context type of a recognized extractor form, if it has one.
pub(crate) fn extractor_inner(request: &HarnessRequest) -> Option<&syn::Type> {
    match &request.form {
        HarnessForm::Extractor { inner } => Some(inner.as_ref()),
        HarnessForm::Reference | HarnessForm::MutReference | HarnessForm::Owned => None,
    }
}
