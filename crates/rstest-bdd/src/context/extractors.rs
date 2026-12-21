//! Typed views of the harness-provided context (roadmap 12.2.1).
//!
//! A step that wants the object the scenario's harness adapter supplies used to
//! spell the reserved fixture key by hand, name a parameter after it, or
//! annotate a reference with `#[harness_context]`. [`Harness`] and
//! [`HarnessMut`] make the request part of the parameter type instead:
//!
//! ```
//! use rstest_bdd::{Harness, HarnessMut};
//!
//! fn read(cx: Harness<'_, u32>) -> u32 { *cx }
//! fn bump(mut cx: HarnessMut<'_, u32>) { *cx += 1; }
//!
//! let mut context = 41;
//! assert_eq!(
//!     read(Harness::new(&context)),
//!     41,
//!     "a shared view should read the context"
//! );
//! bump(HarnessMut::new(&mut context));
//! assert_eq!(context, 42, "the mutable view should write the context");
//! ```
//!
//! Both types view the harness *context* — the value the adapter hands to the
//! scenario, not the adapter itself. They are thin wrappers over one reference,
//! so the generated step wrapper owns the ADR-0012 borrow guard exactly as it
//! does for a `&T` or `&mut T` parameter, and a step that takes [`Harness`] can
//! be called directly from a unit test with [`Harness::new`].
//!
//! The types keep `?Sized` so a unit test can view a trait object. The step
//! macros support only sized contexts that satisfy `Any`, because the context
//! is stored as `Box<dyn Any>`; the users' guide documents that boundary.
//!
//! # Generated code
//!
//! Recognized step parameters are constructed through the sealed
//! [`HarnessView`](__macro_support::HarnessView) trait, never by calling
//! [`Harness::new`] from generated code. A parameter whose written type looks
//! like an extractor but is a different `Harness` type therefore fails to
//! compile with a diagnostic that names the `#[from(..)]` opt-out.

use std::{
    fmt,
    ops::{Deref, DerefMut},
};

/// Shared view of the context supplied by the scenario's harness adapter.
///
/// `Harness<T>` dereferences to the shared `T` the adapter supplied. It is
/// `Copy`, so a step may read the context through several parameters and still
/// be lint-clean under `clippy::pedantic`.
///
/// # Examples
///
/// ```
/// use rstest_bdd::Harness;
///
/// let context = String::from("ready");
/// let view = Harness::new(&context);
/// assert_eq!(
///     view.as_str(),
///     "ready",
///     "the view should dereference to the context"
/// );
/// ```
pub struct Harness<'a, T: ?Sized>(&'a T);

impl<'a, T: ?Sized> Harness<'a, T> {
    /// View `context` through a shared reference.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::Harness;
    ///
    /// let context = 7_u32;
    /// assert_eq!(
    ///     *Harness::new(&context),
    ///     7,
    ///     "the constructor should view the passed reference"
    /// );
    /// ```
    #[must_use]
    pub const fn new(context: &'a T) -> Self { Self(context) }
}

// A manual `Clone` keeps the view usable when the context is not `Clone`;
// deriving would add a `T: Clone` bound the copy semantics do not need.
impl<T: ?Sized> Clone for Harness<'_, T> {
    fn clone(&self) -> Self { *self }
}

impl<T: ?Sized> Copy for Harness<'_, T> {}

impl<T: ?Sized> Deref for Harness<'_, T> {
    type Target = T;

    fn deref(&self) -> &T { self.0 }
}

impl<T: ?Sized> AsRef<T> for Harness<'_, T> {
    fn as_ref(&self) -> &T { self.0 }
}

impl<T: fmt::Debug + ?Sized> fmt::Debug for Harness<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Harness").field(&self.0).finish()
    }
}

/// Exclusive view of the context supplied by the scenario's harness adapter.
///
/// `HarnessMut<T>` dereferences mutably to the `T` the adapter supplied. The
/// generated wrapper holds the context's mutable borrow guard for the whole
/// step, so an exclusive view cannot be combined with another harness-context
/// borrow; the macros reject that combination at compile time.
///
/// # Examples
///
/// ```
/// use rstest_bdd::HarnessMut;
///
/// let mut context = 1_u32;
/// {
///     let mut view = HarnessMut::new(&mut context);
///     *view += 1;
/// }
/// assert_eq!(context, 2, "the view should write through to the context");
/// ```
pub struct HarnessMut<'a, T: ?Sized>(&'a mut T);

impl<'a, T: ?Sized> HarnessMut<'a, T> {
    /// View `context` through an exclusive reference.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::HarnessMut;
    ///
    /// let mut context = 1_u32;
    /// *HarnessMut::new(&mut context) = 9;
    /// assert_eq!(
    ///     context, 9,
    ///     "assignment through the view should reach the context"
    /// );
    /// ```
    #[must_use]
    pub const fn new(context: &'a mut T) -> Self { Self(context) }
}

impl<T: ?Sized> Deref for HarnessMut<'_, T> {
    type Target = T;

    fn deref(&self) -> &T { self.0 }
}

impl<T: ?Sized> DerefMut for HarnessMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T { self.0 }
}

