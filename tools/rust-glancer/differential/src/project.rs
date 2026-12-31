//! Project generated Rust into a normalised multiset of declarations.
//!
//! The differential harness compares what the compiler actually emits with
//! what the bundle's rules produce. Spans, formatting, comments and inert
//! bodies are not projectable facts for an editor, so both sides are reduced
//! to the same declaration records before comparison. A record is keyed by
//! module, owner, kind and name and carries a canonical projection of the
//! visible surface: visibility, generics, bounds, callable signatures, impl
//! targets, associated types and constants, and constant values.
//!
//! The projector only understands the item shapes the ten procedural macros
//! can emit; an item it does not model is still reported by kind and name so
//! an unexpected declaration surfaces as a difference rather than vanishing.

use anyhow::Result;
use rg_syntax::{
    AstNode as _,
    SyntaxNode,
    ast::{self, AssocItem, Item},
};

use crate::surface;

/// One projected declaration, keyed by its location and identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declaration {
    /// Module path joined with `::`; empty for the crate root.
    pub module: String,
    /// Owning impl or trait header, when the declaration is an associated item.
    pub owner: String,
    /// Item kind such as `fn`, `struct`, `impl`, `const` or `use`.
    pub kind: String,
    /// Declared name, or an empty string for unnamed items.
    pub name: String,
    /// Canonical projection of the item's visible surface.
    pub surface: String,
}

/// Project a parsed crate into its declaration records.
///
/// Items are walked depth-first in source order, so the result is stable
/// across the compiler's formatting and the span-free syntax the expander
/// engine builds.
pub fn project_crate(root: &SyntaxNode) -> Vec<Declaration> {
    let mut out = Vec::new();
    for child in root.children() {
        if let Some(item) = Item::cast(child) {
            project_item(&item, "", &mut out);
        }
    }
    out
}

/// Project Rust source text into declaration records.
///
/// The compiler's expanded crate and the Glancer engine's generated items are
/// both parsed with the same rustc-style parser so their projections can be
/// compared directly.
pub fn project_text(text: &str) -> Result<Vec<Declaration>> {
    let parse = ast::SourceFile::parse(text, rg_syntax::Edition::Edition2024);
    let node = parse.syntax_node();
    Ok(project_crate(&node))
}

fn project_item(item: &Item, module: &str, out: &mut Vec<Declaration>) {
    match item {
        Item::Fn(node) => out.push(simple(
            module,
            "fn",
            node.syntax(),
            surface::fn_surface(node),
        )),
        Item::Struct(node) => {
            out.push(simple(
                module,
                "struct",
                node.syntax(),
                surface::struct_surface(node),
            ));
        }
        Item::Enum(node) => out.push(simple(
            module,
            "enum",
            node.syntax(),
            surface::enum_surface(node),
        )),
        Item::Union(node) => out.push(simple(module, "union", node.syntax(), String::new())),
        Item::Const(node) => out.push(simple(
            module,
            "const",
            node.syntax(),
            surface::const_surface(node),
        )),
        Item::Static(node) => out.push(simple(
            module,
            "static",
            node.syntax(),
            surface::static_surface(node),
        )),
        Item::TypeAlias(node) => out.push(simple(
            module,
            "type",
            node.syntax(),
            surface::alias_surface(node),
        )),
        Item::Trait(node) => {
            let name = surface::name_of(node.syntax());
            out.push(simple(
                module,
                "trait",
                node.syntax(),
                surface::trait_surface(node),
            ));
            let owner = surface::join(module, Some(&name));
            out.extend(project_assoc(
                module,
                &owner,
                node.assoc_item_list().as_ref(),
            ));
        }
        Item::Impl(node) => {
            let header = surface::impl_header(node);
            out.push(Declaration {
                module: module.to_owned(),
                owner: String::new(),
                kind: "impl".to_owned(),
                name: header.clone(),
                surface: String::new(),
            });
            out.extend(project_assoc(
                module,
                &header,
                node.assoc_item_list().as_ref(),
            ));
        }
        Item::Module(node) => {
            let name = surface::name_of(node.syntax());
            out.push(simple(module, "mod", node.syntax(), String::new()));
            if let Some(items) = node.item_list() {
                let child = surface::join(module, Some(&name));
                for inner in items.syntax().children().filter_map(Item::cast) {
                    project_item(&inner, &child, out);
                }
            }
        }
        Item::Use(node) => out.push(simple(module, "use", node.syntax(), String::new())),
        Item::MacroCall(node) => {
            out.push(simple(module, "macro_call", node.syntax(), String::new()))
        }
        Item::MacroRules(node) => {
            out.push(simple(module, "macro_rules", node.syntax(), String::new()))
        }
        Item::MacroDef(node) => out.push(simple(module, "macro_def", node.syntax(), String::new())),
        Item::ExternCrate(node) => {
            out.push(simple(module, "extern_crate", node.syntax(), String::new()))
        }
        Item::ExternBlock(node) => {
            out.push(simple(module, "extern_block", node.syntax(), String::new()))
        }
        Item::AsmExpr(node) => out.push(simple(module, "asm", node.syntax(), String::new())),
    }
}

