//! Outer-lifetime handling for recognized harness-extractor types.
//!
//! The macro must make the documented elided spelling (`Harness<T>`) lint-clean
//! under `elided_lifetimes_in_paths` without rewriting anything the author
//! wrote. It therefore inserts `'_` only when the outer borrow lifetime is
//! absent, leaves a `'_` or a function-declared lifetime as written in the
//! re-emitted signature, and always emits `'_` in the generated wrapper, which
//! cannot name the author's lifetimes. The context type itself is never
//! rewritten; a named lifetime inside it is rejected because the context must
//! be `'static`.

use syn::{
    AngleBracketedGenericArguments,
    GenericArgument,
    Lifetime,
    PathArguments,
    Type,
    TypePath,
    punctuated::Punctuated,
    spanned::Spanned,
};

/// A recognized `Harness<T>` / `HarnessMut<T>` type, decomposed for rewriting.
pub(super) struct ExtractorShape {
    /// The path as written, for rebuilding with a different outer lifetime.
    path: syn::Path,
    /// The written outer lifetime, when one is present.
    lifetime: Option<Lifetime>,
    /// The context type; emitted verbatim.
    pub(super) context: Type,
    /// Whether the final segment is `HarnessMut`.
    pub(super) is_mut: bool,
}

/// Parse the extractor shape of `ty`, ignoring the path prefix.
///
/// The final segment must be exactly `Harness` or `HarnessMut`, must not be
/// reached through a qualified self, and must carry one type argument and at
/// most one lifetime argument. Anything else is not extractor-shaped, so an
/// ordinary fixture whose path happens to end in another name follows the
/// existing pipeline.
pub(super) fn parse(ty: &Type) -> Option<ExtractorShape> {
    let Type::Path(TypePath {
        qself: None, path, ..
    }) = ty
    else {
        return None;
    };
    let segment = path.segments.last()?;
    let is_mut = if segment.ident == "HarnessMut" {
        true
    } else if segment.ident == "Harness" {
        false
    } else {
        return None;
    };
    let PathArguments::AngleBracketed(AngleBracketedGenericArguments { args, .. }) =
        &segment.arguments
    else {
        return None;
    };
    let (lifetime, context) = fold_arguments(args)?;
    Some(ExtractorShape {
        path: path.clone(),
        lifetime,
        context,
        is_mut,
    })
}

/// Split the generic arguments into the optional outer lifetime and the one
/// context type, rejecting any other shape.
fn fold_arguments(
    args: &Punctuated<GenericArgument, syn::Token![,]>,
) -> Option<(Option<Lifetime>, Type)> {
    let mut lifetime = None;
    let mut context = None;
    for argument in args {
        match argument {
            GenericArgument::Lifetime(outer) if lifetime.is_none() => {
                lifetime = Some(outer.clone());
            }
            GenericArgument::Type(inner) if context.is_none() => context = Some(inner.clone()),
            _ => return None,
        }
    }
    Some((lifetime, context?))
}

/// Rebuild the type with `outer` as its borrow lifetime.
fn with_outer_lifetime(shape: &ExtractorShape, outer: Lifetime) -> Type {
    let mut path = shape.path.clone();
    if let Some(segment) = path.segments.last_mut()
        && let PathArguments::AngleBracketed(arguments) = &mut segment.arguments
    {
        let mut rebuilt: Punctuated<GenericArgument, syn::Token![,]> = Punctuated::new();
        rebuilt.push(GenericArgument::Lifetime(outer));
        rebuilt.push(GenericArgument::Type(shape.context.clone()));
        arguments.args = rebuilt;
    }
    Type::Path(TypePath {
        qself: None,
        path,
        attrs: Vec::new(),
    })
}

/// The type to re-emit in the user's signature (D20).
///
/// An absent lifetime becomes `'_`; a written `'_` or named lifetime is kept.
///
/// # Errors
///
/// Returns an error for an explicit `'static` outer lifetime, which a
/// wrapper-local borrow can never satisfy.
pub(super) fn user_type(shape: &ExtractorShape) -> syn::Result<Type> {
    let outer = match &shape.lifetime {
        Some(lifetime) if lifetime.ident == "static" => {
            return Err(syn::Error::new(
                lifetime.span(),
                "a harness extractor cannot use the `'static` borrow lifetime",
            ));
        }
        Some(lifetime) => lifetime.clone(),
        None => Lifetime::new("'_", shape.context.span()),
    };
    Ok(with_outer_lifetime(shape, outer))
}

