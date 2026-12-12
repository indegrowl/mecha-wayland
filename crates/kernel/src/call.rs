//! Calls: functions a plugin can replace.
//!
//! A call is not a kernel mechanism. `#[call]` turns a function into a
//! dispatcher over a resource holding its replacement, and gives it a
//! [`Call`] type that names that resource to [`App::replace`] and
//! [`App::current`]. Replacing a call is inserting a resource.

use crate::{App, Resource};

/// Makes a free function replaceable. Its callers keep calling it as it
/// is; [`App::replace`] swaps what it runs, for all of them.
///
/// ```
/// use kernel::{App, call};
///
/// /// The backlight level for `lux`.
/// #[call]
/// pub fn curve(_app: &mut App, lux: f32) -> u8 {
///     (lux / 4.0) as u8
/// }
///
/// let mut app = App::new();
/// assert_eq!(curve(&mut app, 100.0), 25);
///
/// app.replace::<curve::Call>().with(|_app, lux| (lux / 2.0) as u8);
/// assert_eq!(curve(&mut app, 100.0), 50);
///
/// // Chain: wrap what is there now, the replacement or the built-in.
/// let prev = app.current::<curve::Call>();
/// app.replace::<curve::Call>()
///     .with(move |app, lux| prev.call(app, lux).max(10));
/// assert_eq!(curve(&mut app, 4.0), 10);
/// ```
///
/// The function's body is the built-in, which runs until the call is
/// replaced. Beside the function, `#[call]` writes a module of the same
/// name holding `Call`, the call's name for `replace` and `current`, and
/// `Replace`, what `replace` returns. Both take the function's visibility.
/// A module of that name already there does not compile.
///
/// The first parameter is `&mut App`; a replacement gets the whole app
/// too. The others are owned or shared references, and the result is
/// owned, so that a WASM plugin can replace any call. These don't compile:
///
/// A `&mut` parameter after the first (a replacement can't write back
/// through a reference):
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// fn bump(_app: &mut App, count: &mut u32) {
///     *count += 1;
/// }
/// ```
///
/// A borrowed result (a reply can't borrow host memory):
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// fn title(_app: &mut App) -> &str {
///     "untitled"
/// }
/// ```
///
/// A parameter or result that can't be shared with plugins ("`bool` can't
/// be shared with plugins"): every call is registered with its schema, so
/// a plugin can provide it.
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// fn dim(_app: &mut App, on: bool) {}
/// ```
///
/// A tuple parameter, `()` included ("tuples can't be shared with plugins:
/// use a #[derive(Data)] struct"); `()` is only a result:
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// fn odd(_app: &mut App, _unit: ()) {}
/// ```
///
/// A generic function (a replacement has one signature):
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// fn show<T: std::fmt::Debug>(_app: &mut App, value: T) -> String {
///     format!("{value:?}")
/// }
/// ```
///
/// An `async` function:
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// #[call]
/// async fn fetch(_app: &mut App) -> u32 {
///     1
/// }
/// ```
///
/// A method:
///
/// ```compile_fail
/// use kernel::{App, call};
///
/// struct Lamp;
///
/// impl Lamp {
///     #[call]
///     fn level(&self, _app: &mut App) -> u8 {
///         1
///     }
/// }
/// ```
///
/// And a `replace` left without its `with` replaces nothing, which
/// `unused_must_use` reports:
///
/// ```compile_fail
/// #![deny(unused_must_use)]
/// use kernel::{App, call};
///
/// #[call]
/// fn x(_app: &mut App) {}
///
/// fn main() {
///     let mut app = App::new();
///     app.replace::<x::Call>();
/// }
/// ```
pub use kernel_derive::call;

/// A replaceable function's name, for [`App::replace`] and
/// [`App::current`]: the `Call` in the module [`#[call]`](call) writes
/// beside the function.
pub trait Call: 'static {
    /// The resource that holds the call's function. Inserted by the first
    /// replacement: an unreplaced call has none.
    #[doc(hidden)]
    type Handle: Resource + Clone;

    /// What [`App::replace`] returns: its `with` takes the replacement,
    /// with the call's own signature.
    type Replace<'a>;

    #[doc(hidden)]
    fn __replace(app: &mut App) -> Self::Replace<'_>;

    /// The function as written, in a handle.
    #[doc(hidden)]
    fn __builtin() -> Self::Handle;
}

impl App {
    /// Start replacing the call `C`: `.with(f)` on the result makes `f`
    /// what every caller of the function runs from now on. Nothing is
    /// replaced until then.
    ///
    /// `f` takes the function's parameters, the `&mut App` first. To keep
    /// what it replaces, take [`App::current`] before and call it from
    /// `f`.
    pub fn replace<C: Call>(&mut self) -> C::Replace<'_> {
        C::__replace(self)
    }

    /// What the call `C` runs now: its latest replacement, or the built-in
    /// if it has none. The result's `call` method takes the function's
    /// parameters. It keeps running what it was taken as, whatever
    /// replaces the call later.
    pub fn current<C: Call>(&self) -> C::Handle {
        call_handle(self).unwrap_or_else(C::__builtin)
    }
}

/// The replacement held in the handle resource `H`, if the call has one:
/// what the function `#[call]` writes asks before running the built-in.
/// A clone, so that the replacement may itself replace the call.
pub fn call_handle<H: Resource + Clone>(app: &App) -> Option<H> {
    app.resources().try_get::<H>().cloned()
}

/// Make `handle` what its call runs: what `Replace::with` does.
pub fn set_call<H: Resource>(app: &mut App, handle: H) {
    app.insert_resource(handle);
}
