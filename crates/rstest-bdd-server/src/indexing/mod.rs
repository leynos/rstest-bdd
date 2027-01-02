//! Indexing pipelines used by the language server.
//!
//! Phase 7 focuses on building a reliable indexing foundation. The first step
//! is parsing saved sources and capturing:
//!
//! - Feature steps (keyword, text, step span)
//! - Feature doc strings, data tables, and Examples header columns
//! - Rust step definitions annotated with `#[given]`, `#[when]`, and `#[then]` (keyword, pattern
//!   string, parameters, table/doc string expectations)
//!
//! The implementation relies on the `gherkin` crate for syntactic parsing.
//! Where `gherkin` does not expose spans (for example doc string blocks and
//! per-cell column offsets), the indexer performs a lightweight scan of the
//! raw feature text to derive stable byte offsets.
//!
//! For Rust step definitions, the module captures precise span information for
//! the step attribute (e.g., `#[given("...")]`) to enable accurate diagnostic
//! highlighting in language server clients.

use std::{ops::Deref, path::PathBuf};

use gherkin::{Span, StepType};
use line_index::LineIndex;

mod feature;
mod feature_index;
mod registry;
mod rust;
mod workspace;

pub use feature::index_feature_source;
pub(crate) use feature::index_feature_source_owned;
pub(crate) use feature_index::FeatureIndexParts;
pub use registry::{CompiledStepDefinition, StepDefinitionRegistry, StepPatternCompileError};
pub(crate) use rust::{
    RustSourceIndexResult,
    index_rust_file_with_bindings,
    index_rust_source_for_save,
};
pub use rust::{index_rust_file, index_rust_source};
pub use workspace::WorkspaceRoot;

/// Parsed index for a single `.feature` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureFileIndex {
    /// Source path for the indexed feature.
    pub path: PathBuf,
    /// The normalized source text of the feature file.
    ///
    /// Stored alongside the index to avoid re-reading from disk on navigation
    /// requests. The source is normalized to always end with a newline, matching
    /// how the gherkin parser processes the input. Read it through
    /// [`FeatureFileIndex::source`].
    source: String,
    /// Line index over `source` for UTF-16 position conversions.
    ///
    /// Built once when the feature is indexed so position and span conversions
    /// do not rescan the source on every request. The cached index is replaced
    /// with the rest of the struct when the feature is reindexed, and it is
    /// read through [`FeatureFileIndex::line_index`].
    line_index: LineIndex,
    /// All steps found in the feature (including backgrounds and rules).
    pub steps: Vec<IndexedStep>,
    /// Example header columns extracted from scenario outlines.
    ///
    /// This flat list is retained for backward compatibility. For structured
    /// access to columns per scenario outline, use `scenario_outlines`.
    pub example_columns: Vec<IndexedExampleColumn>,
    /// Scenario outlines with their steps and example tables.
    ///
    /// Each outline tracks which steps belong to it (via indices into `steps`)
    /// and which Examples tables it contains, enabling validation of
    /// placeholder references against column headers.
    pub scenario_outlines: Vec<IndexedScenarioOutline>,
}

/// A step captured from a Gherkin feature file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedStep {
    /// The raw step keyword used in the source (includes `And` and `But`).
    pub keyword: String,
    /// The effective step type (Given/When/Then).
    ///
    /// `And`, `But`, and `*` inherit the preceding primary keyword; the indexer
    /// resolves `*` because the `gherkin` parser types every wildcard as
    /// `Given`.
    pub step_type: StepType,
    /// The step text following the keyword.
    pub text: String,
    /// Byte span for the step line in the source.
    pub span: Span,
    /// Attached doc string content and its byte span, if present.
    pub docstring: Option<IndexedDocstring>,
    /// Attached data table rows and its byte span, if present.
    pub table: Option<IndexedTable>,
}

/// A doc string attached to a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedDocstring {
    /// Doc string content (as parsed by `gherkin`).
    pub value: String,
    /// Byte span covering the doc string block in the source.
    pub span: Span,
}

/// A data table attached to a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedTable {
    /// Table rows, as parsed by `gherkin`.
    pub rows: Vec<Vec<String>>,
    /// Byte span covering the table block in the source.
    pub span: Span,
}

/// A scenario outline Examples header column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedExampleColumn {
    /// The column name (header cell contents).
    pub name: String,
    /// Byte span covering the header cell contents in the source.
    pub span: Span,
}

