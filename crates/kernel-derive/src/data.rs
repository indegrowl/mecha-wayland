//! The schema impls: `Data`, written by `#[derive(Data)]` and by
//! `#[derive(Resource)]` for `pub` types that are not `#[native]`; and the
//! hidden `EventSchema`, never `Data`, written by `#[derive(Event)]` for such
//! types.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Data, DeriveInput, Fields, TypeTuple};

/// The refusal of a tuple in a shared type's field or a call's parameter.
pub(crate) const NO_TUPLE: &str =
    "tuples can't be shared with plugins: use a #[derive(Data)] struct";

/// `unsafe impl Data for T`, through `unsafe_impl_data!`, and its checks.
///
/// The schema is named `<package>::T`: `env!("CARGO_PKG_NAME")` expands in
/// the deriving crate. Each field's schema is `<F as Data>::SCHEMA`, spanned
/// on the field's type, so a field that isn't `Data` fails there once, with
/// the trait's message.
///
/// With `need_repr_c` (resources and `Data` structs), a struct whose fields
/// are all plain must be `#[repr(C)]`, have no padding and be aligned to at
/// most 64 bytes: `const` asserts, which only fire when the schema is plain.
/// `packed` is refused outright: the schema describes C layout.
///
/// Refused before any type check: generics, unions, enums with data, and a
/// tuple anywhere in a field's type (`()` is `Data` for call results only).
pub(crate) fn schema_impl(
    kernel: &TokenStream2,
    input: &DeriveInput,
    need_repr_c: bool,
) -> syn::Result<TokenStream2> {
    write(
        kernel,
        input,
        need_repr_c,
        quote!(#kernel::__private::unsafe_impl_data),
    )
}

/// An event's schema: `impl EventSchema for T`, never `Data`. Its fields are
/// checked as for `Data`, without `#[repr(C)]` or padding asserts (events
/// are copied). Not being `Data`, an event can't be a field of a shared type,
/// where it would be mapped without those checks.
pub(crate) fn event_schema_impl(
    kernel: &TokenStream2,
    input: &DeriveInput,
) -> syn::Result<TokenStream2> {
    write(
        kernel,
        input,
        false,
        quote!(#kernel::__private::unsafe_impl_event_schema),
    )
}

/// The schema impl for `input`, written by `impl_macro` (the
/// `kernel-registry` macro that writes the `unsafe impl` of `Data` or
/// `EventSchema`), and with `need_repr_c` the asserts (only for `Data`,
/// whose `SCHEMA` they read).
fn write(
    kernel: &TokenStream2,
    input: &DeriveInput,
    need_repr_c: bool,
    impl_macro: TokenStream2,
) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a generic type can't be shared with plugins",
        ));
    }
    let schema_name = quote! {
        ::core::concat!(::core::env!("CARGO_PKG_NAME"), "::", ::core::stringify!(#name))
    };

    let fields = match &input.data {
        Data::Union(u) => {
            return Err(syn::Error::new_spanned(
                u.union_token,
                "a union can't be shared with plugins: use a #[derive(Data)] struct",
            ));
        }
        Data::Enum(e) => {
            let mut errors = Errors::default();
            for v in &e.variants {
                if !matches!(v.fields, Fields::Unit) {
                    errors.push(syn::Error::new_spanned(
                        &v.fields,
                        "an enum shared with plugins can't carry data",
                    ));
                }
            }
            errors.finish()?;
            let variants = e.variants.iter().map(|v| v.ident.to_string());
            return Ok(quote! {
                #impl_macro!([] #name => &#kernel::registry::Schema::new(
                    #schema_name,
                    #kernel::registry::Shape::Enum(&[#(#variants),*]),
                ));
            });
        }
        Data::Struct(s) => &s.fields,
    };

    let mut errors = Errors::default();
    for field in fields {
        let mut tuples = Tuples::default();
        tuples.visit_type(&field.ty);
        if let Some(span) = tuples.first {
            errors.push(syn::Error::new(span, NO_TUPLE));
        }
    }
    errors.finish()?;

    let entries = fields.iter().enumerate().map(|(i, field)| {
        let ty = &field.ty;
        let field_name = match &field.ident {
            Some(ident) => ident.to_string(),
            None => i.to_string(),
        };
        let schema = quote_spanned!(ty.span()=> <#ty as #kernel::Data>::SCHEMA);
        quote! {
            #kernel::registry::Field { name: #field_name, ty: #schema }
        }
    });
    let data_impl = quote! {
        #impl_macro!([] #name => &#kernel::registry::Schema::new(
            #schema_name,
            #kernel::registry::Shape::Struct(&[#(#entries),*]),
        ));
    };
    if !need_repr_c {
        return Ok(data_impl);
    }

    if let Some(attr) = input.attrs.iter().find(|a| is_repr_packed(a)) {
        return Err(syn::Error::new_spanned(
            attr,
            format!("{name} can't be packed: plugins read it with C layout"),
        ));
    }
    let has_repr_c = input.attrs.iter().any(is_repr_c);
    let repr_message = format!("add #[repr(C)] to {name}: plugins share it in place");
    let align_message =
        format!("{name} is aligned over 64 bytes: mapped data sits at 64-byte offsets");
    let padding_message =
        format!("{name} has padding: reorder the fields or add explicit padding fields");
    let sizes = fields.iter().map(|f| {
        let ty = &f.ty;
        quote!(::core::mem::size_of::<#ty>())
    });
    let span = name.span();
    Ok(quote_spanned! {span=>
        #data_impl
        const _: () = ::core::assert!(
            !<#name as #kernel::Data>::SCHEMA.plain || #has_repr_c,
            #repr_message
        );
        const _: () = ::core::assert!(
            !<#name as #kernel::Data>::SCHEMA.plain
                || ::core::mem::size_of::<#name>() == 0 #(+ #sizes)*,
            #padding_message
        );
        const _: () = ::core::assert!(
            !<#name as #kernel::Data>::SCHEMA.plain || ::core::mem::align_of::<#name>() <= 64,
            #align_message
        );
    })
}

