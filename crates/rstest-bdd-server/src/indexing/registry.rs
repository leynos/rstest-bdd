//! Compiled Rust step-definition registry.
//!
//! The language server indexes Rust files on save and extracts step
//! definitions annotated with `#[given]`, `#[when]`, and `#[then]`. This module
//! compiles those patterns with `rstest-bdd-patterns` and stores the resulting
//! regular expressions in an in-memory registry keyed by the step keyword
//! (`Given`, `When`, or `Then`).
//!
//! The registry is updated incrementally: updating one Rust file removes the
//! previously compiled entries for that file and replaces them with the newly
//! indexed steps. This avoids rebuilding state for the entire workspace on
//! every save while ensuring stale entries are not retained.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gherkin::StepType;
use regex::Regex;
use rstest_bdd_patterns::{PatternError, SpecificityScore, compile_regex_from_pattern};

use super::{
    IndexedStepDefinition,
    IndexedStepParameter,
    RustAttributeSpan,
    RustFunctionId,
    RustStepFileIndex,
};

/// A Rust step definition with a compiled regular expression.
#[derive(Debug, Clone)]
pub struct CompiledStepDefinition {
    /// Nearest lexical step library, or the built-in global library.
    pub library: String,
    /// The step keyword (Given/When/Then) selected by the macro attribute.
    pub keyword: StepType,
    /// The original pattern string registered by the macro.
    pub pattern: String,
    /// Whether the pattern was inferred from the function name.
    pub pattern_inferred: bool,
    /// The compiled regular expression for matching feature step text.
    pub regex: Regex,
    /// The Rust function that implements the step.
    pub function: RustFunctionId,
    /// Absolute path to the Rust source file containing the step.
    pub source_path: PathBuf,
    /// The function's parameters, in source order.
    pub parameters: Vec<IndexedStepParameter>,
    /// Whether the step expects a data table argument.
    pub expects_table: bool,
    /// Whether the step expects a doc string argument.
    pub expects_docstring: bool,
    /// Span of the step attribute (e.g., `#[given("...")]`) in the Rust source.
    pub attribute_span: RustAttributeSpan,
}

/// Error raised when a step pattern cannot be compiled.
#[derive(Debug, thiserror::Error)]
#[error(
    "failed to compile step pattern '{pattern}' for {keyword:?} step '{function}' in {path}: {source}"
)]
pub struct StepPatternCompileError {
    /// Absolute path to the Rust source file containing the step.
    pub path: Box<str>,
    /// Fully qualified function name (module path + function identifier).
    pub function: Box<str>,
    /// Step keyword (Given/When/Then).
    pub keyword: StepType,
    /// The original pattern string.
    pub pattern: Box<str>,
    /// The underlying pattern compilation error.
    #[source]
    pub source: PatternError,
}

impl StepPatternCompileError {
    /// Build a compilation error with context from an indexed step.
    fn new(path: &Path, step: &IndexedStepDefinition, source: PatternError) -> Self {
        Self {
            path: path.display().to_string().into_boxed_str(),
            function: format_function_id(&step.function).into_boxed_str(),
            keyword: step.keyword,
            pattern: step.pattern.clone().into_boxed_str(),
            source,
        }
    }
}

/// Render a function identifier with its module path.
fn format_function_id(function: &RustFunctionId) -> String {
    if function.module_path.is_empty() {
        return function.name.clone();
    }

    format!("{}::{}", function.module_path.join("::"), function.name)
}

/// Identity of one compiled step within a [`StepDefinitionRegistry`].
///
/// Identities are allocated monotonically and never reused while the registry
/// lives. They replace pointer addresses as the cross-map key, so invalidating
/// one file cannot alias a retired entry with a newer allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StepId(u64);

/// Compiled steps for one Gherkin keyword, in insertion order.
///
/// `ids` is parallel to `steps`: the entry at each position is the identity
/// recorded in `keyword_positions`. Keeping both vectors in one type makes the
/// paired `swap_remove` calls the only way to remove an entry, so the vectors
/// cannot drift apart.
#[derive(Debug, Default)]
struct KeywordBucket {
    /// Compiled steps in insertion order.
    steps: Vec<Arc<CompiledStepDefinition>>,
    /// Registry identities, parallel to `steps`.
    ids: Vec<StepId>,
}

impl KeywordBucket {
    /// Append a compiled step and return its position in the bucket.
    fn push(&mut self, id: StepId, step: Arc<CompiledStepDefinition>) -> usize {
        let position = self.steps.len();
        self.steps.push(step);
        self.ids.push(id);
        position
    }

