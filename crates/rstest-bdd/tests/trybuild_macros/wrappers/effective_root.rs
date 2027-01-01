//! Physical wrapper target-root folding for trybuild diagnostics.
//!
//! A Cargo wrapper may leave the workspace `target` as a symlink to a cache
//! directory, so nested diagnostics can name the physical root rather than the
//! lexical `CARGO_TARGET_DIR`. This module folds only paths beneath that root's
//! trybuild staging tree back to the shared snapshot token.

use super::{
    NormalizerInput,
    target_dir::{is_component_boundary_after, is_component_boundary_before},
};

/// The shared token every run-specific target-directory spelling folds to.
const TARGET_TOKEN: &str = "$WORKSPACE/target";

/// A physical root a wrapper's target link resolves to.
#[derive(Clone, Copy)]
struct EffectiveRoot<'a>(&'a str);

/// Text selected for a physical-root replacement pass.
#[derive(Clone, Copy)]
struct FoldInput<'a>(&'a str);

/// Fold a physical target root behind a wrapper's `target` link to the shared
/// token.
///
/// A Cargo wrapper may place the nested trybuild tree behind a symlink or
/// junction while the macro sees the resolved `CARGO_MANIFEST_DIR`. The
/// diagnostic then names that physical root, which exact root substitution
/// cannot see. Only paths beneath `<effective_root>/tests/trybuild` are
/// folded, using forward slashes like the committed snapshots; relative and
/// unrelated paths, and already-normalized output, are left alone.
pub(crate) fn normalize_effective_target_root(
    input: NormalizerInput<'_>,
    effective_root: Option<&str>,
) -> String {
    let Some(root) = effective_root.filter(|value| !value.trim().is_empty()) else {
        return input.as_ref().to_owned();
    };
    let root = EffectiveRoot(root);
    let mut rewritten = input.as_ref().to_owned();
    for spelling in effective_root_spellings(root) {
        if is_workspace_target_root(EffectiveRoot(spelling.as_str())) {
            continue;
        }
        rewritten =
            replace_effective_root_occurrences(FoldInput(rewritten.as_str()), spelling.as_str());
    }
    rewritten
}

/// Whether a root is the normalized `$WORKSPACE/target` token itself.
fn is_workspace_target_root(root: EffectiveRoot<'_>) -> bool {
    let trimmed = root.0.trim_end_matches(['/', '\\']);
    trimmed == TARGET_TOKEN || trimmed == TARGET_TOKEN.replace('/', "\\")
}

/// Spellings of a physical nested root a diagnostic may print, all folding to
/// the forward-slash token the committed snapshots use on every host.
fn effective_root_spellings(root: EffectiveRoot<'_>) -> Vec<String> {
    let value = root.0.trim_end_matches(['/', '\\']);
    let mut spellings = vec![
        value.to_owned(),
        value.replace('\\', "/"),
        value.replace('/', "\\"),
    ];
    spellings.retain(|spelling| !spelling.is_empty());
    spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
    spellings.dedup();
    spellings
}

/// Replace physical nested roots that occupy complete path components.
fn replace_effective_root_occurrences(text: FoldInput<'_>, candidate: &str) -> String {
    let mut rewritten = String::with_capacity(text.0.len());
    let mut cursor = 0;
    while let Some((start, end, folded)) = next_root_match(text, cursor, candidate) {
        rewritten.push_str(text.0.get(cursor..start).unwrap_or_default());
        rewritten.push_str(&folded);
        cursor = end;
    }
    rewritten.push_str(text.0.get(cursor..).unwrap_or_default());
    rewritten
}

/// Find the next physical-root match at or after `cursor`.
fn next_root_match(
    text: FoldInput<'_>,
    cursor: usize,
    candidate: &str,
) -> Option<(usize, usize, String)> {
    let rest = text.0.get(cursor..)?;
    let start = cursor + rest.find(candidate)?;
    let before = text
        .0
        .get(cursor..start)
        .and_then(|prefix| prefix.chars().next_back());
    let after = text.0.get(start + candidate.len()..)?;
    if before.is_none_or(is_component_boundary_before)
        && let Some(path_end) = staged_path_end(FoldInput(after))
    {
        let tail = after.get(..path_end)?.replace('\\', "/");
        return Some((
            start,
            start + candidate.len() + path_end,
            format!("{TARGET_TOKEN}{tail}"),
        ));
    }
    let skip = rest
        .get(start - cursor..)
        .and_then(|tail| tail.chars().next())
        .map_or(1, char::len_utf8);
    let end = start + skip;
    Some((
        start,
        end,
        text.0.get(start..end).unwrap_or_default().to_owned(),
    ))
}

/// End of the staged path at the start of `tail`, when it exists.
fn staged_path_end(tail: FoldInput<'_>) -> Option<usize> {
    if !has_trybuild_staging_tail(tail) {
        return None;
    }
    Some(
        tail.0
            .find(|character: char| {
                character.is_whitespace() || matches!(character, '`' | '"' | '\'' | ')' | ']' | '}')
            })
            .unwrap_or(tail.0.len()),
    )
}

/// Whether text begins with the trybuild staging tail at a component boundary.
fn has_trybuild_staging_tail(tail: FoldInput<'_>) -> bool {
    ["/tests/trybuild", "\\tests\\trybuild"]
        .into_iter()
        .filter_map(|prefix| tail.0.strip_prefix(prefix))
        .any(|rest| rest.is_empty() || rest.chars().next().is_some_and(is_component_boundary_after))
}
