//! Which path the macros write to reach the kernel.

use proc_macro_crate::FoundCrate;
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::quote;

/// The kernel's path, from proc-macro-crate's lookups of `kernel` and
/// `mecha-wayland` in the user crate's `Cargo.toml`.
///
/// A direct `kernel` dependency wins (under its own name if renamed); the
/// kernel itself, its integration tests and its doc tests get `::kernel`,
/// which the kernel's `extern crate self as kernel;` makes resolve. Else the
/// facade's hidden re-export. No override and no third-crate re-export.
///
/// `user` names the macro in the error, as its user writes it.
pub(crate) fn resolve(
    user: &str,
    kernel: Option<FoundCrate>,
    facade: Option<FoundCrate>,
) -> Result<TokenStream2, String> {
    match (kernel, facade) {
        (Some(FoundCrate::Itself), _) => Ok(quote!(::kernel)),
        (Some(FoundCrate::Name(name)), _) => {
            let name = Ident::new(&name, Span::call_site());
            Ok(quote!(::#name))
        }
        (None, Some(FoundCrate::Name(name))) => {
            let name = Ident::new(&name, Span::call_site());
            Ok(quote!(::#name::__kernel))
        }
        // The facade itself depends on `kernel`, so it never gets here.
        (None, Some(FoundCrate::Itself) | None) => Err(format!(
            "{user} needs a direct dependency on `kernel` or `mecha-wayland`"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> Option<FoundCrate> {
        Some(FoundCrate::Name(n.to_owned()))
    }

    #[test]
    fn direct_kernel_wins_over_the_facade() {
        let path = resolve("#[derive(Resource)]", name("kernel"), name("mecha_wayland")).unwrap();
        assert_eq!(path.to_string(), ":: kernel");
    }

    #[test]
    fn a_renamed_kernel_uses_its_name() {
        let path = resolve("#[derive(Resource)]", name("core_kernel"), None).unwrap();
        assert_eq!(path.to_string(), ":: core_kernel");
    }

    #[test]
    fn itself_is_the_kernel_path() {
        let path = resolve("#[derive(Resource)]", Some(FoundCrate::Itself), None).unwrap();
        assert_eq!(path.to_string(), ":: kernel");
    }

    #[test]
    fn the_facade_goes_through_its_hidden_reexport() {
        let path = resolve("#[derive(Resource)]", None, name("mecha_wayland")).unwrap();
        assert_eq!(path.to_string(), ":: mecha_wayland :: __kernel");
    }

    #[test]
    fn neither_is_an_error_naming_the_macro() {
        let err = resolve("#[derive(Event)]", None, None).unwrap_err();
        assert_eq!(
            err,
            "#[derive(Event)] needs a direct dependency on `kernel` or `mecha-wayland`"
        );
        let err = resolve("#[call]", None, None).unwrap_err();
        assert_eq!(
            err,
            "#[call] needs a direct dependency on `kernel` or `mecha-wayland`"
        );
    }
}