/// Visit an impl or trait's associated items as owned declarations.
///
/// Methods keep their names so a missing or fabricated method is reported by
/// name on both sides; associated types and constants keep their values.
fn project_assoc(module: &str, owner: &str, list: Option<&ast::AssocItemList>) -> Vec<Declaration> {
    let mut out = Vec::new();
    let Some(list) = list else {
        return out;
    };
    for item in list.assoc_items() {
        let (kind, name, surface) = match &item {
            AssocItem::Fn(node) => (
                "fn",
                surface::name_of(node.syntax()),
                surface::fn_surface(node),
            ),
            AssocItem::Const(node) => (
                "const",
                surface::name_of(node.syntax()),
                surface::const_surface(node),
            ),
            AssocItem::TypeAlias(node) => (
                "type",
                surface::name_of(node.syntax()),
                surface::alias_surface(node),
            ),
            AssocItem::MacroCall(node) => (
                "macro_call",
                String::new(),
                surface::normalized(node.syntax()),
            ),
        };
        out.push(Declaration {
            module: module.to_owned(),
            owner: owner.to_owned(),
            kind: kind.to_owned(),
            name,
            surface,
        });
    }
    out
}

fn simple(module: &str, kind: &str, node: &SyntaxNode, surface: String) -> Declaration {
    Declaration {
        module: module.to_owned(),
        owner: String::new(),
        kind: kind.to_owned(),
        name: surface::name_of(node),
        surface,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_an_impl_and_its_associated_items() {
        let source = "impl ::core::default::Default for State { fn default() -> Self { todo!() } const N: usize = 1; }";
        let decls = project_text(source).expect("projection succeeds");
        let impl_names: Vec<_> = decls
            .iter()
            .filter(|d| d.kind == "impl")
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(
            impl_names,
            vec!["generics= trait=::core::default::Default self=State where="],
            "the impl header names the trait and self type without its body"
        );
        let method = decls
            .iter()
            .find(|d| d.kind == "fn")
            .expect("method is projected");
        assert_eq!(
            method.owner, impl_names[0],
            "the method is owned by the impl header"
        );
        assert_eq!(method.name, "default", "the method keeps its name");
        let constant = decls
            .iter()
            .find(|d| d.kind == "const")
            .expect("constant is projected");
        assert!(
            constant.surface.contains("value=1"),
            "constant keeps its value: {}",
            constant.surface
        );
    }

    #[test]
    fn ignores_doc_comments_and_derived_bookkeeping() {
        let source = "#[doc = \"x\"] #[rustc_test_marker = \"t\"] pub fn t() {}";
        let decls = project_text(source).expect("projection succeeds");
        let surface = &decls[0].surface;
        assert!(surface.contains("vis=pub"), "visibility is kept: {surface}");
        assert!(
            surface.contains("attrs=[# [ rustc_test_marker = \"t\" ]]"),
            "non-doc attrs are kept: {surface}"
        );
        assert!(
            !surface.contains("doc"),
            "doc attribute is ignored: {surface}"
        );
    }
}
