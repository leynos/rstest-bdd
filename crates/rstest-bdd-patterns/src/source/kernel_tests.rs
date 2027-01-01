//! Unit tests for the pure admission kernel.

use rstest::rstest;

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

#[rstest]
#[case::empty_with_trailing_lf_flag(
    0,
    true,
    Some(1),
    "empty text gains one LF even if the flag claims LF"
)]
#[case::empty_without_lf(0, false, Some(1), "an empty non-LF input normalizes to one byte")]
#[case::trailing_lf(5, true, Some(5), "a trailing LF adds nothing")]
#[case::missing_lf(5, false, Some(6), "a missing LF adds one")]
#[case::overflow(
    usize::MAX,
    false,
    None,
    "overflowing normalization is rejected rather than wrapped"
)]
fn normalized_len_adds_one_for_empty_or_missing_line_feed(
    #[case] raw_len: usize,
    #[case] ends_with_lf: bool,
    #[case] expected: Option<usize>,
    #[case] message: &str,
) {
    assert_eq!(normalized_len(raw_len, ends_with_lf), expected, "{message}");
}

/// One `admit_feature_len` table row.
#[derive(Clone, Copy, Debug)]
struct AdmitCase {
    /// Raw length argument.
    raw_len: usize,
    /// Whether the raw source ends in a line feed.
    ends_with_lf: bool,
    /// Inclusive raw limit.
    raw_limit: usize,
    /// Optional exclusive normalized ceiling.
    ceiling: Option<usize>,
    /// Expected admission result.
    expected: Option<AdmissionExcess>,
    /// Diagnostic message naming the behaviour under test.
    message: &'static str,
}

#[rstest]
#[case::raw_excess(
    AdmitCase { raw_len: 11, ends_with_lf: true, raw_limit: 10, ceiling: Some(usize::MAX),
        expected: Some(AdmissionExcess { len: 11, limit: 10, domain: ByteDomain::Raw }),
        message: "raw excess is reported in the raw domain" }
)]
#[case::normalized_ceiling(
    AdmitCase { raw_len: 10, ends_with_lf: false, raw_limit: 10, ceiling: Some(11),
        expected: Some(AdmissionExcess { len: 11, limit: 11, domain: ByteDomain::Normalized }),
        message: "normalized length at the exclusive ceiling is rejected" }
)]
#[case::normalized_admitted(
    AdmitCase { raw_len: 10, ends_with_lf: false, raw_limit: 10, ceiling: Some(12),
        expected: None, message: "length below the ceiling is admitted" }
)]
#[case::trailing_lf_admitted(
    AdmitCase { raw_len: 10, ends_with_lf: true, raw_limit: 10, ceiling: Some(11),
        expected: None, message: "a trailing LF keeps normalized length equal to raw length" }
)]
#[case::maximal_ceiling(
    AdmitCase { raw_len: usize::MAX, ends_with_lf: true, raw_limit: usize::MAX,
        ceiling: Some(usize::MAX),
        expected: Some(AdmissionExcess { len: usize::MAX, limit: usize::MAX,
            domain: ByteDomain::Normalized }),
        message: "simulated maximal counters reject the exclusive ceiling" }
)]
fn admit_feature_rejects_raw_before_normalized(#[case] case: AdmitCase) {
    assert_eq!(
        admit_feature_len(
            case.raw_len,
            case.ends_with_lf,
            case.raw_limit,
            case.ceiling
        ),
        case.expected,
        "{}",
        case.message
    );
}

/// One `read_transition` table row.
#[derive(Clone, Copy, Debug)]
struct TransitionCase {
    /// Accepted raw byte count before the event.
    raw_len: usize,
    /// Observed read outcome.
    event: ReadEvent,
    /// Inclusive raw limit.
    raw_limit: usize,
    /// Expected reader state.
    expected: ReaderState,
    /// Diagnostic message naming the behaviour under test.
    message: &'static str,
}

#[rstest]
#[case::eof_empty(
    TransitionCase { raw_len: 0, event: ReadEvent::Zero, raw_limit: 4,
        expected: ReaderState::Complete { raw_len: 0 },
        message: "EOF on empty input completes" }
)]
#[case::interrupted(
    TransitionCase { raw_len: 3, event: ReadEvent::Interrupted, raw_limit: 4,
        expected: ReaderState::Reading { raw_len: 3 },
        message: "Interrupted leaves state unchanged" }
)]
#[case::positive_excess(
    TransitionCase { raw_len: 4, event: ReadEvent::Positive { count: 1 }, raw_limit: 4,
        expected: ReaderState::Rejected { len: 5, limit: 4, domain: ByteDomain::Raw },
        message: "positive excess rejects with the first rejected raw length" }
)]
#[case::exact_fit_positive(
    TransitionCase { raw_len: 3, event: ReadEvent::Positive { count: 1 }, raw_limit: 4,
        expected: ReaderState::Reading { raw_len: 4 },
        message: "exact-fit positive read is accepted before EOF" }
)]
#[case::io_failed(
    TransitionCase { raw_len: 0, event: ReadEvent::Failed, raw_limit: 4,
        expected: ReaderState::IoFailed,
        message: "a non-interrupted reader error is preserved as IoFailed" }
)]
#[case::overflow(
    TransitionCase { raw_len: usize::MAX, event: ReadEvent::Positive { count: 1 },
        raw_limit: usize::MAX,
        expected: ReaderState::Rejected { len: usize::MAX, limit: usize::MAX,
            domain: ByteDomain::Raw },
        message: "simulated maximal counters reject overflow instead of wrapping" }
)]
#[case::eof_at_limit(
    TransitionCase { raw_len: 4, event: ReadEvent::Zero, raw_limit: 4,
        expected: ReaderState::Complete { raw_len: 4 },
        message: "EOF completion enforces the raw limit; normalized checks follow decode" }
)]
fn read_transitions_follow_read_contract(#[case] case: TransitionCase) {
    assert_eq!(
        read_transition(case.raw_len, case.event, case.raw_limit),
        case.expected,
        "{}",
        case.message
    );
}

#[rstest]
#[case::complete(ReaderState::Complete { raw_len: 2 }, true)]
#[case::reading(ReaderState::Reading { raw_len: 2 }, false)]
#[case::rejected(
    ReaderState::Rejected {
        len: 5,
        limit: 4,
        domain: ByteDomain::Raw,
    },
    false
)]
#[case::io_failed(ReaderState::IoFailed, false)]
fn reader_state_completion_reports_only_complete(
    #[case] state: ReaderState,
    #[case] expected: bool,
) {
    assert_eq!(
        state.is_complete(),
        expected,
        "only Complete reports completion"
    );
}

#[rstest]
#[case::complete(ReaderState::Complete { raw_len: 2 }, None)]
#[case::reading(ReaderState::Reading { raw_len: 2 }, None)]
#[case::rejected(
    ReaderState::Rejected {
        len: 5,
        limit: 4,
        domain: ByteDomain::Raw,
    },
    Some(5)
)]
#[case::io_failed(ReaderState::IoFailed, None)]
fn reader_state_rejected_len_exposes_only_rejections(
    #[case] state: ReaderState,
    #[case] expected: Option<usize>,
) {
    assert_eq!(
        state.rejected_len(),
        expected,
        "only Rejected exposes its first rejected length"
    );
}

#[rstest]
#[case::raw(ByteDomain::Raw, "raw")]
#[case::normalized(ByteDomain::Normalized, "normalized")]
fn byte_domain_renders_its_spelling(#[case] domain: ByteDomain, #[case] expected: &str) {
    assert_eq!(domain.to_string(), expected, "domain spelling");
}
