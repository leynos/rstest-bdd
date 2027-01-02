//! Test-only counting global allocator for isolated allocation measurements.
//!
//! Measuring heap allocation count and bytes requires a `GlobalAlloc`
//! wrapper, which the workspace normally denies as `unsafe_code`. This
//! module is compiled only for library unit tests and keeps the wrapper
//! inert unless a measurement scope enables it. The parent test spawns a
//! fresh child of the test binary that runs a single helper, so no sibling
//! test allocates while the counters are active.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// Whether allocations are currently being counted.
static ENABLED: AtomicBool = AtomicBool::new(false);
/// Number of allocation events observed while enabled.
static ALLOCATION_COUNT: AtomicUsize = AtomicUsize::new(0);
/// Cumulative requested bytes of those allocation events.
static BYTES: AtomicUsize = AtomicUsize::new(0);

/// A global allocator that forwards to `System` and counts events when
/// enabled.
pub(crate) struct CountingAllocator;

impl CountingAllocator {
    /// Record one successful allocation event of `bytes` bytes.
    fn record(bytes: usize) {
        if ENABLED.load(Ordering::Relaxed) {
            ALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(bytes, Ordering::Relaxed);
        }
    }
}

// SAFETY: every method forwards the allocation request to `System`; the
// counters only observe successful calls and never alter the returned
// pointer or deallocation behaviour. The `unsafe_code` expectation is the
// single required exception for a test-only global allocator, and the
// wrapper is inert outside a measurement scope.
#[expect(
    unsafe_code,
    reason = "test-only counting global allocator in an isolated measurement child; forwards to System and records counters"
)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller guarantees `layout` is valid for allocation; we
        // forward it unchanged to `System.alloc`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            Self::record(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller guarantees `ptr` was allocated with `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller guarantees `layout` is valid for allocation; we
        // forward it unchanged to `System.alloc_zeroed`.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            Self::record(layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller guarantees `ptr` was allocated with `layout` and
        // that `new_size` is valid for the allocation.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            Self::record(new_size);
        }
        new_ptr
    }
}

/// Allocation counts recorded around one measured closure.
#[derive(Debug, Clone, Copy)]
pub(super) struct AllocationTotals {
    /// Number of allocation events observed.
    pub(super) count: usize,
    /// Cumulative requested bytes of those events.
    pub(super) bytes: usize,
}

/// Run `work` with allocation counting enabled and return its result with the
/// observed totals.
///
/// Counting is turned off on return, including on panic through the guard.
pub(super) fn measure_allocations<T>(work: impl FnOnce() -> T) -> (T, AllocationTotals) {
    struct ResetGuard;

    impl Drop for ResetGuard {
        fn drop(&mut self) { ENABLED.store(false, Ordering::Relaxed); }
    }

    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    ENABLED.store(true, Ordering::Relaxed);
    let guard = ResetGuard;
    let result = work();
    ENABLED.store(false, Ordering::Relaxed);
    std::mem::forget(guard);
    let totals = AllocationTotals {
        count: ALLOCATION_COUNT.load(Ordering::Relaxed),
        bytes: BYTES.load(Ordering::Relaxed),
    };
    (result, totals)
}