/// An Examples table from a scenario outline.
///
/// Captures the byte span and column headers for a single Examples block,
/// enabling diagnostics to pinpoint specific tables when multiple Examples
/// blocks exist within a single scenario outline. Data-row locations are
/// derived on demand through [`IndexedExamplesTable::data_row_spans`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedExamplesTable {
    /// Byte span covering the Examples block in the source.
    pub span: Span,
    /// Column headers with their individual spans.
    pub columns: Vec<IndexedExampleColumn>,
}

/// A scenario outline with its steps and example tables.
///
/// Captures the relationship between a scenario outline's steps and its
/// Examples tables, enabling validation of placeholder references against
/// available column headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedScenarioOutline {
    /// The scenario outline's name (title text).
    pub name: String,
    /// Byte span covering the scenario outline block in the source.
    pub span: Span,
    /// Indices into `FeatureFileIndex.steps` for steps belonging to this
    /// outline.
    pub step_indices: Vec<usize>,
    /// Indices into `FeatureFileIndex.steps` for background steps that apply
    /// to this outline. Background steps are executed for each example row,
    /// so any placeholders they contain must be present in the Examples table.
    pub background_step_indices: Vec<usize>,
    /// Example tables belonging to this outline.
    pub examples: Vec<IndexedExamplesTable>,
}

/// Errors that can occur during `.feature` indexing.
#[derive(Debug, thiserror::Error)]
pub enum FeatureIndexError {
    /// The server has not retained a workspace-root capability for disk reads.
    #[error("workspace root is unavailable for feature-file reads")]
    WorkspaceRootUnavailable,
    /// The requested feature file is not within the configured workspace root.
    #[error("feature file is outside the workspace root: {}", .path.display())]
    OutsideWorkspaceRoot {
        /// Absolute path supplied by the client.
        path: PathBuf,
    },
    /// The relative feature-file path is not valid UTF-8.
    #[error("feature file path is not valid UTF-8: {}", .path.display())]
    NonUtf8Path {
        /// Path supplied by the client after workspace-root validation.
        path: PathBuf,
    },
    /// Failed to read the source `.feature` file.
    #[error("failed to read feature file: {0}")]
    Read(#[from] std::io::Error),
    /// Failed to parse the `.feature` file with the Gherkin parser.
    #[error("failed to parse feature file: {0}")]
    Parse(#[from] gherkin::ParseError),
    /// The feature file contained a doc string, but no delimiter block could
    /// be located in the source text.
    #[error("failed to locate doc string span for step at {0:?}")]
    DocstringSpanNotFound(Span),
    /// The feature source exceeded the raw cap or the line-index ceiling.
    #[error("feature source is too large to index: {len} bytes (maximum {max})")]
    SourceTooLarge {
        /// First rejected length in the domain identified by `max`, or the
        /// observed lower bound when a disk stream exceeded its raw cap.
        len: usize,
        /// Inclusive raw cap or exclusive normalized line-index ceiling
        /// (`u32::MAX`).
        max: usize,
    },
}

/// Parsed index for a single Rust source file containing step definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustStepFileIndex {
    /// Source path for the indexed Rust file.
    pub path: PathBuf,
    /// Step definitions collected from the file.
    pub step_definitions: Vec<IndexedStepDefinition>,
}

/// Feature-path selection made by a Rust scenario binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScenarioBindingTarget {
    /// One feature file selected by `#[scenario]`.
    Feature(PathBuf),
    /// A feature directory selected by `scenarios!`.
    Directory(PathBuf),
}

/// Closed step-library selection attached to a Rust scenario binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IndexedScenarioBinding {
    /// Feature file or directory selected by the binding.
    pub target: ScenarioBindingTarget,
    /// Exact selected libraries, or the built-in global library by default.
    pub libraries: Vec<String>,
}
/// Rust step definitions and recoverable diagnostics from one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustStepIndexResult {
    /// Successfully indexed definitions.
    pub index: RustStepFileIndex,
    /// Per-function diagnostics that did not prevent indexing other definitions.
    pub diagnostics: Vec<RustStepIndexDiagnostic>,
}

impl Deref for RustStepIndexResult {
    type Target = RustStepFileIndex;

    fn deref(&self) -> &Self::Target { &self.index }
}

