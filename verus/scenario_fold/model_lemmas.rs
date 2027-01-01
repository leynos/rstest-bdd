//! Driver-model theorems for the scenario outcome fold.
//!
//! The driver model is `expected_prefix`: the statuses recorded for a plan
//! when a driver breaks at the first terminal, every earlier invocation
//! passing, the terminal skipped or failed, and every later invocation
//! bypassed. The theorems here connect that model to the production kernel:
//!
//! - INV-first-terminal: the driver's status sequence has exactly the
//!   first-terminal shape `first_terminal_contract` describes at the driver's
//!   stop, and `first_terminal_index` recovers that stop.
//! - INV-prefix-order: for a terminal at `t`, every recorded status before it
//!   is live and non-terminal, `t` is the terminal, and everything after it
//!   is bypassed.
//!
//! The policy, fold-precedence, and witness lemmas live in `fold_lemmas.rs`.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::spec::{
    driver_statuses, expected_prefix, first_terminal_contract, first_terminal_of_plan,
    first_terminal_of_prefix, is_terminal_status, lemma_no_terminal_before, live_status,
    no_terminal_before, terminal_spec, StepKind, StepStatus,
};

verus! {

broadcast use {vstd::seq::group_seq_axioms, vstd::seq_lib::group_seq_properties};

/// The length of a driver prefix is the number of invocations it covers.
pub proof fn lemma_expected_prefix_len(plan: Seq<StepKind>, upto: int)
    requires
        0 <= upto <= plan.len(),
    ensures
        expected_prefix(plan, upto).len() == upto,
    decreases upto,
{
    if upto > 0 {
        lemma_expected_prefix_len(plan, upto - 1);
    }
}

/// The recorded status at index `i` of a driver prefix is the live status of
/// the invocation when no earlier stop exists, and bypassed otherwise.
pub proof fn lemma_expected_prefix_index(plan: Seq<StepKind>, upto: int, i: int)
    requires
        0 <= upto <= plan.len(),
        0 <= i < upto,
    ensures
        expected_prefix(plan, upto)[i] == if first_terminal_of_prefix(plan, i).is_some() {
            StepStatus::Bypassed
        } else {
            live_status(plan[i])
        },
    decreases upto,
{
    if upto - 1 == i {
        lemma_expected_prefix_len(plan, upto - 1);
        assert(expected_prefix(plan, upto) == expected_prefix(plan, upto - 1).push(
            if first_terminal_of_prefix(plan, upto - 1).is_some() {
                StepStatus::Bypassed
            } else {
                live_status(plan[upto - 1])
            },
        ));
        assert(expected_prefix(plan, upto - 1).push(
            if first_terminal_of_prefix(plan, upto - 1).is_some() {
                StepStatus::Bypassed
            } else {
                live_status(plan[upto - 1])
            },
        )[i] == if first_terminal_of_prefix(plan, upto - 1).is_some() {
            StepStatus::Bypassed
        } else {
            live_status(plan[upto - 1])
        });
    } else {
        lemma_expected_prefix_index(plan, upto - 1, i);
        lemma_expected_prefix_len(plan, upto - 1);
        let prev = expected_prefix(plan, upto - 1);
        let st = if first_terminal_of_prefix(plan, upto - 1).is_some() {
            StepStatus::Bypassed
        } else {
            live_status(plan[upto - 1])
        };
        assert(expected_prefix(plan, upto) == prev.push(st));
        assert(i < prev.len());
        assert(expected_prefix(plan, upto)[i] == prev[i]);
        if first_terminal_of_prefix(plan, i).is_some() {
            lemma_prefix_stop_monotone(plan, i, upto - 1);
        } else {
            lemma_prefix_stop_none(plan, i, upto - 1);
        }
    }
}

/// The first stop in a prefix `0..upto` is a real index in the prefix and is
/// the smallest terminal invocation in it; when there is none, no invocation
/// in it is terminal.
pub proof fn lemma_prefix_stop_characterization(plan: Seq<StepKind>, upto: int)
    requires
        0 <= upto <= plan.len(),
    ensures
        match first_terminal_of_prefix(plan, upto) {
            Some(t) => 0 <= t < upto && is_terminal_status(live_status(plan[t]))
                && forall|j: int| 0 <= j < t ==> !is_terminal_status(live_status(plan[j])),
            None => forall|j: int|
                0 <= j < upto ==> !is_terminal_status(live_status(plan[j])),
        },
    decreases upto,
{
    if upto > 0 {
        lemma_prefix_stop_characterization(plan, upto - 1);
        if first_terminal_of_prefix(plan, upto - 1).is_some() {
            assert(first_terminal_of_prefix(plan, upto) == first_terminal_of_prefix(plan, upto - 1));
        } else if is_terminal_status(live_status(plan[upto - 1])) {
            assert(first_terminal_of_prefix(plan, upto) == Some(upto - 1));
            assert forall|j: int| 0 <= j < upto - 1 implies !is_terminal_status(
                live_status(plan[j]),
            ) by {
                assert(0 <= j < upto - 1);
            };
        } else {
            assert(first_terminal_of_prefix(plan, upto).is_none());
            assert forall|j: int| 0 <= j < upto implies !is_terminal_status(
                live_status(plan[j]),
            ) by {
                if j < upto - 1 {
                } else {
                    assert(j == upto - 1);
                }
            };
        }
    }
}

/// A stop found in a prefix remains the stop of every longer prefix.
pub proof fn lemma_prefix_stop_monotone(plan: Seq<StepKind>, j: int, k: int)
    requires
        0 <= j <= k <= plan.len(),
    ensures
        first_terminal_of_prefix(plan, j).is_some() ==> first_terminal_of_prefix(plan, k)
            == first_terminal_of_prefix(plan, j),
        first_terminal_of_prefix(plan, k).is_none() ==> first_terminal_of_prefix(plan, j).is_none(),
{
    lemma_prefix_stop_characterization(plan, j);
    lemma_prefix_stop_characterization(plan, k);
    if let Some(t) = first_terminal_of_prefix(plan, j) {
        assert(is_terminal_status(live_status(plan[t])));
        assert(0 <= t < j);
        assert(t < k);
        match first_terminal_of_prefix(plan, k) {
            Some(u) => {
                assert(0 <= u < k && is_terminal_status(live_status(plan[u])));
                if u < t {
                    assert(!is_terminal_status(live_status(plan[u])));
                }
                assert(u == t);
            }
            None => {
                assert(!is_terminal_status(live_status(plan[t])));
            }
        }
    }
}

/// Once a stop exists at `t`, every longer prefix stops at the same index.
pub proof fn lemma_stop_extends(plan: Seq<StepKind>, t: int, j: int)
    requires
        0 <= t < j <= plan.len(),
        first_terminal_of_prefix(plan, t + 1) == Some(t),
    ensures
        first_terminal_of_prefix(plan, j) == Some(t),
{
    lemma_prefix_stop_characterization(plan, j);
    lemma_prefix_stop_characterization(plan, t + 1);
    match first_terminal_of_prefix(plan, j) {
        Some(u) => {
            assert(0 <= u < j && is_terminal_status(live_status(plan[u])));
            if u < t {
                assert(u < t + 1);
                assert(!is_terminal_status(live_status(plan[u])));
            }
            assert(u == t);
        }
        None => {
            assert(!is_terminal_status(live_status(plan[t])));
        }
    }
}

/// A prefix with no stop has no stop in any shorter prefix either.
pub proof fn lemma_prefix_stop_none(plan: Seq<StepKind>, j: int, k: int)
    requires
        0 <= j <= k <= plan.len(),
    ensures
        first_terminal_of_prefix(plan, k).is_none() ==> first_terminal_of_prefix(plan, j).is_none(),
{
    match first_terminal_of_prefix(plan, j) {
        Some(t) => {
            lemma_prefix_stop_monotone(plan, j, k);
        }
        None => {}
    }
}

/// A prefix of a prefix with no stop has no stop.
pub proof fn lemma_prefix_stop_subprefix(plan: Seq<StepKind>, j: int, k: int)
    requires
        0 <= j <= k <= plan.len(),
        first_terminal_of_prefix(plan, k).is_none(),
    ensures
        first_terminal_of_prefix(plan, j).is_none(),
{
    match first_terminal_of_prefix(plan, j) {
        Some(t) => {
            lemma_prefix_stop_monotone(plan, j, k);
        }
        None => {}
    }
}

/// INV-first-terminal and INV-prefix-order: the driver's recorded statuses
/// have exactly the first-terminal shape, and `first_terminal_index` recovers
/// the driver's stop.
pub proof fn lemma_driver_first_terminal(plan: Seq<StepKind>)
    ensures
        match first_terminal_of_plan(plan) {
            Some(t) => first_terminal_contract(driver_statuses(plan), Some(t)),
            None => first_terminal_contract(driver_statuses(plan), None),
        },
        match first_terminal_of_plan(plan) {
            Some(t) => forall|j: int| 0 <= j < t ==> driver_statuses(plan)[j]
                != StepStatus::Bypassed,
            None => true,
        },
        match first_terminal_of_plan(plan) {
            Some(t) => forall|j: int| t < j < plan.len() ==> driver_statuses(plan)[j]
                == StepStatus::Bypassed,
            None => true,
        },
{
    lemma_prefix_stop_characterization(plan, plan.len() as int);
    let statuses = driver_statuses(plan);
    let stop = first_terminal_of_plan(plan);
    match stop {
        Some(t) => {
            lemma_driver_first_terminal_some(plan, t);
        }
        None => {
            lemma_driver_first_terminal_none(plan);
        }
    }
}

/// The `Some(t)` half of [`lemma_driver_first_terminal`].
pub proof fn lemma_driver_first_terminal_some(plan: Seq<StepKind>, t: int)
    requires
        0 <= t < plan.len(),
        first_terminal_of_plan(plan) == Some(t),
    ensures
        first_terminal_contract(driver_statuses(plan), Some(t)),
        forall|j: int| 0 <= j < t ==> driver_statuses(plan)[j] != StepStatus::Bypassed,
        forall|j: int| t < j < plan.len() ==> driver_statuses(plan)[j] == StepStatus::Bypassed,
{
    lemma_prefix_stop_characterization(plan, plan.len() as int);
    lemma_prefix_stop_characterization(plan, t);
    let statuses = driver_statuses(plan);
    assert forall|j: int| 0 <= j < t implies terminal_spec(statuses[j]).is_none() by {
        lemma_expected_prefix_index(plan, plan.len() as int, j);
        match first_terminal_of_prefix(plan, j) {
            Some(u) => {
                lemma_prefix_stop_characterization(plan, j);
                assert(0 <= u < j && is_terminal_status(live_status(plan[u])));
                assert(!is_terminal_status(live_status(plan[u])));
                assert(false);
            }
            None => {}
        }
        assert(statuses[j] == live_status(plan[j]));
        assert(!is_terminal_status(live_status(plan[j])));
    };
    lemma_expected_prefix_index(plan, plan.len() as int, t);
    lemma_expected_prefix_len(plan, plan.len() as int);
    assert(statuses[t] == live_status(plan[t]));
    assert(terminal_spec(statuses[t]).is_some());
    assert(t < statuses.len());
    lemma_no_terminal_before(statuses, t);
    assert(no_terminal_before(statuses, t));
    assert(first_terminal_contract(statuses, Some(t)));
    assert forall|j: int| t < j < plan.len() implies statuses[j] == StepStatus::Bypassed by {
        lemma_prefix_stop_monotone(plan, t + 1, plan.len() as int);
        assert(first_terminal_of_prefix(plan, t + 1) == Some(t));
        lemma_stop_extends(plan, t, j);
        lemma_expected_prefix_index(plan, plan.len() as int, j);
        assert(statuses[j] == StepStatus::Bypassed);
    };
    assert forall|j: int| 0 <= j < t implies statuses[j] != StepStatus::Bypassed by {
        lemma_prefix_stop_characterization(plan, j);
        match first_terminal_of_prefix(plan, j) {
            Some(u) => {
                assert(0 <= u < j && is_terminal_status(live_status(plan[u])));
                assert(!is_terminal_status(live_status(plan[u])));
                assert(false);
            }
            None => {}
        }
        lemma_expected_prefix_index(plan, plan.len() as int, j);
        assert(statuses[j] == live_status(plan[j]));
    };
}

/// The `None` half of [`lemma_driver_first_terminal`].
pub proof fn lemma_driver_first_terminal_none(plan: Seq<StepKind>)
    requires
        first_terminal_of_plan(plan) == None,
    ensures
        first_terminal_contract(driver_statuses(plan), None),
{
    lemma_prefix_stop_characterization(plan, plan.len() as int);
    let statuses = driver_statuses(plan);
    assert forall|j: int| 0 <= j < plan.len() implies terminal_spec(statuses[j]).is_none() by {
        lemma_expected_prefix_index(plan, plan.len() as int, j);
        match first_terminal_of_prefix(plan, j) {
            Some(u) => {
                lemma_prefix_stop_characterization(plan, j);
                assert(0 <= u < j && is_terminal_status(live_status(plan[u])));
                assert(!is_terminal_status(live_status(plan[u])));
                assert(false);
            }
            None => {}
        }
        assert(statuses[j] == live_status(plan[j]));
        assert(!is_terminal_status(live_status(plan[j])));
    };
    lemma_expected_prefix_len(plan, plan.len() as int);
    lemma_no_terminal_before(statuses, plan.len() as int);
    assert(no_terminal_before(statuses, plan.len() as int));
    assert(first_terminal_contract(statuses, None));
}

}
