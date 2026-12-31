//! Rust Glancer expander oracle for differential verification.
//!
//! This binary selects the expander for one macro export from a bundle using
//! the released Rust Glancer engine library and runs a single written
//! invocation through it. It writes the generated Rust, result kind, hover
//! notes and reads to standard output as JSON so the differential comparison
//! can compare them with the compiler's own expansion.
//!
//! The binary is verification tooling. It is never a dependency of the
//! published crates, and ordinary Rust Glancer indexing never invokes it.

use anyhow::{Context as _, Result};
use rg_ir_model::ProcMacroKind;
use rg_macro_expand::ExpansionParseKind;
use rg_proc_macro_expander::{
    ExpanderContext,
    ExpanderDependencies,
    ExpanderDocumentation,
    ExpanderInput,
    ExpanderInputRead,
    ExpanderInputReadKind,
    ExpanderNote,
    ExpanderResult,
    ProcExpander,
    registry::{ProcExpanderRegistry, ProcExpanderRegistryOptions},
};
use rg_syntax::{AstNode as _, SourceFile, TextRange, TextSize, ast};
use rg_tt::{
    Edition,
    Span,
    TopSubtree,
    span::ExpanderInputSource,
    syntax_bridge::syntax_node_to_token_tree_with_span,
    tt::{Delimiter, DelimiterKind, TokenTree},
};

mod cli;
mod project;
mod surface;

use cli::Arguments;

const TEST_PACKAGE: u32 = 1;
const OWNER: u32 = 1;
const ARGUMENTS: u32 = 2;
const PREFIX: &str = "test_input!{";

fn main() -> Result<()> {
    let arguments = Arguments::parse()?;
    if let Some(path) = &arguments.project {
        return project_mode(path);
    }
    let output = run(&arguments)?;
    println!("{output}");
    Ok(())
}

/// Print the declaration projection of a Rust source file.
///
/// The harness feeds this the compiler's `-Zunpretty=expanded` output and the
/// Glancer oracle's generated Rust, so both sides are reduced by one
/// implementation and can be compared as multisets.
fn project_mode(path: &std::path::Path) -> Result<()> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let declarations = project::project_text(&text)?;
    let json: Vec<_> = declarations
        .iter()
        .map(|decl| {
            serde_json::json!({
                "module": decl.module,
                "owner": decl.owner,
                "kind": decl.kind,
                "name": decl.name,
                "surface": decl.surface,
            })
        })
        .collect();
    println!("{}", serde_json::json!(json));
    Ok(())
}

