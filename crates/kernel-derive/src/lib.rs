//! `#[derive(Resource)]` for the mecha-wayland kernel.

mod path;

use proc_macro::TokenStream;
use proc_macro_crate::crate_name;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

/// Makes a type a kernel resource: writes the hidden `__slot` method that
/// numbers the type. The only way to implement `Resource`.
///
/// A generic type must be marked `#[native]`: one name for many types
/// can't be exported. `#[native]` on a plain type is accepted.
#[proc_macro_derive(Resource, attributes(native))]
pub fn derive_resource(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let kernel = match path::resolve(crate_name("kernel").ok(), crate_name("mecha-wayland").ok()) {
        Ok(path) => path,
        Err(message) => {
            return syn::Error::new_spanned(&input.ident, message)
                .to_compile_error()
                .into();
        }
    };

    let native = input.attrs.iter().any(|a| a.path().is_ident("native"));
    let generic = !input.generics.params.is_empty();
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let body = if !generic {
        quote! {
            static SLOT: #kernel::__private::SlotCell = #kernel::__private::SlotCell::new();
            SLOT.get()
        }
    } else if native {
        quote! { #kernel::__private::generic_slot::<Self>() }
    } else {
        return syn::Error::new_spanned(
            &input.generics,
            "a generic resource can't be exported (one name for many types): mark it #[native]",
        )
        .to_compile_error()
        .into();
    };

    quote! {
        impl #impl_generics #kernel::Resource for #name #ty_generics #where_clause {
            fn __slot() -> u32 {
                #body
            }
        }
    }
    .into()
}