impl<T: ?Sized> AsRef<T> for HarnessMut<'_, T> {
    fn as_ref(&self) -> &T { self.0 }
}

impl<T: ?Sized> AsMut<T> for HarnessMut<'_, T> {
    fn as_mut(&mut self) -> &mut T { self.0 }
}

impl<T: fmt::Debug + ?Sized> fmt::Debug for HarnessMut<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("HarnessMut").field(&self.0).finish()
    }
}

pub mod __macro_support {
    //! Support items called only by macro-generated step wrappers.
    //!
    //! Sealed construction seam for generated extractor parameters. The macro
    //! cannot call [`Harness::new`](super::Harness::new) directly: a parameter
    //! whose written type merely looks like an extractor would then compile as
    //! long as a constructor of that name existed. Routing through a sealed
    //! trait makes a foreign `Harness<T>` fail with a targeted diagnostic
    //! instead.

    #![doc(hidden)]

    mod sealed {
        //! Prevents downstream implementations of the construction seam.

        /// Marks the two extractor views as the only implementors.
        pub trait Sealed {}

        impl<T: ?Sized> Sealed for super::super::Harness<'_, T> {}

        impl<T: ?Sized> Sealed for super::super::HarnessMut<'_, T> {}
    }

    /// Constructs a recognized extractor from the borrowed harness context.
    ///
    /// Macro-generated code calls this for every parameter with an extractor
    /// type. The trait is sealed: only [`Harness`](super::Harness) and
    /// [`HarnessMut`](super::HarnessMut) implement it.
    #[diagnostic::on_unimplemented(
        message = "`{Self}` is not an rstest-bdd harness extractor",
        note = "parameters typed `Harness<T>` or `HarnessMut<T>` request the harness \
                context; to inject an ordinary fixture of this type, add \
                `#[from(fixture_name)]`"
    )]
    pub trait HarnessView: Sized + sealed::Sealed {
        /// The reference the view wraps: `&'a T` or `&'a mut T`.
        type Borrow;

        /// Wrap an already-borrowed harness context.
        fn from_borrow(borrow: Self::Borrow) -> Self;
    }

    impl<'a, T: ?Sized> HarnessView for super::Harness<'a, T> {
        type Borrow = &'a T;

        fn from_borrow(borrow: Self::Borrow) -> Self { super::Harness::new(borrow) }
    }

    impl<'a, T: ?Sized> HarnessView for super::HarnessMut<'a, T> {
        type Borrow = &'a mut T;

        fn from_borrow(borrow: Self::Borrow) -> Self { super::HarnessMut::new(borrow) }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour of the two views and the sealed construction seam.

    use std::fmt::Debug;

    use super::{__macro_support::HarnessView, Harness, HarnessMut};

    #[test]
    fn harness_view_reads_the_same_object() {
        let context = 7_u32;
        let view = Harness::new(&context);

        assert!(
            std::ptr::eq(std::ptr::from_ref(&*view), std::ptr::from_ref(&context)),
            "Harness should view the same object the adapter supplied"
        );
        assert_eq!(*view, 7, "the view should read the context value");
    }

    #[test]
    fn harness_mut_writes_are_visible_after_the_view_ends() {
        let mut context = 1_u32;
        {
            let mut view = HarnessMut::new(&mut context);
            *view += 1;
        }

        assert_eq!(
            context, 2,
            "a write through HarnessMut should reach the context"
        );
    }

    #[test]
    #[expect(
        clippy::clone_on_copy,
        reason = "the test exercises the manual Clone impl that copies without `T: Clone`"
    )]
    fn harness_is_copy_and_clone_without_requiring_clone_on_the_context() {
        struct NotClone(u32);

        let context = NotClone(3);
        let first = Harness::new(&context);
        let second = first;
        let third = first.clone();

        assert_eq!((*second).0, 3, "the copied view should read the context");
        assert_eq!((*third).0, 3, "the cloned view should read the context");
    }

    #[test]
    fn views_are_debug_when_the_context_is_debug() {
        let context = 11_u32;
        let shared = Harness::new(&context);
        let mut owned = 12_u32;
        let exclusive = HarnessMut::new(&mut owned);

        assert_eq!(
            format!("{shared:?}"),
            "Harness(11)",
            "the shared view should render its context"
        );
        assert_eq!(
            format!("{exclusive:?}"),
            "HarnessMut(12)",
            "the exclusive view should render its context"
        );
    }

    #[test]
    fn harness_view_reaches_a_trait_object() {
        let boxed: Box<dyn Debug> = Box::new(5_u32);
        let view = Harness::new(&*boxed);

        assert_eq!(
            format!("{view:?}"),
            "Harness(5)",
            "the view should render an unsized context"
        );
    }

    #[test]
    fn sealed_trait_constructs_both_views() {
        let context = 21_u32;
        let shared = <Harness<'_, u32> as HarnessView>::from_borrow(&context);

        let mut owned = 22_u32;
        let mut exclusive = <HarnessMut<'_, u32> as HarnessView>::from_borrow(&mut owned);

        assert_eq!(*shared, 21, "the shared view should read the context");
        *exclusive += 1;
        assert_eq!(owned, 23, "the exclusive write should reach the context");
    }
}
