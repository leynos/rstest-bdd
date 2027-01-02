//! Type- and name-shape predicates for indexed step-parameter evidence.
//!
//! These helpers mirror the proc-macro classifier's syntactic type checks:
//! harness-extractor recognition, the lifetime and size restrictions the macro
//! applies to an extractor context, and the reserved DataTable/DocString type
//! chains. Keeping them in a child module leaves the role pipeline in
//! `evidence.rs` focused on classification order.

/// Result of inspecting a type for an extractor shape.
pub(super) struct ExtractorShape {
    /// Whether the type is a reference to an extractor, which the macro
    /// rejects.
    pub(super) behind_reference: bool,
    /// Whether the outer lifetime is `'static` or the context is unsized or
    /// borrows a non-`'static` lifetime, all rejected by the macro.
    pub(super) rejected_lifetime: bool,
}

/// Recognize a `Harness<T>` / `HarnessMut<T>` type, mirroring the macro.
///
/// The final path segment must be exactly `Harness` or `HarnessMut`, not
/// reached through a qualified self, and must carry one type argument and at
/// most one lifetime argument. Groups are unwrapped, and a reference around
/// the extractor is recognized but flagged as behind a reference.
pub(super) fn extractor_shape(ty: &syn::Type) -> Option<ExtractorShape> {
    let ty = ungroup(ty);
    if let syn::Type::Reference(reference) = ty {
        let context = extractor_context(ungroup(&reference.elem))?;
        return Some(ExtractorShape {
            behind_reference: true,
            rejected_lifetime: context.is_rejected(),
        });
    }
    let context = extractor_context(ty)?;
    Some(ExtractorShape {
        behind_reference: false,
        rejected_lifetime: context.is_rejected(),
    })
}

/// The lifetime and size facts parsed from a `Harness<T>` shape.
struct ExtractorContext {
    /// Whether the outer lifetime argument is `'static`.
    has_static_outer: bool,
    /// Whether the context carries a non-`'static` lifetime, or is a known
    /// unsized form the macro rejects.
    invalid_context: bool,
}

impl ExtractorContext {
    /// Whether the macro rejects this extractor shape.
    const fn is_rejected(&self) -> bool { self.has_static_outer || self.invalid_context }
}

/// Parse the generic arguments of a `Harness`/`HarnessMut` final segment.
fn extractor_context(ty: &syn::Type) -> Option<ExtractorContext> {
    let (lifetime, context) = extractor_arguments(ty)?;
    let has_static_outer = lifetime.is_some_and(|lt| lt.ident == "static");
    let invalid_context = contains_non_static_lifetime(context) || is_unsized_type(context);
    Some(ExtractorContext {
        has_static_outer,
        invalid_context,
    })
}

