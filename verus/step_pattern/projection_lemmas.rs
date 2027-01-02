//! Lemmas for the step-pattern occurrence projection proof.
//!
//! These lemmas connect one loop iteration of `project_occurrences` to the
//! recursive reference definitions `occ_views_upto` and `distinct_upto`, and
//! carry the agreement between the produced vectors and those references.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;

use crate::kernel::{PlaceholderOccurrence, Token};
use crate::projection_spec::{
    contains_name, distinct_match, distinct_upto, occ_view, occ_views_upto, occs_match,
    token_occ_view,
};

verus! {

/// One token extends the placeholder-view sequence according to its view.
pub proof fn lemma_occ_view_step(tokens: Seq<Token>, upto: int)
    requires 0 <= upto < tokens.len(),
    ensures occ_views_upto(tokens, upto + 1) ==
        match token_occ_view(tokens[upto]) {
            Some(view) => occ_views_upto(tokens, upto).push(view),
            None => occ_views_upto(tokens, upto),
        },
{
}

/// Distinct-name agreement transfers membership of a name.
pub proof fn lemma_contains_name_match(left: Seq<String>, right: Seq<String>, name: Seq<char>)
    requires distinct_match(left, right),
    ensures contains_name(left, name) == contains_name(right, name),
{
    if contains_name(left, name) {
        let k = choose|k: int| 0 <= k < left.len() && left[k]@ == name;
        assert(right[k]@ == left[k]@);
        assert(contains_name(right, name));
    }
    if contains_name(right, name) {
        let k = choose|k: int| 0 <= k < right.len() && right[k]@ == name;
        assert(left[k]@ == right[k]@);
        assert(contains_name(left, name));
    }
}

/// Recording a new name preserves the distinct-name agreement when the
/// reference list also appends it.
pub proof fn lemma_distinct_match_push(names: Seq<String>, spec: Seq<String>, name: String)
    requires distinct_match(names, spec), !contains_name(spec, name@),
    ensures distinct_match(names.push(name), spec.push(name)),
{
    assert forall|i: int| #![trigger names.push(name)[i], spec.push(name)[i]]
        0 <= i < names.push(name).len() implies names.push(name)[i]@ == spec.push(name)[i]@ by {
        if i < names.len() {
            assert(names.push(name)[i] == names[i]);
            assert(spec.push(name)[i] == spec[i]);
        }
    }
}

/// Appending one occurrence keeps the occurrence-view agreement.
pub proof fn lemma_occs_push(
    occs: Seq<PlaceholderOccurrence>,
    views: Seq<(Seq<char>, Option<Seq<char>>, int, int)>,
    occ: PlaceholderOccurrence,
    view: (Seq<char>, Option<Seq<char>>, int, int),
)
    requires occs_match(occs, views), occ_view(occ) == view,
    ensures occs_match(occs.push(occ), views.push(view)),
{
    assert forall|i: int| #![trigger occs.push(occ)[i], views.push(view)[i]]
        0 <= i < occs.push(occ).len() implies occ_view(occs.push(occ)[i]) == views.push(view)[i] by {
        if i < occs.len() {
            assert(occs.push(occ)[i] == occs[i]);
            assert(views.push(view)[i] == views[i]);
        }
    }
}

}