/// Span information for a Rust step attribute and its associated function.
///
/// Captures the start and end positions of an attribute (e.g., `#[given("...")]`)
/// in terms of 0-based line numbers and UTF-16 code unit column offsets. Column
/// values are converted from `syn`'s byte offsets to UTF-16 code units for LSP
/// compatibility. Also records the function signature line for navigation.
///
/// # LSP Compatibility
///
/// All column values are stored as UTF-16 code units, matching the LSP
/// specification for `Position::character`. This allows direct comparison with
/// LSP positions without conversion. The conversion from `syn`'s byte offsets
/// occurs during indexing in `extract_attribute_span`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RustAttributeSpan {
    /// 0-based starting line number.
    pub start_line: u32,
    /// 0-based starting column (UTF-16 code units from line start).
    pub start_column: u32,
    /// 0-based ending line number.
    pub end_line: u32,
    /// 0-based ending column (UTF-16 code units from line start).
    pub end_column: u32,
    /// 0-based line number of the function signature (for navigation).
    pub function_line: u32,
}

impl RustAttributeSpan {
    /// Convert this span to an LSP `Range`.
    ///
    /// Returns a range covering the attribute (e.g., `#[given("...")]`). The
    /// start position is inclusive and the end position is exclusive, following
    /// LSP semantics.
    #[must_use]
    pub fn to_lsp_range(&self) -> crate::lsp::Range {
        crate::lsp::Range {
            start: crate::lsp::Position {
                line: self.start_line,
                character: self.start_column,
            },
            end: crate::lsp::Position {
                line: self.end_line,
                character: self.end_column,
            },
        }
    }
}

/// A Rust function annotated with `#[given]`, `#[when]`, or `#[then]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedStepDefinition {
    /// Nearest lexical step library, or the built-in global library.
    pub library: String,
    /// The step keyword provided by the macro attribute.
    pub keyword: StepType,
    /// The step pattern string registered by the macro.
    pub pattern: String,
    /// Whether the pattern was inferred from the function name.
    pub pattern_inferred: bool,
    /// The Rust function that provides the step implementation.
    pub function: RustFunctionId,
    /// The function's parameters, in source order.
    pub parameters: Vec<IndexedStepParameter>,
    /// Whether the step expects a data table argument.
    pub expects_table: bool,
    /// Whether the step expects a doc string argument.
    pub expects_docstring: bool,
    /// Span of the step attribute (e.g., `#[given("...")]`) in the Rust source.
    pub attribute_span: RustAttributeSpan,
}

/// Stable identifier for a Rust function within a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustFunctionId {
    /// Modules containing the function, in declaration order.
    pub module_path: Vec<String>,
    /// The function name.
    pub name: String,
}

/// A parameter declared on a step definition function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedStepParameter {
    /// The parameter name, when it can be represented as an identifier.
    pub name: Option<String>,
    /// Token-string representation of the parameter type.
    pub ty: String,
    /// Whether the parameter is treated as the step's data table argument.
    pub is_datatable: bool,
    /// Whether the parameter is treated as the step's doc string argument.
    pub is_docstring: bool,
    /// Whether the parameter is a step struct (`#[step_args]`).
    ///
    /// A step struct bundles all placeholders into a single struct parameter,
    /// so it should be counted as a step argument regardless of its name.
    pub is_step_struct: bool,
}

/// Errors that can occur during Rust step definition indexing.
#[derive(Debug, thiserror::Error)]
pub enum RustStepIndexError {
    /// Failed to read the Rust source file.
    #[error("failed to read rust source file: {0}")]
    Read(#[from] std::io::Error),
    /// The Rust source exceeded the raw admission cap.
    #[error("rust source is too large to index: {len} bytes (maximum {max})")]
    SourceTooLarge {
        /// First rejected raw length, or the observed lower bound on disk.
        len: usize,
        /// Inclusive raw byte cap.
        max: usize,
    },
    /// Disk Rust source bytes were not valid UTF-8.
    #[error("rust source is not valid UTF-8 at byte {valid_up_to}")]
    InvalidUtf8 {
        /// Offset of the first invalid byte sequence.
        valid_up_to: usize,
    },
    /// Failed to parse the Rust source into a syntax tree.
    #[error("failed to parse rust source: {0}")]
    Parse(#[from] syn::Error),
}

/// Recoverable errors reported for individual Rust step functions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RustStepIndexDiagnostic {
    /// A step function was annotated with multiple step attributes.
    #[error("step function '{function}' has multiple step attributes")]
    MultipleStepAttributes {
        /// Function name used for the diagnostic.
        function: String,
    },
    /// Failed to interpret the step attribute arguments.
    #[error("invalid arguments for #[{attribute}] on step function '{function}': {message}")]
    InvalidStepAttributeArguments {
        /// Function name used for the diagnostic.
        function: String,
        /// Attribute keyword (`given`, `when`, or `then`).
        attribute: &'static str,
        /// Human-readable parse error message.
        message: String,
    },
}
