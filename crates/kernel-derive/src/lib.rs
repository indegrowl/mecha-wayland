//! `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(Data)]` and
//! `#[call]` for the mecha-wayland kernel.

mod call;
mod data;
mod path;

use proc_macro::TokenStream;
use proc_macro_crate::crate_name;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{DeriveInput, Ident, Visibility, parse_macro_input};

/// Makes a type a kernel resource: writes the hidden `__slot` method that
/// numbers the type. The only way to implement `Resource`.
///
/// A generic type must be marked `#[native]`: one name for many types
/// can't be exported. `#[native]` on a plain type is accepted.
///
/// A `pub` type that is not `#[native]` is shared with plugins: it also
/// gets the `Data` impl `#[derive(Data)]` writes, with its checks
/// (`#[repr(C)]` and no padding when every field is plain).
#[proc_macro_derive(Resource, attributes(native))]
pub fn derive_resource(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    derive(
        &input,
        &Kind {
            name: "Resource",
            cell: "SlotCell",
            generic_fn: "generic_slot",
            generic_error: "a generic resource can't be exported (one name for many types): mark it #[native]",
            shared: |kernel, input| data::schema_impl(kernel, input, true),
            entries: resource_entries,
        },
        |_, slot| {
            quote! {
                fn __slot() -> u32 {
                    #slot
                }
            }
        },
    )
}

/// Makes a type a kernel event: writes the hidden `__route` method that
/// numbers the type among events. The only way to implement `Event`.
///
/// A generic type must be marked `#[native]`, as for `Resource`. A `pub`
/// type that is not `#[native]` gets its schema through a hidden trait, not
/// `Data`: its fields are checked as for `Resource`, without the
/// `#[repr(C)]` and padding checks, since events are copied. So an event
/// can't be a field of another shared type: use a `#[derive(Data)]` struct.
#[proc_macro_derive(Event, attributes(native))]
pub fn derive_event(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    derive(
        &input,
        &Kind {
            name: "Event",
            cell: "EventSlotCell",
            generic_fn: "generic_event_slot",
            generic_error: "a generic event can't be exported (one name for many types): mark it #[native]",
            shared: data::event_schema_impl,
            entries: event_entries,
        },
        |kernel, slot| {
            quote! {
                fn __route() -> #kernel::__private::Route {
                    #kernel::__private::Route::Event(#slot)
                }
            }
        },
    )
}

