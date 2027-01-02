//! Seeded negative control N1: the projection drops a duplicate occurrence.
//!
//! Copies the real projection twin and seeds one fault: once one placeholder
//! has been recorded, every later placeholder is skipped. Removing the
//! `&& occurrences.is_empty()` fault restores the verified projection. The
//! projection contract requires every placeholder token to contribute an
//! occurrence, so the loop invariant fails on the second placeholder token.

use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec};
use vstd::view::View;

verus! {

broadcast use vstd::seq::group_seq_axioms;

pub use crate::kernel::{PlaceholderOccurrence, Token};

/// Build the ordered occurrences and distinct names from lexed tokens.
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
            let is_new = !name_is_recorded(&distinct, name.as_str());
            if is_new {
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
            // Seeded fault: duplicate placeholder occurrences are dropped.
            if is_new {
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
            }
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
