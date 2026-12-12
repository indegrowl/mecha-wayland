//! Modules: units that extend the app by installing into it.

use crate::App;

/// A unit that extends the [`App`] by installing into it: resources,
/// systems, the runner.
///
/// [`App::add_module`] calls `install` at once, so a module sees what the
/// modules added before it put in place. Settings travel in the module's
/// fields and are gone once installed.
///
/// Each module type installs at most once per app: a second
/// `add_module` of the same type panics, also from inside an `install`.
/// (Kernel part 10 moves this check to the declaration's name.)
///
/// ```
/// use kernel::{App, Module, Resource};
///
/// #[derive(Resource)]
/// struct Volume(u8);
///
/// struct Audio { volume: u8 }
/// impl Module for Audio {
///     fn install(self, app: &mut App) {
///         app.insert_resource(Volume(self.volume));
///     }
/// }
///
/// let mut app = App::new();
/// app.add_module(Audio { volume: 7 });
/// assert_eq!(app.resource::<Volume>().0, 7);
/// ```
pub trait Module: 'static {
    /// Install into `app`. Called once, by [`App::add_module`], at the
    /// moment the module is added.
    fn install(self, app: &mut App);
}