/// Borrow the optional outer lifetime and context type of a `Harness` shape.
fn extractor_arguments(ty: &syn::Type) -> Option<(Option<&syn::Lifetime>, &syn::Type)> {
    let syn::Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if !matches!(segment.ident.to_string().as_str(), "Harness" | "HarnessMut") {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    extractor_shaped_arguments(arguments)
}

/// Split a `Harness` argument list into the optional outer lifetime and
/// context type, rejecting any other argument.
fn extractor_shaped_arguments(
    arguments: &syn::AngleBracketedGenericArguments,
) -> Option<(Option<&syn::Lifetime>, &syn::Type)> {
    let mut lifetime = None;
    let mut context = None;
    for argument in &arguments.args {
        match argument {
            syn::GenericArgument::Lifetime(outer) if lifetime.is_none() => lifetime = Some(outer),
            syn::GenericArgument::Type(inner) if context.is_none() => context = Some(inner),
            _ => return None,
        }
    }
    Some((lifetime, context?))
}

/// Whether `ty` mentions a lifetime other than `'static`.
fn contains_non_static_lifetime(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Reference(reference) => {
            reference
                .lifetime
                .as_ref()
                .is_some_and(|lt| lt.ident != "static")
                || contains_non_static_lifetime(&reference.elem)
        }
        syn::Type::Path(path) => {
            path.qself
                .as_ref()
                .is_some_and(|qself| contains_non_static_lifetime(&qself.ty))
                || path.path.segments.iter().any(|segment| {
                    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
                        return false;
                    };
                    arguments.args.iter().any(|argument| match argument {
                        syn::GenericArgument::Lifetime(lt) => lt.ident != "static",
                        syn::GenericArgument::Type(inner) => contains_non_static_lifetime(inner),
                        _ => false,
                    })
                })
        }
        syn::Type::Tuple(tuple) => tuple.elems.iter().any(contains_non_static_lifetime),
        syn::Type::Slice(slice) => contains_non_static_lifetime(&slice.elem),
        syn::Type::Array(array) => contains_non_static_lifetime(&array.elem),
        syn::Type::Paren(paren) => contains_non_static_lifetime(&paren.elem),
        syn::Type::Group(group) => contains_non_static_lifetime(&group.elem),
        syn::Type::Ptr(pointer) => contains_non_static_lifetime(&pointer.elem),
        syn::Type::TraitObject(object) => object.bounds.iter().any(
            |bound| matches!(bound, syn::TypeParamBound::Lifetime(lt) if lt.ident != "static"),
        ),
        _ => false,
    }
}

/// Whether `ty` is an unsized form the macro's extractor validation rejects.
fn is_unsized_type(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Slice(_) | syn::Type::TraitObject(_) | syn::Type::ImplTrait(_) => true,
        syn::Type::Path(path) => path.path.is_ident("str"),
        syn::Type::Group(group) => is_unsized_type(&group.elem),
        syn::Type::Paren(paren) => is_unsized_type(&paren.elem),
        _ => false,
    }
}

/// Strip parenthesized and macro-forwarded groups around a type.
pub(super) fn ungroup(ty: &syn::Type) -> &syn::Type {
    match ty {
        syn::Type::Paren(paren) => ungroup(&paren.elem),
        syn::Type::Group(group) => ungroup(&group.elem),
        other => other,
    }
}

/// Whether `ty` is a chain of single-generic path types naming `seq` in order.
///
/// Mirrors the macro's `type_shape::is_type_seq`: only the final segment of
/// each path counts, the walk descends through the first generic type
/// argument, and a first argument that is a lifetime or const is unfollowable.
fn is_type_seq(ty: &syn::Type, seq: &[&str]) -> bool {
    let [name, rest @ ..] = seq else {
        return true;
    };
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    if segment.ident != name {
        return false;
    }
    if rest.is_empty() {
        return !has_unfollowable_generic(segment);
    }
    first_generic_type(segment).is_some_and(|inner| is_type_seq(inner, rest))
}

/// Whether `segment`'s first generic argument is present but not a type.
fn has_unfollowable_generic(segment: &syn::PathSegment) -> bool {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return false;
    };
    matches!(arguments.args.first(), Some(arg) if !matches!(arg, syn::GenericArgument::Type(_)))
}

/// Borrow the first generic argument of `segment`, if it is a type.
fn first_generic_type(segment: &syn::PathSegment) -> Option<&syn::Type> {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first() {
        Some(syn::GenericArgument::Type(inner)) => Some(inner),
        _ => None,
    }
}

/// Whether `ty` is `Vec<Vec<String>>`.
pub(super) fn is_datatable_type(ty: &syn::Type) -> bool {
    is_type_seq(ty, &["Vec", "Vec", "String"])
}

/// Whether `ty` is `CachedTable`.
pub(super) fn is_cached_table_type(ty: &syn::Type) -> bool { is_type_seq(ty, &["CachedTable"]) }

/// Whether `ty` is `String`.
pub(super) fn is_string_type(ty: &syn::Type) -> bool { is_type_seq(ty, &["String"]) }