fn run(arguments: &Arguments) -> Result<String> {
    let options = ProcExpanderRegistryOptions {
        bundles: arguments.bundle.clone(),
        registries: Vec::new(),
        disable: Vec::new(),
    };
    let registry = ProcExpanderRegistry::load(&arguments.workspace, options)?;
    let (version, cfg) = arguments.package()?;
    let package = arguments.borrow(&version, &cfg);
    let package_name = package.name;
    let selected = registry.select(package)?;
    let chosen = selected
        .into_iter()
        .find(|entry| {
            entry.definition.kind == arguments.kind
                && entry.definition.export.as_str() == arguments.export
        })
        .with_context(|| {
            format!(
                "no expander selected for {}::{} ({:?})",
                package_name, arguments.export, arguments.kind
            )
        })?;
    let expander = ProcExpander::compile(&chosen.definition)?;
    let owner = token_trees(&arguments.owner, OWNER)?;
    let attribute_arguments = match arguments.kind {
        ProcMacroKind::Attribute => token_trees(&arguments.arguments, ARGUMENTS)?,
        _ => token_trees("", ARGUMENTS)?,
    };
    let site = owner.top_subtree().delimiter.open;
    let input = match arguments.kind {
        ProcMacroKind::Derive => ExpanderInput::Derive(&owner),
        ProcMacroKind::Attribute => ExpanderInput::Attribute {
            arguments: &attribute_arguments,
            owner: &owner,
        },
        ProcMacroKind::FunctionLike => ExpanderInput::Function(&owner),
    };
    let mut dependencies = ExpanderDependencies::default();
    if arguments.rename_rstest_bdd {
        dependencies.insert("my_bdd".into(), "rstest-bdd".into());
    } else {
        dependencies.insert("rstest_bdd".into(), "rstest-bdd".into());
    }
    let context = ExpanderContext {
        cfg: Some(rg_cfg_eval::CfgEvaluator::new(&cfg, false)),
        dependencies: Some(&dependencies),
    };
    let Some(mut result) = expander.expand(input, site, context)? else {
        let json = serde_json::json!({
            "kind": kind_name(arguments.kind),
            "result": "no_match",
            "forward": false,
            "effect": serde_json::Value::Null,
            "generated": "",
            "reads": Vec::<String>::new(),
            "notes": Vec::<String>::new(),
        });
        return Ok(json.to_string());
    };
    let reads = std::mem::take(&mut result.reads);
    let notes = std::mem::take(&mut result.notes);
    let effect = result.attribute.map(|effect| format!("{effect:?}"));
    let forward = result.forwards_owner();
    let parse_kind = parse_kind(&arguments.position)?;
    let parsed = result.parse(parse_kind);
    let (result_kind, generated) = describe_result(
        parsed
            .output
            .map_err(|failure| anyhow::anyhow!("{failure}"))?,
    )?;
    let inputs = Inputs {
        owner: &arguments.owner,
        arguments: &arguments.arguments,
    };
    let read_texts = reads
        .iter()
        .map(|read| read_spelling(read, &inputs))
        .collect::<Result<Vec<_>>>()?;
    let note_texts = notes
        .iter()
        .map(|note| note_spelling(note, &chosen.documentation, &inputs))
        .collect::<Result<Vec<_>>>()?;
    let json = serde_json::json!({
        "kind": kind_name(arguments.kind),
        "result": result_kind,
        "forward": forward,
        "effect": effect,
        "generated": generated,
        "reads": read_texts,
        "notes": note_texts,
    });
    Ok(json.to_string())
}

struct Inputs<'a> {
    owner: &'a str,
    arguments: &'a str,
}

impl Inputs<'_> {
    fn file(&self, file: u32) -> Result<&str> {
        match file {
            OWNER => Ok(self.owner),
            ARGUMENTS => Ok(self.arguments),
            other => anyhow::bail!("unknown input file {other}"),
        }
    }
}

fn describe_result(
    result: ExpanderResult<rg_macro_expand::ExpansionSyntax>,
) -> Result<(&'static str, String)> {
    Ok(match result {
        ExpanderResult::Unknown => ("unknown", String::new()),
        ExpanderResult::Rust(syntax) => ("rust", syntax.parse.syntax_node().text().to_string()),
        ExpanderResult::Opaque(tokens) => ("opaque", tokens.parse.syntax_node().text().to_string()),
    })
}

fn parse_kind(position: &str) -> Result<ExpansionParseKind> {
    Ok(match position {
        "items" => ExpansionParseKind::Items,
        "statements" => ExpansionParseKind::Statements,
        "expression" => ExpansionParseKind::Expr,
        "pattern" => ExpansionParseKind::Pattern,
        "type" => ExpansionParseKind::Type,
        other => anyhow::bail!("unknown position {other}"),
    })
}

fn kind_name(kind: ProcMacroKind) -> &'static str {
    match kind {
        ProcMacroKind::Derive => "derive",
        ProcMacroKind::Attribute => "attribute",
        ProcMacroKind::FunctionLike => "function",
    }
}

