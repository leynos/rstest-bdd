//! Block-local Examples data model.
//!
//! Each `Examples:` block owns its headers, merged tags, source identity, and
//! rows; a row keeps its own cells, generated label, rendered title, and
//! original ordinal within the block. Those fields travel together so tag
//! filtering and code generation cannot separate a row from its source or
//! metadata.

use rstest_bdd_patterns::find_outline_placeholders;

/// A single `Examples:` block within a scenario outline.
#[derive(Clone, Debug)]
pub(crate) struct ExampleBlock {
    /// Column headers declared by this block's table.
    ///
    /// Empty when the block declares no table. A tableless block contributes
    /// no cases but remains in the model so source identity is preserved.
    pub(crate) headers: Vec<String>,
    /// Data rows after the header row, each aligned with `headers`.
    pub(crate) rows: Vec<BlockRow>,
    /// Union of feature, scenario, and this block's tags.
    pub(crate) tags: Vec<String>,
    /// Zero-based source position among the scenario's Examples blocks.
    pub(crate) ordinal: usize,
    /// 1-based source line of the `Examples:` keyword.
    pub(crate) line: usize,
    /// Optional name declared after the `Examples:` keyword.
    pub(crate) name: Option<String>,
}

impl ExampleBlock {
    /// Returns a human-readable reference for diagnostics.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// let reference = block.describe();
    /// assert_eq!(reference, "Examples block 2 \"Supplier ordering\" (line 12)");
    /// ```
    pub(crate) fn describe(&self) -> String {
        let name = self
            .name
            .as_ref()
            .map_or_else(String::new, |name| format!(" \"{name}\""));
        format!(
            "Examples block {}{name} (line {})",
            self.ordinal + 1,
            self.line
        )
    }

    /// Iterate this block's rows that generate a test case.
    fn cases(&self) -> impl Iterator<Item = &BlockRow> + '_ {
        self.rows.iter().filter(|row| row.case_name.is_some())
    }

    /// Returns whether any row in this block generates a case.
    pub(crate) fn has_cases(&self) -> bool { self.cases().next().is_some() }
}

/// One data row from an `Examples:` block.
///
/// The label is `Some` exactly when the row generates a case. It is allocated
/// in source order before tag filtering, so a surviving row keeps its suffix
/// even when earlier rows are removed.
#[derive(Clone, Debug)]
pub(crate) struct BlockRow {
    /// Values from the row's cells, aligned with the owning block's headers.
    cells: Vec<String>,
    /// Label emitted as `#[case::<label>(...)]`, or `None` for an empty row.
    case_name: Option<String>,
    /// Scenario title with this row's placeholders substituted.
    display_name: String,
    /// Zero-based source position of this data row within its own block.
    ///
    /// Filtering retains whole blocks and source order, so this ordinal plus
    /// the block's `ordinal` identifies the originating row even after other
    /// blocks are pruned.
    ordinal: usize,
}

impl BlockRow {
    /// Build a row from its cells, allocated label, display name, and ordinal.
    ///
    /// Callers outside extraction pass `None` only for an all-empty row, which
    /// generates no case.
    pub(crate) fn new(
        cells: Vec<String>,
        case_name: Option<String>,
        display_name: String,
        ordinal: usize,
    ) -> Self {
        Self {
            cells,
            case_name,
            display_name,
            ordinal,
        }
    }

    /// Cell values aligned with the owning block's headers.
    pub(crate) fn cells(&self) -> &[String] { &self.cells }

    /// Scenario title rendered against this row's values.
    pub(crate) fn display_name(&self) -> &str { &self.display_name }

    /// Zero-based source position of this row within its owning block.
    pub(crate) fn ordinal(&self) -> usize { self.ordinal }

    /// The case label and cells to emit, when this row generates a case.
    pub(crate) fn as_case(&self) -> Option<(&str, &[String])> {
        self.case_name
            .as_deref()
            .map(|name| (name, self.cells.as_slice()))
    }
}

/// Every `Examples:` block declared by a scenario, in source order.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Blocks in declaration order, with tableless blocks retained.
    pub(crate) blocks: Vec<ExampleBlock>,
}

