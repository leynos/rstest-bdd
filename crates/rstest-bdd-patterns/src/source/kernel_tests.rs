//! Unit tests for the pure admission kernel.

use super::{
    AdmissionExcess,
    ByteDomain,
    ReadEvent,
    ReaderState,
    admit_feature_len,
    checked_add,
    first_rejected_len,
    normalized_len,
    read_transition,
};

#[test]
fn checked_add_rejects_overflow() {
    assert_eq!(checked_add(1, 2), Some(3), "small sums stay representable");
    assert_eq!(
        checked_add(usize::MAX, 1),
        None,
        "adding one to usize::MAX must report overflow"
    );
    assert_eq!(
        checked_add(usize::MAX - 1, 1),
        Some(usize::MAX),
        "usize::MAX itself is representable"
    );
}

#[test]
fn first_rejected_len_saturates_at_the_maximum() {
    assert_eq!(
        first_rejected_len(3),
        4,
        "inclusive limit 3 first rejects 4"
    );
    assert_eq!(
        first_rejected_len(usize::MAX),
        usize::MAX,
        "the saturated limit cannot report a larger length"
    );
}

#[test]
fn normalized_len_adds_one_only_without_a_line_feed() {
    assert_eq!(
        normalized_len(0, true),
        Some(0),
        "a trailing LF adds nothing"
    );
    assert_eq!(
        normalized_len(0, false),
        Some(1),
        "an empty non-LF input normalizes to one byte"
    );
    assert_eq!(
        normalized_len(5, true),
        Some(5),
        "a trailing LF adds nothing"
    );
    assert_eq!(normalized_len(5, false), Some(6), "a missing LF adds one");
    assert_eq!(
        normalized_len(usize::MAX, false),
        None,
        "overflowing normalization is rejected rather than wrapped"
    );
}

#[test]
fn admit_feature_rejects_raw_before_normalized() {
    assert_eq!(
        admit_feature_len(11, true, 10, Some(usize::MAX)),
        Some(AdmissionExcess {
            len: 11,
            limit: 10,
            domain: ByteDomain::Raw,
        }),
        "raw excess is reported in the raw domain"
    );
    assert_eq!(
        admit_feature_len(10, false, 10, Some(11)),
        Some(AdmissionExcess {
            len: 11,
            limit: 11,
            domain: ByteDomain::Normalized,
        }),
        "normalized length at the exclusive ceiling is rejected"
    );
    assert_eq!(
        admit_feature_len(10, false, 10, Some(12)),
        None,
        "normalized length below the exclusive ceiling is admitted"
    );
    assert_eq!(
        admit_feature_len(10, true, 10, Some(11)),
        None,
        "a trailing LF keeps normalized length equal to raw length"
    );
    assert_eq!(
        admit_feature_len(usize::MAX, true, usize::MAX, Some(usize::MAX)),
        Some(AdmissionExcess {
            len: usize::MAX,
            limit: usize::MAX,
            domain: ByteDomain::Normalized,
        }),
        "simulated maximal counters reject the exclusive ceiling"
    );
}

#[test]
fn read_transitions_follow_read_contract() {
    assert_eq!(
        read_transition(0, ReadEvent::Zero, 4),
        ReaderState::Complete { raw_len: 0 },
        "EOF on empty input completes"
    );
    assert_eq!(
        read_transition(3, ReadEvent::Interrupted, 4),
        ReaderState::Reading { raw_len: 3 },
        "Interrupted leaves state unchanged"
    );
    assert_eq!(
        read_transition(4, ReadEvent::Positive { count: 1 }, 4),
        ReaderState::Rejected {
            len: 5,
            limit: 4,
            domain: ByteDomain::Raw,
        },
        "positive excess rejects with the first rejected raw length"
    );
    assert_eq!(
        read_transition(3, ReadEvent::Positive { count: 1 }, 4),
        ReaderState::Reading { raw_len: 4 },
        "exact-fit positive read is accepted before EOF"
    );
    assert_eq!(
        read_transition(0, ReadEvent::Failed, 4),
        ReaderState::IoFailed,
        "a non-interrupted reader error is preserved as IoFailed"
    );
    assert_eq!(
        read_transition(usize::MAX, ReadEvent::Positive { count: 1 }, usize::MAX),
        ReaderState::Rejected {
            len: usize::MAX,
            limit: usize::MAX,
            domain: ByteDomain::Raw,
        },
        "simulated maximal counters reject overflow instead of wrapping"
    );
    assert_eq!(
        read_transition(4, ReadEvent::Zero, 4),
        ReaderState::Complete { raw_len: 4 },
        "EOF completion enforces the raw limit; normalized checks follow decode"
    );
}

#[test]
fn reader_state_helpers_classify_each_variant() {
    let complete = ReaderState::Complete { raw_len: 2 };
    let reading = ReaderState::Reading { raw_len: 2 };
    let rejected = ReaderState::Rejected {
        len: 5,
        limit: 4,
        domain: ByteDomain::Raw,
    };
    let failed = ReaderState::IoFailed;
    assert!(complete.is_complete(), "Complete reports completion");
    assert!(
        !reading.is_complete() && !rejected.is_complete() && !failed.is_complete(),
        "only Complete reports completion"
    );
    assert_eq!(
        rejected.rejected_len(),
        Some(5),
        "Rejected exposes its first rejected length"
    );
    assert_eq!(
        reading.rejected_len(),
        None,
        "Reading has no rejected length"
    );
    assert_eq!(complete.rejected_len(), None, "Complete is not rejected");
    assert_eq!(
        failed.rejected_len(),
        None,
        "IoFailed has no rejected length"
    );
}

#[test]
fn byte_domain_renders_its_spelling() {
    assert_eq!(ByteDomain::Raw.to_string(), "raw", "raw domain spelling");
    assert_eq!(
        ByteDomain::Normalized.to_string(),
        "normalized",
        "normalized domain spelling"
    );
}