fn collect_ranges(tokens: &TopSubtree) -> Vec<(u32, u32, u32)> {
    let mut ranges = Vec::new();
    for token in tokens.view().token_trees().iter_flat_tokens() {
        let mut add = |span: Span| {
            if span.anchor.package == TEST_PACKAGE
                && let Some(range) = span.expander_input_range()
            {
                ranges.push((
                    span.anchor.file_id.raw_file_id(),
                    u32::from(range.start()),
                    u32::from(range.end()),
                ));
            }
        };
        match token {
            TokenTree::Leaf(leaf) => add(*leaf.span()),
            TokenTree::Subtree(sub) if sub.delimiter.kind != DelimiterKind::Invisible => {
                add(sub.delimiter.open);
                add(sub.delimiter.close);
            }
            _ => {}
        }
    }
    ranges
}

fn merge_ranges(
    ranges: Vec<(u32, u32, u32)>,
    inputs: &Inputs<'_>,
) -> Result<Vec<(u32, usize, usize)>> {
    let mut pieces: Vec<(u32, usize, usize)> = Vec::new();
    for (file, start, end) in ranges {
        let (start, end) = (start as usize, end as usize);
        if let Some((previous, lo, hi)) = pieces.last_mut()
            && *previous == file
            && (start <= *hi && end >= *lo
                || inputs
                    .file(file)?
                    .get(*hi..start)
                    .is_some_and(|gap| gap.trim().is_empty()))
        {
            *lo = (*lo).min(start);
            *hi = (*hi).max(end);
        } else {
            pieces.push((file, start, end));
        }
    }
    Ok(pieces)
}

fn read_spelling(read: &ExpanderInputRead, inputs: &Inputs<'_>) -> Result<String> {
    let role_name = match read.kind {
        ExpanderInputReadKind::Parameter => "parameter",
        ExpanderInputReadKind::ModulePath => "module",
        ExpanderInputReadKind::ValuePath => "value",
        ExpanderInputReadKind::TypePath => "type_path",
        ExpanderInputReadKind::WherePredicates => "where_in_string",
        ExpanderInputReadKind::Expr => "expr",
        ExpanderInputReadKind::Type => "ty",
    };
    let ranges = collect_ranges(&read.tokens);
    anyhow::ensure!(!ranges.is_empty(), "role has no source token");
    let mut spelling = role_name.to_owned();
    for (file, start, end) in merge_ranges(ranges, inputs)? {
        spelling.push(' ');
        spelling.push_str(
            inputs
                .file(file)?
                .get(start..end)
                .context("invalid role range")?,
        );
    }
    Ok(spelling)
}

fn note_spelling(
    note: &ExpanderNote,
    documentation: &ExpanderDocumentation,
    inputs: &Inputs<'_>,
) -> Result<String> {
    let range = note
        .token
        .expander_input_range()
        .context("note used a template token")?;
    let file = note.token.anchor.file_id.raw_file_id();
    let spelling = inputs
        .file(file)?
        .get(std::ops::Range::<usize>::from(range))
        .context("invalid note range")?;
    let markdown = documentation
        .get(note.description_id)
        .context("unknown note description")?;
    Ok(format!("{markdown} :: {spelling}"))
}

fn token_trees(text: &str, file: u32) -> Result<TopSubtree> {
    let wrapped = format!("{PREFIX}{text}}}");
    let input = SourceFile::parse(&wrapped, Edition::Edition2024);
    let tree = input
        .syntax_node()
        .descendants()
        .find_map(ast::TokenTree::cast)
        .context("invalid Rust input")?;
    let source = ExpanderInputSource::new(TEST_PACKAGE, file, 0, Edition::Edition2024);
    let offset = |n: TextSize| u32::from(n).saturating_sub(PREFIX.len() as u32).into();
    let tree = syntax_node_to_token_tree_with_span(&tree, &mut |range| {
        source.span(TextRange::new(offset(range.start()), offset(range.end())))
    });
    Ok(TopSubtree::from_token_trees(
        Delimiter::invisible_spanned(source.span(TextRange::default())),
        tree.view().token_trees(),
    ))
}
