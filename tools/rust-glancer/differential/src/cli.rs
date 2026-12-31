//! Command-line parsing for the expander oracle.

use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use cargo_metadata::semver::Version;
use rg_cfg_eval::CfgOptions;
use rg_ir_model::ProcMacroKind;
use rg_proc_macro_expander::registry::ProcMacroPackage;

/// Parsed oracle options.
pub struct Arguments {
    /// Workspace root whose bundle configuration applies.
    pub workspace: PathBuf,
    /// Explicit bundle directories supplied to the registry.
    pub bundle: Vec<PathBuf>,
    /// Name of the package that defines the macro.
    pub package_name: String,
    /// Version of the macro package.
    pub package_version: String,
    /// Cargo source string, or `None` for a path dependency.
    pub source: Option<String>,
    /// Canonical path to the macro package manifest.
    pub manifest: PathBuf,
    /// Macro kind: `attribute`, `derive` or `function`.
    pub kind: ProcMacroKind,
    /// Export name.
    pub export: String,
    /// Macro arguments text (attribute macros).
    pub arguments: String,
    /// Annotated item or function-like input text.
    pub owner: String,
    /// Parse position for the generated items.
    pub position: String,
    /// Whether the caller renames the runtime dependency to `my_bdd`.
    pub rename_rstest_bdd: bool,
    /// When set, project this Rust source file instead of expanding.
    pub project: Option<PathBuf>,
}

impl Arguments {
    /// Parse the option list passed by the differential harness.
    pub fn parse() -> Result<Self> {
        let mut workspace = PathBuf::from(".");
        let mut bundle = Vec::new();
        let mut package_name = "rstest-bdd-macros".to_owned();
        let mut package_version = "0.7.0".to_owned();
        let mut source = None;
        let mut manifest = PathBuf::new();
        let mut kind = ProcMacroKind::Attribute;
        let mut export = String::new();
        let mut arguments = String::new();
        let mut owner = String::new();
        let mut position = "items".to_owned();
        let mut rename_rstest_bdd = false;
        let mut project = None;
        let mut args = std::env::args().skip(1);
        while let Some(flag) = args.next() {
            let mut value = || -> Result<String> {
                args.next().with_context(|| format!("{flag} needs a value"))
            };
            match flag.as_str() {
                "--workspace" => workspace = PathBuf::from(value()?),
                "--bundle" => bundle.push(PathBuf::from(value()?)),
                "--package" => package_name = value()?,
                "--version" => package_version = value()?,
                "--source" => source = Some(value()?),
                "--manifest" => manifest = PathBuf::from(value()?),
                "--kind" => {
                    kind = match value()?.as_str() {
                        "attribute" => ProcMacroKind::Attribute,
                        "derive" => ProcMacroKind::Derive,
                        "function" => ProcMacroKind::FunctionLike,
                        other => bail!("unknown macro kind {other}"),
                    };
                }
                "--export" => export = value()?,
                "--args-file" => arguments = std::fs::read_to_string(value()?)?,
                "--owner-file" => owner = std::fs::read_to_string(value()?)?,
                "--position" => position = value()?,
                "--rename-rstest-bdd" => rename_rstest_bdd = true,
                "--project" => project = Some(PathBuf::from(value()?)),
                other => bail!("unknown option {other}"),
            }
        }
        Ok(Self {
            workspace,
            bundle,
            package_name,
            package_version,
            source,
            manifest,
            kind,
            export,
            arguments,
            owner,
            position,
            rename_rstest_bdd,
            project,
        })
    }

    /// Return the package identity passed to registry selection.
    ///
    /// The version and host configuration are returned alongside the borrowed
    /// package so the caller can keep them alive for the selection call.
    pub fn package(&self) -> Result<(Version, CfgOptions)> {
        Ok((
            Version::parse(&self.package_version)?,
            CfgOptions::current_host(),
        ))
    }

    /// Borrow the package identity for registry selection.
    pub fn borrow<'a>(&'a self, version: &'a Version, cfg: &'a CfgOptions) -> ProcMacroPackage<'a> {
        ProcMacroPackage {
            name: &self.package_name,
            version,
            source: self.source.as_deref(),
            manifest: &self.manifest,
            cfg,
        }
    }
}