    /// Remove the step at `position`, mirroring the removal in both vectors.
    ///
    /// Returns the identity of the entry that `Vec::swap_remove` moved into
    /// `position`, so the caller can update that entry's recorded position.
    fn swap_remove(&mut self, position: usize) -> Option<StepId> {
        self.steps.swap_remove(position);
        self.ids.swap_remove(position);
        self.ids.get(position).copied()
    }

    /// Return the compiled steps in insertion order.
    fn as_slice(&self) -> &[Arc<CompiledStepDefinition>] { self.steps.as_slice() }

    /// Return whether the bucket holds no compiled steps.
    fn is_empty(&self) -> bool { self.steps.is_empty() }
}

/// In-memory registry of compiled step patterns.
#[derive(Debug, Default)]
pub struct StepDefinitionRegistry {
    /// Compiled steps grouped by their source file.
    steps_by_file: HashMap<PathBuf, Vec<Arc<CompiledStepDefinition>>>,
    /// Compiled steps grouped by Gherkin keyword.
    steps_by_keyword: HashMap<StepType, KeywordBucket>,
    /// Reverse mapping from source files to keyword entries.
    reverse_index: HashMap<PathBuf, Vec<ReverseIndexEntry>>,
    /// Positions of compiled steps within each keyword bucket.
    keyword_positions: HashMap<StepType, HashMap<StepId, usize>>,
    /// Cached specificity facts keyed by registry identity.
    specificity_by_id: HashMap<StepId, SpecificityScore>,
    /// Next step identity to allocate.
    next_id: u64,
}

/// Identifies one compiled step within a keyword index.
#[derive(Debug, Clone, Copy)]
struct ReverseIndexEntry {
    /// Gherkin keyword containing the entry.
    keyword: StepType,
    /// Registry identity for the compiled step.
    id: StepId,
}

impl StepDefinitionRegistry {
    /// Replace all compiled step definitions for a single Rust source file.
    ///
    /// This method invalidates previously compiled entries for the same path
    /// and then repopulates the registry from the provided file index.
    pub fn replace_rust_file(&mut self, index: &RustStepFileIndex) -> Vec<StepPatternCompileError> {
        self.invalidate_file(&index.path);

        let (compiled, errors) = Self::compile_steps(index);
        self.insert_compiled_steps(&index.path, compiled);
        errors
    }

    /// Compile each indexed step definition for one Rust source file.
    fn compile_steps(
        index: &RustStepFileIndex,
    ) -> (Vec<CompiledStepDefinition>, Vec<StepPatternCompileError>) {
        let mut compiled = Vec::new();
        let mut errors = Vec::new();

        for step in &index.step_definitions {
            match compile_step_definition(&index.path, step) {
                Ok(step) => compiled.push(step),
                Err(err) => errors.push(err),
            }
        }

        (compiled, errors)
    }

