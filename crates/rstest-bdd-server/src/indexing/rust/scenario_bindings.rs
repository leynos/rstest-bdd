//! Indexes closed step-library scopes selected by Rust scenario bindings.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use syn::{
    LitStr,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
    spanned::Spanned,
    token::Comma,
};

use super::super::{IndexedScenarioBinding, ScenarioBindingTarget};

mod diagnostics;
mod path_resolution;
#[cfg(test)]
mod tests;

use diagnostics::BindingIndexFailure;
pub(crate) use diagnostics::ScenarioBindingIndexDiagnostic;
use path_resolution::resolve_library_path;

/// Binding kind determines whether the path names one feature or a directory.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BindingKind {
    /// `#[scenario]` selects one feature file.
    Feature,
    /// `scenarios!` selects every feature under one directory.
    Directory,
}

impl BindingKind {
    /// Whether this binding form accepts an `attributes` value.
    ///
    /// `#[scenario(..., attributes = [])]` opts into callable emission and is
    /// valid; a non-empty list is not. `scenarios!` accepts only a policy path
    /// because it generates tests rather than callable functions.
    fn accepts_attributes(self, form: AttributesForm) -> bool {
        match self {
            Self::Feature => form != AttributesForm::NonEmptyList,
            Self::Directory => form == AttributesForm::Path,
        }
    }
}

/// The syntactic form of an `attributes = ...` binding argument.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttributesForm {
    /// `attributes = path` selects an attribute policy.
    Path,
    /// `attributes = []` selects callable emission.
    EmptyList,
    /// `attributes = [one, ...]` is not a supported form.
    NonEmptyList,
}

/// Mutable state shared while indexing bindings from one Rust source file.
struct BindingCollector<'a> {
    /// Inline modules available for lexical library-path resolution.
    module_paths: &'a HashSet<Vec<String>>,
    /// Rust source file that owns all collected bindings.
    source_path: &'a Path,
    /// Successfully indexed scenario bindings in lexical source order.
    bindings: &'a mut Vec<IndexedScenarioBinding>,
    /// Recoverable diagnostics encountered while indexing bindings.
    diagnostics: &'a mut Vec<ScenarioBindingIndexDiagnostic>,
}

/// Arguments relevant to language-server scope selection.
#[derive(Default)]
struct BindingArguments {
    /// Feature file or directory literal.
    path: Option<LitStr>,
    /// Explicit closed step-library list.
    libraries: Option<Vec<syn::Path>>,
    /// Syntactic form of the `attributes` argument, when supplied.
    attributes: Option<AttributesForm>,
}

/// One parsed argument, including ignored arguments accepted by the macros.
enum BindingArgument {
    /// Positional or named feature path.
    Path(LitStr),
    /// Closed step-library list.
    Libraries(Vec<syn::Path>),
    /// The syntactic form of an `attributes` argument.
    Attributes(AttributesForm),
    /// An argument that does not affect scope selection.
    Ignored,
}

/// Pure scenario-binding indexing output for one Rust source file.
pub(super) struct ScenarioBindingIndex {
    /// Successfully indexed bindings.
    pub(super) bindings: Vec<IndexedScenarioBinding>,
    /// Recoverable indexing diagnostics.
    pub(super) diagnostics: Vec<ScenarioBindingIndexDiagnostic>,
}

/// Validated binding arguments required by scope indexing.
struct ParsedBindingArguments {
    /// Feature file or directory selected by the binding.
    path: LitStr,
    /// Explicit closed library scope, when present.
    libraries: Option<Vec<syn::Path>>,
}

impl Parse for BindingArgument {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return Ok(Self::Path(input.parse()?));
        }

        let name: syn::Ident = input.parse()?;
        input.parse::<syn::Token![=]>()?;
        parse_named_argument(&name, input)
    }
}

