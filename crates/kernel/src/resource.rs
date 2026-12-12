//! Resources: the program's data, one value per type.

/// A value the [`App`](crate::App) holds one of per type.
///
/// Only `#[derive(Resource)]` implements it: the derive writes a hidden
/// method that gives the type its slot in the app's tables.
///
/// ```
/// use kernel::Resource;
///
/// #[derive(Resource)]
/// struct Counter(u32);
///
/// #[derive(Resource)]
/// #[native]
/// struct Cache<T: 'static>(Vec<T>);
/// ```
///
/// A hand-written impl does not compile:
///
/// ```compile_fail,E0046
/// struct Counter(u32);
/// impl kernel::Resource for Counter {}
/// ```
///
/// Nor does a generic resource without `#[native]` (one name for many types
/// can't be exported):
///
/// ```compile_fail
/// use kernel::Resource;
///
/// #[derive(Resource)]
/// struct Cache<T: 'static>(Vec<T>);
/// ```
pub trait Resource: 'static {
    #[doc(hidden)]
    fn __slot() -> u32;
}