    /// Allocate the registry's next step identity.
    ///
    /// Identities are monotonic and are never reissued within a registry
    /// lifetime, so a retired entry can never alias a newer one. The counter
    /// is cumulative: exhaustion would require more than `u64::MAX` step
    /// insertions over that lifetime, not merely a large live index, so
    /// overflow handling is deliberately omitted. Debug builds trap the
    /// overflow; a release build could only wrap after that unreachable number
    /// of insertions, which is the assumption this guarantee rests on.
    fn allocate_step_id(&mut self) -> StepId {
        let id = StepId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Insert compiled steps into the per-file and per-keyword indexes.
    fn insert_compiled_steps(&mut self, path: &Path, compiled: Vec<CompiledStepDefinition>) {
        if compiled.is_empty() {
            return;
        }

        let shared: Vec<_> = compiled.into_iter().map(Arc::new).collect();

        let mut reverse_entries = Vec::with_capacity(shared.len());

        for step in &shared {
            let id = self.allocate_step_id();
            let score = score_for_compiled(&step.pattern);
            let bucket = self.steps_by_keyword.entry(step.keyword).or_default();
            let position = bucket.push(id, Arc::clone(step));
            self.keyword_positions
                .entry(step.keyword)
                .or_default()
                .insert(id, position);
            self.specificity_by_id.insert(id, score);

            reverse_entries.push(ReverseIndexEntry {
                keyword: step.keyword,
                id,
            });
        }

        self.reverse_index
            .insert(path.to_path_buf(), reverse_entries);
        self.steps_by_file.insert(path.to_path_buf(), shared);
    }

    /// Remove all compiled step definitions for a given Rust source path.
    pub fn invalidate_file(&mut self, path: &Path) {
        self.steps_by_file.remove(path);
        let Some(entries) = self.reverse_index.remove(path) else {
            return;
        };

        for entry in entries {
            self.remove_keyword_entry(entry);
        }
    }

    /// Remove one compiled step from its keyword index.
    fn remove_keyword_entry(&mut self, ReverseIndexEntry { keyword, id }: ReverseIndexEntry) {
        let Some(bucket) = self.steps_by_keyword.get_mut(&keyword) else {
            return;
        };
        let Some(by_id) = self.keyword_positions.get_mut(&keyword) else {
            return;
        };
        let Some(position) = by_id.remove(&id) else {
            return;
        };
        self.specificity_by_id.remove(&id);

        if let Some(moved) = bucket.swap_remove(position) {
            by_id.insert(moved, position);
        }

        if bucket.is_empty() {
            self.steps_by_keyword.remove(&keyword);
            self.keyword_positions.remove(&keyword);
        }
    }

    /// Return compiled steps for a given keyword.
    #[must_use]
    pub fn steps_for_keyword(&self, keyword: StepType) -> &[Arc<CompiledStepDefinition>] {
        self.steps_by_keyword
            .get(&keyword)
            .map_or(&[], KeywordBucket::as_slice)
    }

    /// Return keyword-compatible definitions from the closed selected libraries.
    #[must_use]
    pub fn steps_for_keyword_in_scope(
        &self,
        keyword: StepType,
        libraries: &[String],
    ) -> Vec<&Arc<CompiledStepDefinition>> {
        self.steps_for_keyword(keyword)
            .iter()
            .filter(|step| libraries.iter().any(|library| library == &step.library))
            .collect()
    }

    /// Return keyword-compatible definitions with their cached specificity.
    ///
    /// The returned rows pair each definition identity with the cached score
    /// collected at indexing time, so diagnostics never rescan or rescore a
    /// pattern. Repeated library names contribute definitions once.
    #[must_use]
    pub(crate) fn steps_for_keyword_in_scope_with_scores(
        &self,
        keyword: StepType,
        libraries: &[String],
    ) -> Vec<(&Arc<CompiledStepDefinition>, SpecificityScore)> {
        let Some(bucket) = self.steps_by_keyword.get(&keyword) else {
            return Vec::new();
        };
        let mut seen: Vec<&str> = Vec::with_capacity(libraries.len());
        let mut selected = Vec::new();
        for library in libraries {
            if seen.contains(&library.as_str()) {
                continue;
            }
            seen.push(library.as_str());
            for (step, id) in bucket.steps.iter().zip(bucket.ids.iter()) {
                if &step.library == library {
                    let score = self.specificity_by_id.get(id).copied().unwrap_or_default();
                    selected.push((step, score));
                }
            }
        }
        selected
    }

    /// Return compiled steps originating from a single Rust source file.
    #[must_use]
    pub fn steps_for_file(&self, path: &Path) -> &[Arc<CompiledStepDefinition>] {
        self.steps_by_file.get(path).map_or(&[], Vec::as_slice)
    }
}

/// Compute and cache a step pattern's specificity score at indexing time.
///
/// A scoring-only failure retains the default score and warns at the boundary;
/// the pattern itself already compiled through the registration error path.
fn score_for_compiled(pattern: &str) -> SpecificityScore {
    SpecificityScore::calculate(pattern).unwrap_or_else(|err| {
        tracing::warn!(
            pattern = %pattern,
            error = %err,
            "specificity calculation failed for indexed step pattern"
        );
        SpecificityScore::default()
    })
}

/// Compile one indexed step definition into a registry entry.
fn compile_step_definition(
    path: &Path,
    step: &IndexedStepDefinition,
) -> Result<CompiledStepDefinition, StepPatternCompileError> {
    let regex = compile_regex_from_pattern(&step.pattern)
        .map_err(|err| StepPatternCompileError::new(path, step, err))?;

    Ok(CompiledStepDefinition {
        library: step.library.clone(),
        keyword: step.keyword,
        pattern: step.pattern.clone(),
        pattern_inferred: step.pattern_inferred,
        regex,
        function: step.function.clone(),
        source_path: path.to_path_buf(),
        parameters: step.parameters.clone(),
        expects_table: step.expects_table,
        expects_docstring: step.expects_docstring,
        attribute_span: step.attribute_span,
    })
}

#[cfg(test)]
mod tests;
