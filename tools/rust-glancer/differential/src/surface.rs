//! Surface text helpers shared by the declaration projector.
//!
//! These helpers turn syntax nodes into span-free, whitespace-normalised
//! token text. Both the compiler's expanded crate and the Glancer engine's
//! generated tokens are parsed by the same rustc-style parser, so reducing
//! each node to one canonical spelling lets the two sides compare directly.

use rg_syntax::{
    AstNode as _,
    SyntaxKind,
    SyntaxNode,
    ast::{self, AstToken as _},
};

/// Normalise a node's token spelling without spans, whitespace or comments.
pub fn normalized(node: &SyntaxNode) -> String {
    let mut text = String::new();
    let mut pending = false;
    for token in node
        .descendants_with_tokens()
        .filter_map(|it| it.into_token())
    {
        if token.kind().is_trivia() || ast::AnyComment::can_cast(token.kind()) {
            pending = !text.is_empty();
            continue;
        }
        if pending {
            text.push(' ');
            pending = false;
        }
        text.push_str(token.text());
    }
    text
}

/// The first child node of the given kind.
pub fn child_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxNode> {
    node.children().find(|child| child.kind() == kind)
}

/// The declared name of an item, or an empty string when it has none.
pub fn name_of(node: &SyntaxNode) -> String {
    node.children()
        .find(|child| child.kind() == SyntaxKind::NAME)
        .map(|child| normalized(&child))
        .unwrap_or_default()
}

/// Join a module path and an optional item name with `::`.
pub fn join(module: &str, name: Option<&str>) -> String {
    match (module.is_empty(), name) {
        (true, Some(name)) => name.to_owned(),
        (true, None) => String::new(),
        (false, Some(name)) => format!("{module}::{name}"),
        (false, None) => module.to_owned(),
    }
}

pub fn visibility(node: &SyntaxNode) -> String {
    child_of_kind(node, SyntaxKind::VISIBILITY)
        .map(|vis| normalized(&vis))
        .unwrap_or_default()
}

pub fn generics(node: &SyntaxNode) -> String {
    child_of_kind(node, SyntaxKind::GENERIC_PARAM_LIST)
        .map(|list| normalized(&list))
        .unwrap_or_default()
}

pub fn where_clause(node: &SyntaxNode) -> String {
    child_of_kind(node, SyntaxKind::WHERE_CLAUSE)
        .map(|clause| normalized(&clause))
        .unwrap_or_default()
}

/// Attributes other than documentation, sorted so generated doc comments do
/// not affect comparison.
///
/// The compiler also attaches inert bookkeeping attributes of its own
/// (`#[automatically_derived]`, `#[coverage(off)]`, `#[rustc_main]`), which
/// are not projectable facts, so they are left out along with docs.
fn is_ignored_attr(text: &str) -> bool {
    const IGNORED: [&str; 5] = [
        "#[doc",
        "#![doc",
        "#[automatically_derived]",
        "#[coverage(",
        "#[rustc_main]",
    ];
    IGNORED.iter().any(|prefix| text.starts_with(prefix))
}

pub fn attrs(node: &SyntaxNode) -> String {
    let mut parts: Vec<String> = node
        .children()
        .filter(|child| child.kind() == SyntaxKind::ATTR)
        .map(|child| normalized(&child))
        .filter(|text| !is_ignored_attr(text))
        .collect();
    parts.sort();
    parts.join(";")
}

pub fn fn_surface(node: &ast::Fn) -> String {
    let syntax = node.syntax();
    let mut parts = Vec::new();
    parts.push(format!("vis={}", visibility(syntax)));
    for (kind, flag) in [
        (SyntaxKind::ASYNC_KW, "async"),
        (SyntaxKind::CONST_KW, "const"),
        (SyntaxKind::UNSAFE_KW, "unsafe"),
    ] {
        if syntax
            .children_with_tokens()
            .any(|child| child.into_token().is_some_and(|token| token.kind() == kind))
        {
            parts.push(flag.to_owned());
        }
    }
    if let Some(abi) = node.abi() {
        parts.push(format!("abi={}", normalized(abi.syntax())));
    }
    parts.push(format!("generics={}", generics(syntax)));
    if let Some(list) = node.param_list() {
        let params: Vec<String> = list
            .params()
            .map(|param| normalized(param.syntax()))
            .collect();
        parts.push(format!("params=[{}]", params.join(",")));
    }
    if let Some(ret) = node.ret_type() {
        parts.push(format!("ret={}", normalized(ret.syntax())));
    }
    parts.push(format!("where={}", where_clause(syntax)));
    let attrs = attrs(syntax);
    if !attrs.is_empty() {
        parts.push(format!("attrs={attrs}"));
    }
    parts.join(" ")
}