/// Makes a type shareable with plugins: writes `impl Data` with the type's
/// schema. On structs (named, tuple or unit fields) and field-less enums,
/// whose variants are identified by index in declaration order (explicit
/// discriminants are not in the hash); never generic. A struct whose fields are all plain must be `#[repr(C)]`
/// with no padding, whatever its visibility.
// Follows the `kernel::Data` trait's docs on that page.
#[proc_macro_derive(Data)]
pub fn derive_data(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let kernel = match path::resolve(
        "#[derive(Data)]",
        crate_name("kernel").ok(),
        crate_name("mecha-wayland").ok(),
    ) {
        Ok(path) => path,
        Err(message) => {
            return syn::Error::new_spanned(&input.ident, message)
                .to_compile_error()
                .into();
        }
    };
    data::schema_impl(&kernel, &input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// In full, `#[call]` goes on a free function whose first parameter is
/// `&mut App`, whose other parameters are plain names with owned or `&T`
/// types, and whose result is owned. It refuses, each with its own error:
/// a method; a generic (or `impl Trait`), `async`, `const`, `unsafe` or
/// `extern` function; a parameter that is a pattern; `&mut` or a tuple
/// (`()` included) at any depth of a later parameter; and a reference, a
/// lifetime or a tuple at any depth of the result, but for a whole result
/// of `()`.
// Follows the `kernel::call` re-export's docs on that page, which say
// what a call is and show one.
#[proc_macro_attribute]
pub fn call(args: TokenStream, item: TokenStream) -> TokenStream {
    let kernel = match path::resolve(
        "#[call]",
        crate_name("kernel").ok(),
        crate_name("mecha-wayland").ok(),
    ) {
        Ok(path) => path,
        Err(message) => {
            return syn::Error::new(proc_macro2::Span::call_site(), message)
                .to_compile_error()
                .into();
        }
    };
    call::expand(&kernel, args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// What a slot-numbered trait's derive differs in.
struct Kind {
    /// The trait, under `kernel`.
    name: &'static str,
    /// The `__private` cell a plain type's `static` is.
    cell: &'static str,
    /// The `__private` function a generic type's slot comes from.
    generic_fn: &'static str,
    /// The error on a generic type without `#[native]`.
    generic_error: &'static str,
    /// The schema impl of a shared (`pub`, not `#[native]`) type: `Data`
    /// for a resource, the hidden `EventSchema` for an event.
    shared: fn(&TokenStream2, &DeriveInput) -> syn::Result<TokenStream2>,
    /// The registry entries of a shared type.
    entries: fn(&TokenStream2, &Ident) -> TokenStream2,
}

/// One registry entry, `kind` named `name`, provided by the deriving crate.
fn entry(
    kernel: &TokenStream2,
    kind: &str,
    name: TokenStream2,
    schema: TokenStream2,
    slot: TokenStream2,
) -> TokenStream2 {
    let id = format_ident!("{}", kind.to_uppercase());
    let kind = format_ident!("{}", kind);
    quote! {
        #kernel::__private::export!(#id = #kernel::registry::Export {
            kind: #kernel::registry::Kind::#kind,
            name: #name,
            provider: ::core::env!("CARGO_PKG_NAME"),
            version: ::core::env!("CARGO_PKG_VERSION"),
            module: ::core::module_path!(),
            schema: #schema,
            params: &[],
            slot: #slot,
        });
    }
}

/// A shared resource's entries: itself, and its `OnChanged`, in one slot.
fn resource_entries(kernel: &TokenStream2, name: &Ident) -> TokenStream2 {
    let slot = quote!(<#name as #kernel::Resource>::__slot);
    let resource = entry(
        kernel,
        "Resource",
        quote!(::core::concat!(
            ::core::env!("CARGO_PKG_NAME"),
            "::",
            ::core::stringify!(#name)
        )),
        quote!(<#name as #kernel::Data>::SCHEMA),
        slot.clone(),
    );
    let changed = entry(
        kernel,
        "Changed",
        quote!(::core::concat!(
            "kernel::OnChanged<",
            ::core::env!("CARGO_PKG_NAME"),
            "::",
            ::core::stringify!(#name),
            ">"
        )),
        quote!(<() as #kernel::Data>::SCHEMA),
        slot,
    );
    quote! {
        const _: () = {
            #resource
            #changed
        };
    }
}

/// A shared event's entry.
fn event_entries(kernel: &TokenStream2, name: &Ident) -> TokenStream2 {
    let event = entry(
        kernel,
        "Event",
        quote!(::core::concat!(
            ::core::env!("CARGO_PKG_NAME"),
            "::",
            ::core::stringify!(#name)
        )),
        quote!(<#name as #kernel::__private::EventSchema>::SCHEMA),
        quote!(#kernel::__private::event_slot::<#name>),
    );
    quote! {
        const _: () = {
            #event
        };
    }
}

/// The impl of `kind`'s trait for `input`: `method` builds its items from
/// the kernel path and an expression for the type's slot. A `pub` type that
/// is not `#[native]` gets its schema too.
fn derive(
    input: &DeriveInput,
    kind: &Kind,
    method: impl FnOnce(&TokenStream2, TokenStream2) -> TokenStream2,
) -> TokenStream {
    let kernel = match path::resolve(
        &format!("#[derive({})]", kind.name),
        crate_name("kernel").ok(),
        crate_name("mecha-wayland").ok(),
    ) {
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

    let slot = if !generic {
        let cell = format_ident!("{}", kind.cell);
        quote! {{
            static SLOT: #kernel::__private::#cell = #kernel::__private::#cell::new();
            SLOT.get()
        }}
    } else if native {
        let generic_fn = format_ident!("{}", kind.generic_fn);
        quote! { #kernel::__private::#generic_fn::<Self>() }
    } else {
        return syn::Error::new_spanned(&input.generics, kind.generic_error)
            .to_compile_error()
            .into();
    };

    // Generic and not native was refused above.
    let shared = if matches!(input.vis, Visibility::Public(_)) && !native {
        match (kind.shared)(&kernel, input) {
            Ok(schema) => {
                let entries = (kind.entries)(&kernel, &input.ident);
                // Both derives export the type as `crate::Type`: two
                // impls if a type derives both.
                quote! {
                    #schema
                    #entries
                    impl #kernel::__private::OneExportName for #name {}
                }
            }
            Err(error) => error.into_compile_error(),
        }
    } else {
        TokenStream2::new()
    };

    let trait_name = format_ident!("{}", kind.name);
    let items = method(&kernel, slot);
    quote! {
        impl #impl_generics #kernel::#trait_name for #name #ty_generics #where_clause {
            #items
        }
        #shared
    }
    .into()
}
