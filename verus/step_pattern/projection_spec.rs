//! Specifications for the step-pattern occurrence projection.
//!
//! `occ_views_upto` filters a token prefix down to the placeholder views in
//! source order, and `distinct_upto` records each placeholder name at its
//! first occurrence. `projection_contract` states that the production
//! `project_occurrences` output matches both references: every placeholder
//! token contributes one occurrence with its name, hint and byte span in
//! order, and the distinct list is the first-seen deduplication of those
//! names.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;

use crate::kernel::{PlaceholderOccurrence, Token};

verus! {

/// The name and hint views of an optional hint.
pub open spec fn hint_view(hint: Option<String>) -> Option<Seq<char>> {
    match hint {
        Some(text) => Some(text@),
        None => None,
    }
}

/// The occurrence view of a token, if it is a placeholder.
pub open spec fn token_occ_view(token: Token) -> Option<(Seq<char>, Option<Seq<char>>, int, int)> {
    match token {
        Token::Placeholder { start, end, name, hint } =>
            Some((name@, hint_view(hint), start as int, end as int)),
        _ => None,
    }
}

/// The occurrence view of one projected placeholder occurrence.
pub open spec fn occ_view(occurrence: PlaceholderOccurrence) -> (Seq<char>, Option<Seq<char>>, int, int) {
    (occurrence.name@, hint_view(occurrence.hint), occurrence.start as int, occurrence.end as int)
}

/// The placeholder views of `tokens[0..upto)`, in source order.
pub open spec fn occ_views_upto(tokens: Seq<Token>, upto: int)
    -> Seq<(Seq<char>, Option<Seq<char>>, int, int)>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        let prev = occ_views_upto(tokens, upto - 1);
        match token_occ_view(tokens[upto - 1]) {
            Some(view) => prev.push(view),
            None => prev,
        }
    }
}

/// The projected occurrences agree with the placeholder views of the tokens.
pub open spec fn occs_match(
    occurrences: Seq<PlaceholderOccurrence>,
    views: Seq<(Seq<char>, Option<Seq<char>>, int, int)>,
) -> bool {
    occurrences.len() == views.len()
        && forall|i: int| #![trigger occurrences[i], views[i]]
            0 <= i < occurrences.len() ==> occ_view(occurrences[i]) == views[i]
}

/// Whether `name` already appears in `names`.
pub open spec fn contains_name(names: Seq<String>, name: Seq<char>) -> bool {
    exists|k: int| #![trigger names[k]] 0 <= k < names.len() && names[k]@ == name
}

/// The distinct names of `tokens[0..upto)` in first-seen order.
pub open spec fn distinct_upto(tokens: Seq<Token>, upto: int) -> Seq<String>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        let prev = distinct_upto(tokens, upto - 1);
        match tokens[upto - 1] {
            Token::Placeholder { name, .. } => {
                if contains_name(prev, name@) { prev } else { prev.push(name) }
            }
            _ => prev,
        }
    }
}

/// The projected distinct names agree with the reference first-seen list.
pub open spec fn distinct_match(names: Seq<String>, spec: Seq<String>) -> bool {
    names.len() == spec.len()
        && forall|i: int| #![trigger names[i], spec[i]]
            0 <= i < names.len() ==> names[i]@ == spec[i]@
}

/// Postcondition of `project_occurrences`.
pub open spec fn projection_contract(
    tokens: Seq<Token>,
    occurrences: Seq<PlaceholderOccurrence>,
    distinct: Seq<String>,
) -> bool {
    &&& occs_match(occurrences, occ_views_upto(tokens, tokens.len() as int))
    &&& distinct_match(distinct, distinct_upto(tokens, tokens.len() as int))
    &&& distinct.len() <= occurrences.len()
}

}
