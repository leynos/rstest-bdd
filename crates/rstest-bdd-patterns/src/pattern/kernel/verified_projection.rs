//! Verus-verified twin of the step-pattern occurrence projection.
//!
//! This module is compiled only when Verus expands `verus!`
//! (`cfg(verus_keep_ghost)`). It defines the ghost-side `Token` and
//! `PlaceholderOccurrence` and repeats the executable logic of
//! `project_occurrences` and `name_is_recorded` from `kernel/projection.rs`,
//! with the loop invariants and final assertions that establish the projection
//! contract. See [`super::verified`] for the scan twin and the bridge between
//! the shipped definitions and the twins.

use vstd::{
    prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec},
    view::View,
};

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// Token produced by the pattern lexer.
///
/// Patterns are tokenized into a sequence of literal text segments and
/// placeholder markers. Stray braces that do not form valid placeholders
/// are preserved as separate tokens.
#[verifier::allow(autoderive_clone_without_spec)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    /// Literal text segment (e.g., `"Given "` from `"Given {value}"`).
    Literal(String),
    /// A valid placeholder with an optional type hint.
    Placeholder {
        /// Byte offset of the opening brace in the original pattern.
        start: usize,
        /// Exclusive byte offset after the placeholder's closing brace.
        end: usize,
        /// Placeholder identifier (e.g., `"value"` from `"{value:u32}"`).
        name: String,
        /// Optional type hint (e.g., `Some("u32")` from `"{value:u32}"`).
        hint: Option<String>,
    },
    /// An unmatched opening brace that does not start a valid placeholder.
    OpenBrace {
        /// Byte offset of the brace in the original pattern.
        index: usize,
    },
    /// An unmatched closing brace.
    CloseBrace {
        /// Byte offset of the brace in the original pattern.
        index: usize,
    },
}

/// One placeholder occurrence in a step pattern, in source order.
///
/// Duplicate names are preserved: `{x} and {x}` yields two occurrences, each
/// with its own byte span and optional hint.
#[verifier::allow(autoderive_clone_without_spec)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderOccurrence {
    /// Placeholder identifier (e.g., `"value"` from `"{value:u32}"`).
    pub name: String,
    /// Optional type hint (e.g., `Some("u32")`).
    pub hint: Option<String>,
    /// Byte offset of the opening `{` in the original pattern.
    pub start: usize,
    /// Exclusive byte offset after the closing `}` in the original pattern.
    pub end: usize,
}