/// Parse the value of a `name = value` argument, keeping only what scope
/// selection needs.
fn parse_named_argument(name: &syn::Ident, input: ParseStream<'_>) -> syn::Result<BindingArgument> {
    match name.to_string().as_str() {
        "path" | "dir" => input.parse().map(BindingArgument::Path),
        "libraries" => parse_libraries(input),
        "fixtures" => skip_bracketed(input),
        "index" => skip_value::<syn::LitInt>(input),
        "name" | "tags" | "runtime" => skip_value::<LitStr>(input),
        "harness" => skip_value::<syn::Path>(input),
        "skip_unless" => skip_value::<syn::Path>(input),
        "attributes" => parse_attributes(input),
        _ => Err(syn::Error::new(
            name.span(),
            concat!(
                "unknown scenario-binding argument; expected `path`, `dir`, `libraries`, ",
                "`fixtures`, `index`, `name`, `tags`, `runtime`, `harness`, `attributes`, ",
                "or `skip_unless`",
            ),
        )),
    }
}

/// Parse and discard a value that does not affect scope selection.
fn skip_value<T: Parse>(input: ParseStream<'_>) -> syn::Result<BindingArgument> {
    input.parse::<T>().map(|_| BindingArgument::Ignored)
}

/// Parse and discard a bracketed token list.
fn skip_bracketed(input: ParseStream<'_>) -> syn::Result<BindingArgument> {
    let content;
    syn::bracketed!(content in input);
    content
        .parse::<proc_macro2::TokenStream>()
        .map(|_| BindingArgument::Ignored)
}

/// Parse a `libraries = [path, ...]` argument.
fn parse_libraries(input: ParseStream<'_>) -> syn::Result<BindingArgument> {
    let content;
    syn::bracketed!(content in input);
    let paths = Punctuated::<syn::Path, Comma>::parse_terminated(&content)?;
    Ok(BindingArgument::Libraries(paths.into_iter().collect()))
}

/// Parse `attributes = path` or the callable opt-in `attributes = []`.
///
/// Indexing only needs to know which form was written; binding-kind
/// validation decides whether it is accepted.
fn parse_attributes(input: ParseStream<'_>) -> syn::Result<BindingArgument> {
    if !input.peek(syn::token::Bracket) {
        input.parse::<syn::Path>()?;
        return Ok(BindingArgument::Attributes(AttributesForm::Path));
    }

    let content;
    syn::bracketed!(content in input);
    let tokens: proc_macro2::TokenStream = content.parse()?;
    let form = if tokens.is_empty() {
        AttributesForm::EmptyList
    } else {
        AttributesForm::NonEmptyList
    };
    Ok(BindingArgument::Attributes(form))
}

impl Parse for BindingArguments {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let arguments = Punctuated::<BindingArgument, Comma>::parse_terminated(input)?;
        let mut parsed = Self::default();
        for argument in arguments {
            match argument {
                BindingArgument::Path(path) => {
                    if parsed.path.is_some() {
                        return Err(syn::Error::new(
                            path.span(),
                            "duplicate `path` argument; the feature file must be specified once",
                        ));
                    }
                    parsed.path = Some(path);
                }
                BindingArgument::Libraries(libraries) => {
                    if parsed.libraries.is_some() {
                        return Err(syn::Error::new(
                            libraries
                                .first()
                                .map_or_else(|| input.span(), syn::Path::span),
                            "duplicate `libraries` argument; select the step-library scope once",
                        ));
                    }
                    parsed.libraries = Some(libraries);
                }
                BindingArgument::Attributes(form) => {
                    if parsed.attributes.is_some() {
                        return Err(syn::Error::new(
                            input.span(),
                            "duplicate `attributes` argument; select emission once",
                        ));
                    }
                    parsed.attributes = Some(form);
                }
                BindingArgument::Ignored => {}
            }
        }
        Ok(parsed)
    }
}

/// Collect scenario bindings from one parsed Rust file.
pub(super) fn index_scenario_bindings(
    file: &syn::File,
    source_path: &Path,
) -> ScenarioBindingIndex {
    let module_paths = collect_module_paths(&file.items);
    let mut bindings = Vec::new();
    let mut diagnostics = Vec::new();
    {
        let mut collector = BindingCollector {
            module_paths: &module_paths,
            source_path,
            bindings: &mut bindings,
            diagnostics: &mut diagnostics,
        };
        collector.collect_bindings(&file.items, &[]);
    }
    ScenarioBindingIndex {
        bindings,
        diagnostics,
    }
}