pub fn struct_surface(node: &ast::Struct) -> String {
    let syntax = node.syntax();
    let mut parts = vec![
        format!("vis={}", visibility(syntax)),
        format!("generics={}", generics(syntax)),
        format!("where={}", where_clause(syntax)),
    ];
    if let Some(list) = node.field_list() {
        parts.push(format!("fields=[{}]", normalized(list.syntax())));
    }
    parts.join(" ")
}

pub fn enum_surface(node: &ast::Enum) -> String {
    format!(
        "vis={} generics={} where={}",
        visibility(node.syntax()),
        generics(node.syntax()),
        where_clause(node.syntax())
    )
}

/// Matches the type-node kinds that can appear between a const's name and
/// its value, so the value child is the one left over.
fn is_type_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::PATH_TYPE
            | SyntaxKind::TUPLE_TYPE
            | SyntaxKind::SLICE_TYPE
            | SyntaxKind::REF_TYPE
            | SyntaxKind::PTR_TYPE
            | SyntaxKind::ARRAY_TYPE
            | SyntaxKind::FN_PTR_TYPE
            | SyntaxKind::DYN_TRAIT_TYPE
            | SyntaxKind::IMPL_TRAIT_TYPE
            | SyntaxKind::NEVER_TYPE
            | SyntaxKind::INFER_TYPE
            | SyntaxKind::PAREN_TYPE
    )
}

pub fn const_surface(node: &ast::Const) -> String {
    let syntax = node.syntax();
    let mut parts = vec![
        format!("vis={}", visibility(syntax)),
        format!(
            "ty={}",
            node.ty()
                .map(|ty| normalized(ty.syntax()))
                .unwrap_or_default()
        ),
    ];
    let header = |kind: SyntaxKind| {
        matches!(
            kind,
            SyntaxKind::ATTR
                | SyntaxKind::VISIBILITY
                | SyntaxKind::NAME
                | SyntaxKind::GENERIC_PARAM_LIST
                | SyntaxKind::GENERIC_ARG_LIST
                | SyntaxKind::WHERE_CLAUSE
        )
    };
    if let Some(value) = syntax
        .children()
        .find(|child| !header(child.kind()) && !is_type_kind(child.kind()))
    {
        parts.push(format!("value={}", normalized(&value)));
    }
    parts.join(" ")
}

pub fn static_surface(node: &ast::Static) -> String {
    format!(
        "vis={} ty={}",
        visibility(node.syntax()),
        node.ty()
            .map(|ty| normalized(ty.syntax()))
            .unwrap_or_default()
    )
}

pub fn alias_surface(node: &ast::TypeAlias) -> String {
    format!(
        "vis={} generics={} where={}",
        visibility(node.syntax()),
        generics(node.syntax()),
        where_clause(node.syntax())
    )
}

pub fn trait_surface(node: &ast::Trait) -> String {
    format!(
        "vis={} generics={} where={}",
        visibility(node.syntax()),
        generics(node.syntax()),
        where_clause(node.syntax())
    )
}

/// Canonical key for an impl block: its trait and self type with generics.
pub fn impl_header(node: &ast::Impl) -> String {
    let syntax = node.syntax();
    let mut parts = Vec::new();
    if syntax.children_with_tokens().any(|child| {
        child
            .into_token()
            .is_some_and(|token| token.kind() == SyntaxKind::UNSAFE_KW)
    }) {
        parts.push("unsafe".to_owned());
    }
    parts.push(format!("generics={}", generics(syntax)));
    let mut for_seen = false;
    let mut before_for = String::new();
    let mut after_for = String::new();
    for element in syntax.children_with_tokens() {
        match element {
            rg_syntax::SyntaxElement::Node(child) => {
                if matches!(
                    child.kind(),
                    SyntaxKind::ASSOC_ITEM_LIST | SyntaxKind::WHERE_CLAUSE
                ) {
                    continue;
                }
                if for_seen {
                    after_for = normalized(&child);
                } else if matches!(child.kind(), SyntaxKind::PATH | SyntaxKind::PATH_TYPE) {
                    before_for = normalized(&child);
                }
            }
            rg_syntax::SyntaxElement::Token(token) if token.kind() == SyntaxKind::FOR_KW => {
                for_seen = true;
            }
            _ => {}
        }
    }
    parts.push(format!("trait={before_for}"));
    parts.push(format!("self={after_for}"));
    parts.push(format!("where={}", where_clause(syntax)));
    parts.join(" ")
}