impl ExampleTable {
    /// Iterate the case-generating rows with their cells and effective tags.
    ///
    /// The tags travel with the row so tag filtering cannot separate a row from
    /// its metadata; callers that substitute steps use
    /// [`Self::cases_with_headers`] to reach the owning block's headers as
    /// well.
    pub(crate) fn cases(&self) -> impl Iterator<Item = (&[String], &[String])> + '_ {
        self.blocks.iter().flat_map(|block| {
            block
                .cases()
                .map(move |row| (row.cells(), block.tags.as_slice()))
        })
    }

    /// Iterate the case-generating rows with the headers of their own block.
    ///
    /// A row must be substituted against its own block's headers, because a
    /// later block may reorder columns or add a column no step uses.
    pub(crate) fn cases_with_headers(
        &self,
    ) -> impl Iterator<Item = (&ExampleBlock, &BlockRow)> + '_ {
        self.blocks
            .iter()
            .flat_map(|block| block.cases().map(move |row| (block, row)))
    }

    /// Iterate the case-generating rows with their cells, tags, and rendered
    /// display name.
    ///
    /// Every per-row runtime value — tags, step array, case index, and title —
    /// comes from this one sequence, so the hidden case index cannot pick one
    /// row's title and another row's steps.
    ///
    /// Emission now reads the block and row directly to pair headers with
    /// cells; this combined view remains a test helper for checking that the
    /// compact case sequence stays aligned.
    #[cfg(test)]
    pub(crate) fn cases_with_names(
        &self,
    ) -> impl Iterator<Item = (&[String], &[String], &str)> + '_ {
        self.cases_with_headers()
            .map(|(block, row)| (row.cells(), block.tags.as_slice(), row.display_name()))
    }

    /// Returns whether any block contributes a case.
    pub(crate) fn has_cases(&self) -> bool { self.cases().next().is_some() }

    /// Returns whether `text` references a header declared by any block.
    ///
    /// The check intentionally covers all blocks, not only emitting ones, so
    /// the narrow empty-outline compatibility path rejects a placeholder even
    /// when its block declares no rows. Undeclared angle-bracket text stays
    /// literal per ADR-0038.
    pub(crate) fn references_header_in(&self, text: &str) -> bool {
        self.blocks
            .iter()
            .any(|block| !find_outline_placeholders(text, block.headers.as_slice()).is_empty())
    }

    /// Keep only the blocks whose merged tags satisfy `keep`.
    ///
    /// Returns `false` without changing the table when no row matches; this
    /// preserves the no-match behaviour callers rely on for tag diagnostics.
    /// Blocks keep their own tags, so pruning one block cannot disturb the
    /// source identity of another.
    pub(crate) fn retain_rows_by_tags(&mut self, keep: impl Fn(&[String]) -> bool) -> bool {
        let kept: Vec<bool> = self
            .blocks
            .iter()
            .map(|block| !block.rows.is_empty() && keep(&block.tags))
            .collect();
        if !kept.contains(&true) {
            return false;
        }
        let mut matched = kept.into_iter();
        self.blocks.retain(|_| matched.next().unwrap_or(false));
        true
    }
}

/// Build a one-block table from headers and `(cells, label)` rows.
///
/// A test-support constructor for fixtures that only need a single block; the
/// rows carry no tags and an empty display name, which is all the consumers in
/// these tests read.
#[cfg(test)]
pub(crate) fn single_block_table(
    headers: &[&str],
    rows: &[(Vec<String>, Option<&str>)],
) -> ExampleTable {
    let rows = rows
        .iter()
        .enumerate()
        .map(|(ordinal, (cells, label))| {
            BlockRow::new(
                cells.clone(),
                label.map(str::to_owned),
                String::new(),
                ordinal,
            )
        })
        .collect();
    ExampleTable {
        blocks: vec![ExampleBlock {
            headers: headers.iter().map(|header| (*header).to_owned()).collect(),
            rows,
            tags: Vec::new(),
            ordinal: 0,
            line: 0,
            name: None,
        }],
    }
}

/// Build a one-block table whose block carries the supplied tags.
///
/// Like [`single_block_table`], but for fixtures that assert per-row tag
/// metadata: every case-generating row inherits `tags`.
#[cfg(test)]
pub(crate) fn tagged_block_table(
    headers: &[&str],
    tags: &[&str],
    rows: &[(Vec<String>, Option<&str>)],
) -> ExampleTable {
    let mut table = single_block_table(headers, rows);
    if let Some(block) = table.blocks.first_mut() {
        block.tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
    }
    table
}