/// Build the ordered occurrences and distinct names from lexed tokens.
///
/// Every placeholder token contributes one occurrence in source order, with
/// its name, optional hint and byte span. Duplicate names keep their own
/// occurrence, and the distinct list records each name at its first
/// occurrence.
pub fn project_occurrences(
    tokens: &[Token],
) -> (result: (Vec<PlaceholderOccurrence>, Vec<String>))
    ensures crate::projection_spec::projection_contract(tokens@, result.0@, result.1@),
{
    let mut occurrences: Vec<PlaceholderOccurrence> = Vec::with_capacity(tokens.len());
    let mut distinct: Vec<String> = Vec::new();
    let mut index: usize = 0;
    #[verus_spec(
        invariant
            index <= tokens@.len(),
            crate::projection_spec::occs_match(
                occurrences@,
                crate::projection_spec::occ_views_upto(tokens@, index as int),
            ),
            crate::projection_spec::distinct_match(
                distinct@,
                crate::projection_spec::distinct_upto(tokens@, index as int),
            ),
            distinct@.len() <= occurrences@.len(),
        decreases tokens@.len() - index,
    )]
    while index < tokens.len() {
        proof! { assert(index < tokens@.len()); }
        let Some(token) = tokens.get(index) else {
            index += 1;
            continue;
        };
        proof! { assert(tokens@[index as int] == *token); }
        if let Token::Placeholder {
            start,
            end,
            name,
            hint,
        } = token
        {
            proof! {
                let view = (name@, crate::projection_spec::hint_view(*hint), *start as int, *end as int);
                assert(crate::projection_spec::token_occ_view(tokens@[index as int]) == Some(view));
                assert(crate::projection_spec::occ_views_upto(tokens@, index as int + 1)
                    == crate::projection_spec::occ_views_upto(tokens@, index as int).push(view)) by {
                    crate::kernel_lemmas::lemma_occ_view_step(tokens@, index as int);
                };
            }
            if !name_is_recorded(&distinct, name.as_str()) {
                proof! {
                    crate::kernel_lemmas::lemma_contains_name_match(
                        distinct@,
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        name@,
                    );
                    assert(!crate::projection_spec::contains_name(
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        name@,
                    ));
                }
                distinct.push(name.clone());
                proof! {
                    assert(distinct@.last()@ == name@);
                    assert(distinct@ == distinct@.drop_last().push(distinct@.last()));
                    assert(crate::projection_spec::distinct_upto(tokens@, index as int + 1)
                        == crate::projection_spec::distinct_upto(tokens@, index as int).push(*name));
                    crate::kernel_lemmas::lemma_distinct_match_push(
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        distinct@.last(),
                    );
                    assert(crate::projection_spec::distinct_match(
                        distinct@,
                        crate::projection_spec::distinct_upto(tokens@, index as int + 1),
                    ));
                }
            } else {
                proof! {
                    crate::kernel_lemmas::lemma_contains_name_match(
                        distinct@,
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        name@,
                    );
                    assert(crate::projection_spec::contains_name(
                        crate::projection_spec::distinct_upto(tokens@, index as int),
                        name@,
                    ));
                    assert(crate::projection_spec::distinct_upto(tokens@, index as int + 1)
                        == crate::projection_spec::distinct_upto(tokens@, index as int));
                }
            }
            let occ = PlaceholderOccurrence {
                name: name.clone(),
                hint: hint.clone(),
                start: *start,
                end: *end,
            };
            proof! {
                let view = (name@, crate::projection_spec::hint_view(*hint), *start as int, *end as int);
                assert(crate::projection_spec::occ_view(occ) == view);
                crate::kernel_lemmas::lemma_occs_push(
                    occurrences@,
                    crate::projection_spec::occ_views_upto(tokens@, index as int),
                    occ,
                    view,
                );
            }
            occurrences.push(occ);
        } else {
            proof! {
                assert(crate::projection_spec::token_occ_view(tokens@[index as int]) is None);
                crate::kernel_lemmas::lemma_occ_view_step(tokens@, index as int);
                assert(crate::projection_spec::occ_views_upto(tokens@, index as int + 1)
                    == crate::projection_spec::occ_views_upto(tokens@, index as int));
                assert(crate::projection_spec::distinct_upto(tokens@, index as int + 1)
                    == crate::projection_spec::distinct_upto(tokens@, index as int));
            }
        }
        proof! { assert(distinct@.len() <= occurrences@.len()); }
        index += 1;
    }
    (occurrences, distinct)
}

/// Return whether `name` already appears in `names`.
pub fn name_is_recorded(names: &[String], name: &str) -> (result: bool)
    ensures result == crate::projection_spec::contains_name(names@, name@),
{
    let mut index: usize = 0;
    #[verus_spec(
        invariant
            index <= names@.len(),
            forall|k: int| #![trigger names@[k]] 0 <= k < index as int ==> names@[k]@ != name@,
        decreases names@.len() - index,
    )]
    while index < names.len() {
        proof! { assert(index < names@.len()); }
        let Some(existing) = names.get(index) else {
            proof! { assert(false); }
            index += 1;
            continue;
        };
        proof! { assert(names@[index as int] == *existing); }
        if existing.as_str() == name {
            proof! {
                assert(names@[index as int]@ == name@);
                assert(crate::projection_spec::contains_name(names@, name@));
            }
            return true;
        }
        proof! { assert(names@[index as int]@ != name@); }
        index += 1;
    }
    proof! {
        assert(index == names@.len());
        assert forall|k: int| #![trigger names@[k]]
            0 <= k < names@.len() implies names@[k]@ != name@ by {
            assert(k < index as int);
        }
        assert(!crate::projection_spec::contains_name(names@, name@));
    }
    false
}

}
