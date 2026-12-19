//! Compile-time harness-borrow conflict detection (roadmap 12.2.1).
//!
//! Generated step wrappers acquire every harness-context guard before calling
//! the step and hold them until it returns (ADR-0012). A signature that asks
//! for the context exclusively more than once, or exclusively and shared at the
//! same time, therefore cannot succeed on any run; before this module it failed
//! at run time with a misleading missing-fixture error.
//!
//! [`check_harness_borrows`] projects the classified arguments onto the access
//! modes of the reserved key, calls the pure kernel in `kernel`, and renders
//! the reported conflict at the parameter that causes it. The kernel is
//! machine-checked in `verus/harness_borrow/`; see ADR-0040.

use proc_macro2::Span;

use super::{Arg, classify::harness_extractor::ParamLabel};

mod kernel;

#[cfg(test)]
mod oracle;
#[cfg(test)]
mod signature_model;
#[cfg(test)]
mod signature_props;
#[cfg(test)]
mod signature_tests;
#[cfg(test)]
mod tests;

pub(crate) use kernel::{BorrowConflict, HarnessAccess};

/// Project classified arguments onto their harness access modes.
///
/// Every spelling of the harness-context request contributes its mode; every
/// other parameter contributes `None`.
pub(crate) fn access_requests(args: &[Arg]) -> Vec<Option<HarnessAccess>> {
    args.iter()
        .map(|arg| {
            arg.as_fixture()
                .and_then(|fixture| fixture.harness)
                .map(|request| request.access)
        })
        .collect()
}

/// Reject a signature whose harness borrows cannot all be held at once.
///
/// # Errors
///
/// Returns an error spanned at the earliest incompatible parameter, naming both
/// that parameter and the earlier request it conflicts with.
pub(crate) fn check_harness_borrows(args: &[Arg]) -> syn::Result<()> {
    let requests = access_requests(args);
    let Some(conflict) = kernel::first_harness_conflict(&requests) else {
        return Ok(());
    };
    Err(conflict_error(args, conflict))
}

/// The label, written type, and access mode of one harness parameter.
fn request_details(arg: &Arg) -> Option<(&ParamLabel, String, HarnessAccess)> {
    let fixture = arg.as_fixture()?;
    let request = fixture.harness?;
    Some((fixture.pat, type_text(fixture.ty), request.access))
}

/// Render a type for a diagnostic.
///
/// `TokenStream`'s display inserts spaces between tokens, which is stable and
/// matches the `stringify!` rendering the run-time diagnostics already use.
fn type_text(ty: &syn::Type) -> String { quote::quote!(#ty).to_string() }

/// The word used for an access mode in the conflict diagnostic.
const fn access_word(access: HarnessAccess) -> &'static str {
    match access {
        HarnessAccess::Shared => "shared",
        HarnessAccess::Exclusive => "exclusively",
    }
}

/// Build the diagnostic for a reported conflict.
fn conflict_error(args: &[Arg], conflict: BorrowConflict) -> syn::Error {
    let request = args.get(conflict.request).and_then(request_details);
    let earlier = args.get(conflict.earlier).and_then(request_details);
    let (
        Some((request_label, request_ty, request_access)),
        Some((earlier_label, earlier_ty, earlier_access)),
    ) = (request, earlier)
    else {
        return syn::Error::new(
            Span::call_site(),
            concat!(
                "conflicting harness-context borrows: the reported parameters are not ",
                "harness requests",
            ),
        );
    };
    syn::Error::new(
        request_label.span(),
        format!(
            concat!(
                "conflicting harness-context borrows: {} borrows the harness context {} ",
                "(`{request_ty}`) while {} already borrows it {} (`{earlier_ty}`); ",
                "a step may hold one exclusive borrow or any number of shared borrows",
            ),
            request_label.display(),
            access_word(request_access),
            earlier_label.display(),
            access_word(earlier_access),
            request_ty = request_ty,
            earlier_ty = earlier_ty,
        ),
    )
}