/// Whether `attr` is a `#[repr(...)]` that lists `C`.
fn is_repr_c(attr: &syn::Attribute) -> bool {
    repr_lists(attr, "C")
}

/// Whether `attr` is a `#[repr(...)]` that lists `packed` or `packed(n)`.
fn is_repr_packed(attr: &syn::Attribute) -> bool {
    repr_lists(attr, "packed")
}

/// Whether `attr` is a `#[repr(...)]` that lists `ident`, with or without
/// arguments.
fn repr_lists(attr: &syn::Attribute, ident: &str) -> bool {
    if !attr.path().is_ident("repr") {
        return false;
    }
    let mut found = false;
    let _ = attr.parse_nested_meta(|meta| {
        if meta.path.is_ident(ident) {
            found = true;
        }
        // `packed(n)` and `align(n)` carry arguments: skip them.
        if meta.input.peek(syn::token::Paren) {
            let _content;
            syn::parenthesized!(_content in meta.input);
        }
        Ok(())
    });
    found
}

/// The first tuple type (including `()`) at any depth of a type.
#[derive(Default)]
struct Tuples {
    first: Option<Span>,
}

impl<'ast> Visit<'ast> for Tuples {
    fn visit_type_tuple(&mut self, tuple: &'ast TypeTuple) {
        if self.first.is_none() {
            self.first = Some(tuple.span());
        }
        visit::visit_type_tuple(self, tuple);
    }
}

/// Syntax errors gathered so each is reported, then combined.
#[derive(Default)]
struct Errors(Option<syn::Error>);

impl Errors {
    fn push(&mut self, error: syn::Error) {
        match &mut self.0 {
            Some(all) => all.combine(error),
            None => self.0 = Some(error),
        }
    }

    fn finish(self) -> syn::Result<()> {
        self.0.map_or(Ok(()), Err)
    }
}