/// The type recorded for the generated wrapper (D20).
///
/// The wrapper always borrows locally, so the outer lifetime is `'_`.
///
/// # Errors
///
/// Returns an error for an explicit `'static` outer lifetime; see
/// [`user_type`].
pub(super) fn wrapper_type(shape: &ExtractorShape) -> syn::Result<Type> {
    if shape
        .lifetime
        .as_ref()
        .is_some_and(|lifetime| lifetime.ident == "static")
    {
        return Err(syn::Error::new(
            shape.context.span(),
            "a harness extractor cannot use the `'static` borrow lifetime",
        ));
    }
    Ok(with_outer_lifetime(
        shape,
        Lifetime::new("'_", shape.context.span()),
    ))
}

/// Validate the context type's lifetime, size, and shape.
///
/// # Errors
///
/// Returns an error when the context type carries any lifetime other than
/// `'static`, including an elided `'_` (the context is stored for the whole
/// scenario, so a borrowed lifetime cannot satisfy the requirement and the
/// generated guard cannot name it), or when it is unsized (`str`, a slice, a
/// trait object, or `impl Trait`). Other unsized contexts are rejected by the
/// `Any` bound at monomorphization.
pub(super) fn validate_context(shape: &ExtractorShape) -> syn::Result<()> {
    if let Some(lifetime) = non_static_lifetime(&shape.context) {
        return Err(syn::Error::new(
            lifetime.span(),
            format!(
                concat!(
                    "a harness extractor's context type must be `'static`; ",
                    "remove the lifetime `{lifetime}`",
                ),
                lifetime = lifetime,
            ),
        ));
    }
    if is_unsized_context(&shape.context) {
        return Err(syn::Error::new(
            shape.context.span(),
            concat!(
                "a harness extractor's context type must be sized and `'static`; ",
                "this type is unsized",
            ),
        ));
    }
    Ok(())
}

/// Find the first lifetime inside `ty` that is not `'static`, if any.
///
/// An elided `'_` counts: the context is stored for the whole scenario, so a
/// borrowed lifetime cannot satisfy the `'static` requirement, and rejecting
/// it here produces a targeted diagnostic instead of the generated code's
/// "missing lifetime specifier" error.
fn non_static_lifetime(ty: &Type) -> Option<Lifetime> {
    let mut lifetimes = Vec::new();
    collect_lifetimes(ty, &mut lifetimes);
    lifetimes
        .into_iter()
        .find(|lifetime| lifetime.ident != "static")
}

/// Collect every lifetime token in `ty`'s token stream.
///
/// A lifetime is a `'` punctuation glued to an identifier. Comments and
/// literals cannot produce that pair, so this is exact for type syntax without
/// pulling in the visitor API. Token groups (tuples, arrays, parenthesized
/// types) keep their own streams, so the scan descends into them.
fn collect_lifetimes(ty: &Type, lifetimes: &mut Vec<Lifetime>) {
    collect_stream(quote::ToTokens::to_token_stream(ty), lifetimes);
}

/// Collect lifetimes from one token stream, descending into groups.
fn collect_stream(stream: proc_macro2::TokenStream, lifetimes: &mut Vec<Lifetime>) {
    use proc_macro2::{Spacing, TokenTree};

    let tokens: Vec<_> = stream.into_iter().collect();
    let mut index = 0;
    while index < tokens.len() {
        // The final token can still be a group (a tuple or array context), so
        // the apostrophe pair is only attempted when a following token exists.
        let is_apostrophe = matches!(
            tokens.get(index),
            Some(TokenTree::Punct(punct))
                if punct.as_char() == '\'' && punct.spacing() == Spacing::Joint
        );
        if is_apostrophe && let Some(TokenTree::Ident(ident)) = tokens.get(index + 1) {
            lifetimes.push(Lifetime::new(&format!("'{ident}"), ident.span()));
            index += 2;
            continue;
        }
        if let Some(TokenTree::Group(group)) = tokens.get(index) {
            collect_stream(group.stream(), lifetimes);
        }
        index += 1;
    }
}

/// Whether `ty` is a context the step macros cannot support (D18).
fn is_unsized_context(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Slice(_) | Type::TraitObject(_) | Type::ImplTrait(_)
    ) || matches!(
        ty,
        Type::Path(path) if path.qself.is_none() && path.path.is_ident("str")
    )
}
