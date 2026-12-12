//! `#[call]`: a free function made replaceable.
//!
//! The function's body moves to a hidden built-in, an associated function
//! of the call's hidden handle resource. The function itself becomes a
//! dispatcher: it runs the replacement held in the handle, if one was
//! inserted, else the built-in. A module named as the function holds
//! `Call`, which names the call to `App::replace` and `App::current`, and
//! `Replace`, whose `with` has the function's own parameter types, so that
//! an unannotated closure infers.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{TokenStreamExt, format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    AttrStyle, Attribute, Error, FnArg, Ident, ItemFn, Lifetime, Meta, Pat, PatType, Result,
    ReturnType, Signature, Type, TypeImplTrait, TypeReference, TypeTuple, Visibility,
};

use crate::data::NO_TUPLE;

const NOT_GENERIC: &str = "a #[call] function can't be generic: a replacement has one signature";
const FIRST_PARAMETER: &str = "a #[call] function's first parameter must be `&mut App`";
const NO_MUT_PARAMETER: &str = "a #[call] parameter can't be `&mut`: a replacement can't write \
     back through a reference; take `&T` or an owned value";
const OWNED_RESULT: &str = "a #[call] function's result must be owned, without references or \
     lifetimes: a reply can't borrow host memory";

/// What `#[call]` writes for the function `item`, with the kernel at the
/// path `kernel`; or the refusal, on what it refuses.
pub(crate) fn expand(
    kernel: &TokenStream2,
    args: TokenStream2,
    item: TokenStream2,
) -> Result<TokenStream2> {
    if !args.is_empty() {
        return Err(Error::new_spanned(args, "#[call] takes no arguments"));
    }
    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = syn::parse2(item)?;
    let params = check(&sig)?;

    let name = &sig.ident;
    let output = &sig.output;
    let inner_vis = inside_module(&vis);
    // The one name written beside the function's own. The built-in goes
    // under it: a name of its own beside the function could be another
    // call's (`f_builtin` next to `f`).
    let handle = format_ident!("__call_{}", name);
    let names: Vec<&Ident> = params.iter().map(|param| param.name).collect();
    let types: Vec<&Type> = params.iter().map(|param| &*param.whole.ty).collect();
    let app = names[0];
    // Spanned as the parameter's type: a first parameter that isn't the
    // app is reported there.
    let app_ref = quote_spanned!(types[0].span()=> &*#app);
    let builtin_params = params.iter().map(|param| param.whole);
    // The function type, for `dyn` and `impl`. Elided lifetimes in `Fn(…)`
    // are higher-ranked, so reference parameters copy over as written.
    let fn_type = quote!(::std::ops::Fn(#(#types),*) #output);
    // A local of the dispatcher's that no parameter's name can capture.
    let replacement = Ident::new("replacement", Span::mixed_site());

    // Lint levels follow the body into the built-in: the ones before the
    // function go before the built-in, and the inner attributes
    // (`#![allow(…)]`, `//!`), which syn lifts out of the body, go back
    // into it, the one place they are allowed. The dispatcher keeps every
    // attribute, an inner one as an outer one, and an `expect` as an
    // `allow`: what it expects of the body is met in the built-in, not
    // here.
    let (inner_attrs, outer_attrs): (Vec<&Attribute>, Vec<&Attribute>) = attrs
        .iter()
        .partition(|attr| matches!(attr.style, AttrStyle::Inner(_)));
    let body_attrs = outer_attrs.iter().filter(|attr| is_lint(attr));
    let kept_attrs = attrs.iter().map(|attr| match &attr.meta {
        Meta::List(list) if list.path.is_ident("expect") => {
            let lints = &list.tokens;
            quote!(#[allow(#lints)])
        }
        meta if matches!(attr.style, AttrStyle::Inner(_)) => quote!(#[#meta]),
        _ => quote!(#attr),
    });
    // The body in its own braces, for errors reported at them.
    let mut body = TokenStream2::new();
    block.brace_token.surround(&mut body, |body| {
        body.append_all(&inner_attrs);
        body.append_all(&block.stmts);
    });

    let shown = name.unraw();
    let replaceable = format!(" Replaceable: `app.replace::<{shown}::Call>().with(…)`.");
    let module_doc = format!(
        " The replaceable function [`{shown}()`]'s name and replace helper: \
         `app.replace::<{shown}::Call>().with(…)`, `app.current::<{shown}::Call>()`."
    );
    let call_doc = format!(" Names the function `{shown}` to `App::replace` and `App::current`.");
    let replace_doc = format!(
        " What `app.replace::<{shown}::Call>()` returns: [`with`](Self::with) takes the \
         replacement."
    );
    let with_doc = format!(
        " Make `f` what `{shown}` runs from now on, for every caller. To keep what it \
         replaces, take `app.current::<{shown}::Call>()` before and call it from `f`."
    );

    let entry = entry(kernel, &sig, &params, &handle);

    Ok(quote! {
        #entry

        #[doc(hidden)]
        #[allow(non_camel_case_types, dead_code)]
        #[derive(::std::clone::Clone, #kernel::Resource)]
        #[native]
        #vis struct #handle(::std::rc::Rc<dyn #fn_type>);

        impl #handle {
            #[doc(hidden)]
            #[allow(dead_code, clippy::too_many_arguments, clippy::used_underscore_binding)]
            #vis fn call(&self, #(#names: #types),*) #output {
                (self.0)(#(#names),*)
            }

            #[doc(hidden)]
            #[allow(dead_code)]
            #(#body_attrs)*
            fn __builtin(#(#builtin_params),*) #output #body
        }

        #(#kept_attrs)*
        #[doc = ""]
        #[doc = #replaceable]
        #[allow(clippy::used_underscore_binding)]
        #vis fn #name(#(#names: #types),*) #output {
            match #kernel::__private::call_handle::<#handle>(#app_ref) {
                ::std::option::Option::Some(#replacement) => #replacement.call(#(#names),*),
                ::std::option::Option::None => #handle::__builtin(#(#names),*),
            }
        }

        #[doc = #module_doc]
        #vis mod #name {
            #[doc = #call_doc]
            #[allow(dead_code)]
            #inner_vis struct Call;

            #[doc = #replace_doc]
            #[must_use = "nothing is replaced until .with(…) is called"]
            #[allow(dead_code)]
            #inner_vis struct Replace<'a>(pub(super) &'a mut #kernel::App);
        }

        // Outside the module, so that the parameter types resolve where the
        // function wrote them.
        impl #name::Replace<'_> {
            #[doc = #with_doc]
            #[allow(dead_code)]
            pub fn with(self, f: impl #fn_type + 'static) {
                #kernel::__private::set_call(self.0, #handle(::std::rc::Rc::new(f)));
            }
        }

        impl #kernel::Call for #name::Call {
            type Handle = #handle;
            type Replace<'a> = #name::Replace<'a>;

            fn __replace(app: &mut #kernel::App) -> #name::Replace<'_> {
                #name::Replace(app)
            }

            fn __builtin() -> #handle {
                #handle(::std::rc::Rc::new(#handle::__builtin))
            }
        }
    })
}

/// The call's registry entry: its name, its parameters after the app and
/// its result, by schema, in the handle's slot. Every parameter's and the
/// result's `Data` bound is checked in the entry's expression, spanned on
/// the type, so it fails there on every target: on wasm32 `export!` still
/// writes the expression, as a `const`.
fn entry(
    kernel: &TokenStream2,
    sig: &Signature,
    params: &[Param<'_>],
    handle: &Ident,
) -> TokenStream2 {
    let name = &sig.ident;
    let schema = match &sig.output {
        ReturnType::Default => quote!(<() as #kernel::Data>::SCHEMA),
        ReturnType::Type(_, ty) => quote_spanned!(ty.span()=> <#ty as #kernel::Data>::SCHEMA),
    };
    let entries = params[1..].iter().map(|param| {
        let param_name = param.name.unraw().to_string();
        let (ty, by_ref) = match &*param.whole.ty {
            Type::Reference(reference) => (&*reference.elem, true),
            ty => (ty, false),
        };
        let ty_schema = quote_spanned!(ty.span()=> <#ty as #kernel::Data>::SCHEMA);
        quote! {
            #kernel::registry::Param { name: #param_name, ty: #ty_schema, by_ref: #by_ref }
        }
    });
    quote! {
        const _: () = {
            #kernel::__private::export!(CALL = #kernel::registry::Export {
                kind: #kernel::registry::Kind::Call,
                name: ::core::concat!(
                    ::core::env!("CARGO_PKG_NAME"),
                    "::",
                    ::core::stringify!(#name)
                ),
                provider: ::core::env!("CARGO_PKG_NAME"),
                version: ::core::env!("CARGO_PKG_VERSION"),
                module: ::core::module_path!(),
                schema: #schema,
                params: &[#(#entries),*],
                slot: <#handle as #kernel::Resource>::__slot,
            });
        };
    }
}

/// One parameter of a call.
struct Param<'a> {
    /// Its name alone, without `mut` or `ref`.
    name: &'a Ident,
    /// As written: what the built-in takes.
    whole: &'a PatType,
}

/// The function's parameters, the app first; or what `#[call]` refuses
/// about its signature.
fn check(sig: &Signature) -> Result<Vec<Param<'_>>> {
    let plain = [
        sig.constness.as_ref().map(|token| (token.span, "const")),
        sig.asyncness.as_ref().map(|token| (token.span, "async")),
        sig.unsafety.as_ref().map(|token| (token.span, "unsafe")),
        sig.abi.as_ref().map(|abi| (abi.span(), "extern")),
        sig.variadic.as_ref().map(|dots| (dots.span(), "variadic")),
    ];
    if let Some((span, what)) = plain.into_iter().flatten().next() {
        return Err(Error::new(
            span,
            format!("a #[call] function can't be `{what}`: a replacement is a plain function"),
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(Error::new_spanned(&sig.generics, NOT_GENERIC));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(Error::new_spanned(clause, NOT_GENERIC));
    }

    let mut params = Vec::new();
    for input in &sig.inputs {
        let whole = match input {
            FnArg::Receiver(receiver) => {
                return Err(Error::new_spanned(
                    receiver,
                    "#[call] goes on a free function, not a method",
                ));
            }
            FnArg::Typed(whole) => whole,
        };
        let name = match &*whole.pat {
            Pat::Ident(pat) if pat.subpat.is_none() => &pat.ident,
            pattern => {
                return Err(Error::new_spanned(
                    pattern,
                    "a #[call] parameter must be a plain name, not a pattern",
                ));
            }
        };
        params.push(Param { name, whole });
    }

    let Some((app, rest)) = params.split_first() else {
        return Err(Error::new(sig.paren_token.span.join(), FIRST_PARAMETER));
    };
    match &*app.whole.ty {
        Type::Reference(app) if app.mutability.is_some() && app.lifetime.is_none() => {}
        other => return Err(Error::new_spanned(other, FIRST_PARAMETER)),
    }
    for param in rest {
        Refusals::find(&param.whole.ty, false)?;
    }
    if let ReturnType::Type(_, result) = &sig.output {
        // `()` is the one tuple a call has: as its whole result.
        let unit = matches!(&**result, Type::Tuple(tuple) if tuple.elems.is_empty());
        if !unit {
            Refusals::find(result, true)?;
        }
    }
    Ok(params)
}

/// The function's visibility `vis` as an item of the module beside it
/// writes it: the same reach, from one level down.
///
/// Not just `pub`, which the module's own visibility would bound just as
/// well: `Call`'s impl names the handle, and rustc refuses (E0446) a
/// handle less visible than `Call` is declared, whatever `Call`'s module
/// lets out.
fn inside_module(vis: &Visibility) -> TokenStream2 {
    match vis {
        Visibility::Public(_) => quote!(pub),
        Visibility::Inherited => quote!(pub(super)),
        Visibility::Restricted(restricted) => {
            let path = &restricted.path;
            if path.is_ident("self") {
                quote!(pub(super))
            } else if path
                .segments
                .first()
                .is_some_and(|first| first.ident == "super")
            {
                quote!(pub(in super::#path))
            } else {
                // `crate` or a path from it: the same from anywhere.
                quote!(#vis)
            }
        }
    }
}

/// Whether `attr` sets a lint level.
fn is_lint(attr: &Attribute) -> bool {
    ["allow", "expect", "warn", "deny", "forbid"]
        .iter()
        .any(|level| attr.path().is_ident(level))
}

/// Walks a parameter's or the result's type for what a call can't have
/// there, at any depth.
struct Refusals {
    /// The type is the result, which must be owned; a parameter only
    /// can't be `&mut`.
    result: bool,
    /// The first refusal found.
    found: Option<Error>,
}

impl Refusals {
    /// The first refusal in `ty`, if any.
    fn find(ty: &Type, result: bool) -> Result<()> {
        let mut refusals = Self {
            result,
            found: None,
        };
        refusals.visit_type(ty);
        refusals.found.map_or(Ok(()), Err)
    }

    fn refuse(&mut self, tokens: impl quote::ToTokens, message: &str) {
        if self.found.is_none() {
            self.found = Some(Error::new_spanned(tokens, message));
        }
    }
}

impl<'ast> Visit<'ast> for Refusals {
    fn visit_type_reference(&mut self, reference: &'ast TypeReference) {
        if self.result {
            self.refuse(reference, OWNED_RESULT);
        } else if reference.mutability.is_some() {
            self.refuse(reference, NO_MUT_PARAMETER);
        }
        visit::visit_type_reference(self, reference);
    }

    fn visit_lifetime(&mut self, lifetime: &'ast Lifetime) {
        if self.result {
            self.refuse(lifetime, OWNED_RESULT);
        }
    }

    fn visit_type_impl_trait(&mut self, generic: &'ast TypeImplTrait) {
        self.refuse(generic, NOT_GENERIC);
    }

    // As for a shared type's fields: `()` is `Data` for a call's result
    // only, and other tuples aren't `Data`.
    fn visit_type_tuple(&mut self, tuple: &'ast TypeTuple) {
        self.refuse(tuple, NO_TUPLE);
        visit::visit_type_tuple(self, tuple);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The refusal for `item` under a bare `#[call]`.
    fn refusal(item: TokenStream2) -> String {
        expand(&quote!(::kernel), TokenStream2::new(), item)
            .expect_err("refused")
            .to_string()
    }

    fn accepts(item: TokenStream2) -> String {
        expand(&quote!(::kernel), TokenStream2::new(), item)
            .expect("accepted")
            .to_string()
    }

    #[test]
    fn a_plain_call_is_accepted() {
        accepts(quote! {
            pub fn rank(app: &mut App, query: &str, items: &[u32]) -> Vec<u32> { Vec::new() }
        });
        accepts(quote! { fn ping(app: &mut App) {} });
        accepts(quote! {
            pub(crate) fn pick(mut app: &mut App, mut n: u32, tag: &'static str) -> Option<u32> {
                None
            }
        });
    }

    #[test]
    fn the_module_items_reach_as_far_as_the_function() {
        for (vis, inner) in [
            (quote!(), quote!(pub(super))),
            (quote!(pub), quote!(pub)),
            (quote!(pub(crate)), quote!(pub(crate))),
            (quote!(pub(self)), quote!(pub(super))),
            (quote!(pub(super)), quote!(pub(in super::super))),
            (
                quote!(pub(in super::super)),
                quote!(pub(in super::super::super)),
            ),
            (quote!(pub(in crate::shell)), quote!(pub(in crate::shell))),
        ] {
            let vis: Visibility = syn::parse2(vis).expect("a visibility");
            assert_eq!(inside_module(&vis).to_string(), inner.to_string());
        }
    }

    #[test]
    fn arguments_are_refused() {
        let err = expand(
            &quote!(::kernel),
            quote!(chain),
            quote! { fn ping(app: &mut App) {} },
        )
        .expect_err("refused");
        assert_eq!(err.to_string(), "#[call] takes no arguments");
    }

    #[test]
    fn a_mut_reference_parameter_is_refused() {
        for item in [
            quote! { fn bump(app: &mut App, count: &mut u32) {} },
            quote! { fn bump(app: &mut App, counts: &[&mut u32]) {} },
            quote! { fn bump(app: &mut App, count: Option<&mut u32>) {} },
        ] {
            assert_eq!(refusal(item), NO_MUT_PARAMETER);
        }
    }

    #[test]
    fn a_tuple_parameter_is_refused() {
        for item in [
            quote! { fn odd(app: &mut App, unit: ()) {} },
            quote! { fn odd(app: &mut App, pair: (u32, u32)) {} },
            quote! { fn odd(app: &mut App, unit: &()) {} },
            quote! { fn odd(app: &mut App, units: Vec<()>) {} },
        ] {
            assert_eq!(refusal(item), NO_TUPLE);
        }
    }

    #[test]
    fn a_tuple_in_the_result_is_refused_but_unit() {
        accepts(quote! { fn ping(app: &mut App) -> () {} });
        for item in [
            quote! { fn pair(app: &mut App) -> (u32, u32) { (0, 0) } },
            quote! { fn maybe(app: &mut App) -> Option<()> { None } },
        ] {
            assert_eq!(refusal(item), NO_TUPLE);
        }
    }

    #[test]
    fn a_borrowed_result_is_refused() {
        for item in [
            quote! { fn title(app: &mut App) -> &str { "" } },
            quote! { fn title(app: &mut App) -> Option<&str> { None } },
            quote! { fn title(app: &mut App) -> Cow<'static, str> { todo!() } },
            quote! { fn title(app: &mut App) -> Guard<'_> { todo!() } },
            quote! { fn title(app: &mut App) -> Box<dyn Fn(&str)> { todo!() } },
        ] {
            assert_eq!(refusal(item), OWNED_RESULT);
        }
    }

    #[test]
    fn generics_are_refused() {
        for item in [
            quote! { fn show<T: Debug>(app: &mut App, value: T) -> String { todo!() } },
            quote! { fn show<'a>(app: &mut App, value: &'a str) -> String { todo!() } },
            quote! { fn show<const N: usize>(app: &mut App, value: [u8; N]) {} },
            quote! { fn show(app: &mut App) where u32: Copy {} },
            quote! { fn show(app: &mut App, value: impl Debug) -> String { todo!() } },
            quote! { fn show(app: &mut App) -> impl Debug { 1 } },
        ] {
            assert_eq!(refusal(item), NOT_GENERIC);
        }
    }

    #[test]
    fn qualified_functions_are_refused() {
        for (item, what) in [
            (quote! { async fn f(app: &mut App) {} }, "async"),
            (quote! { const fn f(app: &mut App) {} }, "const"),
            (quote! { unsafe fn f(app: &mut App) {} }, "unsafe"),
            (quote! { extern "C" fn f(app: &mut App) {} }, "extern"),
        ] {
            assert_eq!(
                refusal(item),
                format!("a #[call] function can't be `{what}`: a replacement is a plain function")
            );
        }
    }

    #[test]
    fn a_method_is_refused() {
        for item in [
            quote! { fn level(&self, app: &mut App) -> u8 { 1 } },
            quote! { fn level(self, app: &mut App) -> u8 { 1 } },
            quote! { fn level(self: Box<Self>, app: &mut App) -> u8 { 1 } },
        ] {
            assert_eq!(
                refusal(item),
                "#[call] goes on a free function, not a method"
            );
        }
    }

    #[test]
    fn a_pattern_parameter_is_refused() {
        for item in [
            quote! { fn at(app: &mut App, (x, y): (u32, u32)) {} },
            quote! { fn at(app: &mut App, _: u32) {} },
            quote! { fn at(app: &mut App, Point { x, y }: Point) {} },
            quote! { fn at(app: &mut App, p @ Point { .. }: Point) {} },
        ] {
            assert_eq!(
                refusal(item),
                "a #[call] parameter must be a plain name, not a pattern"
            );
        }
    }

    #[test]
    fn the_first_parameter_must_be_the_app() {
        for item in [
            quote! { fn now() -> u64 { 0 } },
            quote! { fn now(app: &App) -> u64 { 0 } },
            quote! { fn now(app: App) -> u64 { 0 } },
            quote! { fn now(at: u64, app: &mut App) -> u64 { 0 } },
            quote! { fn now(app: &'static mut App) -> u64 { 0 } },
        ] {
            assert_eq!(refusal(item), FIRST_PARAMETER);
        }
    }

    #[test]
    fn something_else_than_a_function_is_refused() {
        refusal(quote! { struct Level(u8); });
    }

    #[test]
    fn lint_levels_follow_the_body() {
        let out = accepts(quote! {
            /// Docs.
            #[allow(unused_variables)]
            #[expect(clippy::needless_pass_by_ref_mut)]
            #[inline]
            fn ping(app: &mut App) {}
        });
        let builtin = out
            .split("fn __builtin")
            .next()
            .and_then(|before| before.rsplit("# [doc (hidden)]").next())
            .expect("the built-in's attributes");
        assert!(
            builtin.contains("# [allow (unused_variables)]"),
            "{builtin}"
        );
        assert!(builtin.contains("# [expect ("), "{builtin}");
        assert!(!builtin.contains("inline"), "{builtin}");
        let dispatcher = out
            .split("fn ping")
            .next()
            .and_then(|before| before.rsplit("fn __builtin").next())
            .expect("the dispatcher's attributes");
        assert!(dispatcher.contains("# [allow (unused_variables)]"));
        assert!(dispatcher.contains("# [inline]") && dispatcher.contains("Docs."));
        assert!(
            dispatcher.contains("# [allow (clippy :: needless_pass_by_ref_mut)]"),
            "{dispatcher}"
        );
        assert!(!dispatcher.contains("expect"), "{dispatcher}");
    }

    #[test]
    fn inner_attributes_stay_inside_the_body() {
        let out = expand(
            &quote!(::kernel),
            TokenStream2::new(),
            quote! {
                fn ping(app: &mut App, spare: u32) {
                    #![allow(unused_variables)]
                    #![expect(clippy::needless_pass_by_ref_mut)]
                    //! Inner docs.
                    let unused = 1;
                }
            },
        )
        .expect("accepted");
        syn::parse2::<syn::File>(out.clone()).expect("items, with no inner attribute between");
        let out = out.to_string();
        let body = out
            .split("fn __builtin")
            .nth(1)
            .and_then(|after| after.split("let unused").next())
            .expect("the built-in, up to its first statement");
        assert!(body.contains("{ # ! [allow (unused_variables)]"), "{body}");
        assert!(body.contains("# ! [expect ("), "{body}");
        let dispatcher = out
            .split("fn ping")
            .next()
            .and_then(|before| before.rsplit("let unused").next())
            .expect("the dispatcher's attributes");
        assert!(!dispatcher.contains("# !"), "{dispatcher}");
        assert!(
            dispatcher.contains("# [allow (unused_variables)]"),
            "{dispatcher}"
        );
        assert!(
            dispatcher.contains("# [allow (clippy :: needless_pass_by_ref_mut)]"),
            "{dispatcher}"
        );
        assert!(dispatcher.contains("Inner docs."), "{dispatcher}");
    }

    #[test]
    fn the_builtin_is_named_under_the_handle() {
        let out = accepts(quote! { fn ping(app: &mut App) {} });
        assert!(!out.contains("__call_ping_builtin"), "{out}");
        assert!(out.contains("__call_ping :: __builtin"), "{out}");
    }
}