/// Collect paths of inline modules available to binding path resolution.
fn collect_module_paths(items: &[syn::Item]) -> HashSet<Vec<String>> {
    let mut paths = HashSet::new();
    collect_module_paths_inner(items, &mut Vec::new(), &mut paths);
    paths
}

/// Recursively record all inline module paths.
fn collect_module_paths_inner(
    items: &[syn::Item],
    module_path: &mut Vec<String>,
    paths: &mut HashSet<Vec<String>>,
) {
    for item in items {
        let syn::Item::Mod(module) = item else {
            continue;
        };
        let Some((_, nested)) = &module.content else {
            continue;
        };
        module_path.push(module.ident.to_string());
        paths.insert(module_path.clone());
        collect_module_paths_inner(nested, module_path, paths);
        module_path.pop();
    }
}

/// Return the final segment of a macro path.
fn macro_name(item_macro: &syn::Macro) -> Option<String> {
    item_macro
        .path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

impl BindingCollector<'_> {
    /// Traverse inline Rust modules and collect scenario attributes and macros.
    fn collect_bindings(&mut self, items: &[syn::Item], module_path: &[String]) {
        for item in items {
            match item {
                syn::Item::Fn(function) => self.collect_scenario_attribute(function, module_path),
                syn::Item::Macro(item_macro)
                    if macro_name(&item_macro.mac).as_deref() == Some("scenarios") =>
                {
                    self.collect_binding(
                        &item_macro.mac.tokens,
                        BindingKind::Directory,
                        module_path,
                    );
                }
                syn::Item::Mod(module) => {
                    if let Some((_, nested)) = &module.content {
                        let mut nested_path = module_path.to_vec();
                        nested_path.push(module.ident.to_string());
                        self.collect_bindings(nested, &nested_path);
                    }
                }
                _ => {}
            }
        }
    }

    /// Collect a `#[scenario(...)]` attribute from one function.
    fn collect_scenario_attribute(&mut self, function: &syn::ItemFn, module_path: &[String]) {
        for attribute in &function.attrs {
            let is_scenario = attribute
                .path()
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "scenario");
            if is_scenario && let syn::Meta::List(list) = &attribute.meta {
                self.collect_binding(&list.tokens, BindingKind::Feature, module_path);
            }
        }
    }

    /// Parse one binding and append it when it has a target path.
    fn collect_binding(
        &mut self,
        tokens: &proc_macro2::TokenStream,
        kind: BindingKind,
        module_path: &[String],
    ) {
        let arguments = match parse_binding_arguments(tokens, kind) {
            Ok(arguments) => arguments,
            Err(failure) => {
                self.diagnostics.push(ScenarioBindingIndexDiagnostic::new(
                    self.source_path,
                    tokens,
                    failure,
                ));
                return;
            }
        };
        let target_path = PathBuf::from(arguments.path.value());
        let target = match kind {
            BindingKind::Feature => ScenarioBindingTarget::Feature(target_path),
            BindingKind::Directory => ScenarioBindingTarget::Directory(target_path),
        };
        let libraries = arguments.libraries.map_or_else(
            || vec![String::from("rstest_bdd::global")],
            |paths| {
                paths
                    .iter()
                    .map(|path| resolve_library_path(path, module_path, self.module_paths))
                    .collect()
            },
        );
        self.bindings
            .push(IndexedScenarioBinding { target, libraries });
    }
}

/// Parse one binding and require the target used by scope resolution.
///
/// The `attributes` form is validated against the binding kind because the
/// macro grammar differs: callable `#[scenario(..., attributes = [])]` is
/// valid, while `scenarios!` accepts only a policy path.
fn parse_binding_arguments(
    tokens: &proc_macro2::TokenStream,
    kind: BindingKind,
) -> Result<ParsedBindingArguments, BindingIndexFailure> {
    let arguments = syn::parse2::<BindingArguments>(tokens.clone())
        .map_err(|_| BindingIndexFailure::Malformed)?;
    if arguments
        .attributes
        .is_some_and(|form| !kind.accepts_attributes(form))
    {
        return Err(BindingIndexFailure::Malformed);
    }
    let path = arguments.path.ok_or(BindingIndexFailure::MissingPath)?;
    Ok(ParsedBindingArguments {
        path,
        libraries: arguments.libraries,
    })
}
