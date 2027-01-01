//! Derive macros for [Loco](https://loco.rs).
//!
//! Use them through `loco-rs` with its `macros` feature on
//! (`loco_rs::prelude::*` brings them in); this crate is not meant to be a
//! direct dependency.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{
    ext::IdentExt, parse_macro_input, spanned::Spanned, Attribute, Data, DeriveInput, Fields,
    LitBool, LitInt, LitStr,
};

/// Derives `loco_rs::errors::HttpError` from `#[http(...)]` attributes.
///
/// ```ignore (needs an app)
/// #[derive(Debug, thiserror::Error, loco_rs::HttpError)]
/// pub enum OrderError {
///     #[error("order {0} already shipped")]
///     #[http(status = 409, code = "order_shipped")]
///     Shipped(i32),
///     #[error(transparent)]
///     #[http(status = 500)]
///     Db(#[from] loco_rs::orm::Error),
/// }
/// ```
///
/// Every variant of an enum (or the struct itself) needs one
/// `#[http(status = <100..=599>, code = "<str>", expose = <bool>)]`:
///
/// - `status` is required.
/// - `code` defaults to the status's canonical code (`409` → `"conflict"`).
/// - `expose` (whether the client sees the `Display` text as the
///   `description`) defaults to `true` below 500 and `false` from 500 up.
///
/// A variant without `#[http]` is a compile error, not a silent 500.
///
/// The generated impl names the framework as `::loco_rs`, so the crate using
/// the derive must depend on `loco-rs` under that name. Behind a renamed
/// dependency (`loco = { package = "loco-rs", .. }`) or a re-export through
/// another crate the impl does not resolve; implement `HttpError` by hand
/// there. A generic type gets no extra bounds: its parameters must already
/// satisfy what `HttpError` requires (`std::error::Error + Send + Sync +
/// 'static`).
#[proc_macro_derive(HttpError, attributes(http))]
pub fn derive_http_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `validator`'s `#[derive(Validate)]`, for a crate that reaches `validator`
/// through `loco-rs`: `use loco_rs::prelude::*;` is all it needs.
///
/// The derive of the `validator` crate names that crate in the code it writes,
/// so on its own it asks for `validator` in the app's `Cargo.toml` or for
/// `#[validate(crate = "loco_rs::validator")]` on every struct. This one adds
/// the latter. A struct that already says `crate = ".."` keeps its own.
#[proc_macro_derive(Validate, attributes(validate))]
pub fn derive_validate(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_validate(input).into()
}

/// Hands the struct to `validator`'s derive with the crate path added.
///
/// The copy given to it is erased again, so the `impl` it writes for the
/// struct's name finds the struct itself outside the block.
fn expand_validate(mut input: DeriveInput) -> TokenStream2 {
    // The other attributes belong to derives that are not repeated here.
    input.attrs.retain(|attr| attr.path().is_ident("validate"));
    if let Data::Struct(data) = &mut input.data {
        for field in &mut data.fields {
            field.attrs.retain(|attr| attr.path().is_ident("validate"));
        }
    }
    let has_crate = input.attrs.iter().any(names_crate);
    let krate = (!has_crate).then(|| quote!(#[validate(crate = "loco_rs::validator")]));
    quote! {
        const _: () = {
            #[derive(::loco_rs::validator::__derive::Validate)]
            #krate
            #[::loco_rs::validator::__derive::__erase]
            #input
        };
    }
}

/// Whether a `#[validate(..)]` holds `crate = ".."`.
fn names_crate(attr: &Attribute) -> bool {
    let mut found = false;
    // An error here is one `validator` reports better.
    let _ = attr.parse_nested_meta(|meta| {
        found |= meta.path.is_ident("crate");
        if meta.input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in meta.input);
            inner.parse::<TokenStream2>()?;
        } else if meta.input.peek(syn::Token![=]) {
            meta.value()?.parse::<syn::Expr>()?;
        }
        Ok(())
    });
    found
}

/// Removes the item it is on. Part of [`macro@Validate`].
#[doc(hidden)]
#[proc_macro_attribute]
pub fn __erase(_args: TokenStream, _item: TokenStream) -> TokenStream {
    TokenStream::new()
}

/// Derives `Debug`, showing the fields named in `logger.filter_parameters` as
/// `[FILTERED]`.
///
/// Use it in place of `Debug` on a type that holds what a request or a job
/// was sent, so that `{params:?}` in a log line, a panic or an error shows no
/// password or token:
///
/// ```ignore (needs an app)
/// #[derive(loco_rs::FilteredDebug, serde::Deserialize)]
/// pub struct SessionParams {
///     pub email: String,
///     pub password: String,
/// }
/// // SessionParams { email: "ann@example.com", password: [FILTERED] }
/// ```
///
/// A field is hidden when its name, or the name `#[serde(rename = "..")]`
/// gives it, matches the filter at the time it is printed. The other fields
/// print with their own `Debug`, so a struct inside needs the derive too.
#[proc_macro_derive(FilteredDebug)]
pub fn derive_filtered_debug(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    filtered_debug(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn filtered_debug(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let arm =
        |pattern: TokenStream2, label: &syn::Ident, fields: &Fields| {
            let label = label.unraw().to_string();
            match fields {
                Fields::Named(fields) => {
                    let names: Vec<_> = fields
                        .named
                        .iter()
                        .filter_map(|f| f.ident.as_ref())
                        .collect();
                    let bound: Vec<_> = (0..names.len())
                        .map(|i| format_ident!("field_{i}"))
                        .collect();
                    let shown = fields.named.iter().zip(&names).zip(&bound).map(|((f, n), b)| {
                    let n = n.unraw().to_string();
                    let sent_as = renamed(f).unwrap_or_else(|| n.clone());
                    quote!(::loco_rs::logger::filter::debug_field(&mut out, #n, #sent_as, #b);)
                });
                    quote!(#pattern { #(#names: #bound),* } => {
                        let mut out = f.debug_struct(#label);
                        #(#shown)*
                        out.finish()
                    })
                }
                Fields::Unnamed(fields) => {
                    let bound: Vec<_> = (0..fields.unnamed.len())
                        .map(|i| format_ident!("field_{i}"))
                        .collect();
                    quote!(#pattern ( #(#bound),* ) => {
                        f.debug_tuple(#label)#(.field(#bound))*.finish()
                    })
                }
                Fields::Unit => quote!(#pattern => f.write_str(#label),),
            }
        };
    let arms: Vec<TokenStream2> = match &input.data {
        Data::Struct(data) => vec![arm(quote!(Self), name, &data.fields)],
        Data::Enum(data) => data
            .variants
            .iter()
            .map(|v| {
                let ident = &v.ident;
                arm(quote!(Self::#ident), ident, &v.fields)
            })
            .collect(),
        Data::Union(_) => {
            return Err(syn::Error::new(
                name.span(),
                "`FilteredDebug` can only be derived for an enum or a struct",
            ));
        }
    };
    let body = if arms.is_empty() {
        quote!(match *self {})
    } else {
        quote!(match self { #(#arms)* })
    };
    let mut generics = input.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(syn::parse_quote!(::core::fmt::Debug));
    }
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::core::fmt::Debug for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                #body
            }
        }
    })
}

/// The name `#[serde(rename = "..")]` gives a field.
fn renamed(field: &syn::Field) -> Option<String> {
    let mut name = None;
    for attr in field.attrs.iter().filter(|a| a.path().is_ident("serde")) {
        // Whatever serde's own derive refuses, it reports.
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("rename") && meta.input.peek(syn::Token![=]) {
                name = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.input.peek(syn::Token![=]) {
                meta.value()?.parse::<syn::Expr>()?;
            } else if meta.input.peek(syn::token::Paren) {
                meta.parse_nested_meta(|inner| {
                    if inner.input.peek(syn::Token![=]) {
                        let value = inner.value()?.parse::<LitStr>()?.value();
                        if inner.path.is_ident("deserialize") {
                            name = Some(value);
                        }
                    }
                    Ok(())
                })?;
            }
            Ok(())
        });
    }
    name
}

struct HttpAttr {
    status: u16,
    code: Option<LitStr>,
    expose: bool,
}

fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    // (pattern, attribute) per arm
    let arms: Vec<(TokenStream2, HttpAttr)> = match &input.data {
        Data::Struct(_) => {
            let attr = parse_http_attr(&input.attrs, name.span(), "the struct")?;
            vec![(quote!(_), attr)]
        }
        Data::Enum(data) => {
            if let Some(attr) = find_http(&input.attrs)? {
                return Err(syn::Error::new(
                    attr.span(),
                    "put `#[http(...)]` on each variant, not on the enum",
                ));
            }
            if data.variants.is_empty() {
                return Err(syn::Error::new(
                    name.span(),
                    "`HttpError` cannot be derived for an enum with no variants",
                ));
            }
            data.variants
                .iter()
                .map(|variant| {
                    let ident = &variant.ident;
                    let attr = parse_http_attr(
                        &variant.attrs,
                        ident.span(),
                        &format!("variant `{ident}`"),
                    )?;
                    Ok((quote!(Self::#ident { .. }), attr))
                })
                .collect::<syn::Result<_>>()?
        }
        Data::Union(_) => {
            return Err(syn::Error::new(
                name.span(),
                "`HttpError` can only be derived for an enum or a struct",
            ));
        }
    };

    let status_arms = arms.iter().map(|(pat, attr)| {
        let status = attr.status;
        quote!(#pat => #status,)
    });
    let code_arms = arms.iter().map(|(pat, attr)| {
        attr.code.as_ref().map_or_else(
            || quote!(#pat => ::loco_rs::errors::canonical_code(self.status()),),
            |code| quote!(#pat => #code,),
        )
    });
    let description_arms = arms.iter().map(|(pat, attr)| {
        if attr.expose {
            quote!(#pat => ::core::option::Option::Some(::std::string::ToString::to_string(self)),)
        } else {
            quote!(#pat => ::core::option::Option::None,)
        }
    });

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::loco_rs::errors::HttpError for #name #ty_generics #where_clause {
            fn status(&self) -> ::loco_rs::errors::__private::StatusCode {
                let status: u16 = match self {
                    #(#status_arms)*
                };
                ::loco_rs::errors::__private::StatusCode::from_u16(status)
                    .unwrap_or(::loco_rs::errors::__private::StatusCode::INTERNAL_SERVER_ERROR)
            }

            fn code(&self) -> &str {
                match self {
                    #(#code_arms)*
                }
            }

            fn description(&self) -> ::core::option::Option<::std::string::String> {
                match self {
                    #(#description_arms)*
                }
            }
        }
    })
}

fn find_http(attrs: &[Attribute]) -> syn::Result<Option<&Attribute>> {
    let mut found: Option<&Attribute> = None;
    for attr in attrs.iter().filter(|a| a.path().is_ident("http")) {
        if found.is_some() {
            return Err(syn::Error::new(
                attr.span(),
                "duplicate `#[http(...)]` attribute",
            ));
        }
        found = Some(attr);
    }
    Ok(found)
}

fn parse_http_attr(attrs: &[Attribute], span: Span, what: &str) -> syn::Result<HttpAttr> {
    let Some(attr) = find_http(attrs)? else {
        return Err(syn::Error::new(
            span,
            format!("{what} needs `#[http(status = ...)]` to derive `HttpError`"),
        ));
    };

    let mut status: Option<u16> = None;
    let mut code: Option<LitStr> = None;
    let mut expose: Option<bool> = None;

    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("status") {
            let lit: LitInt = meta.value()?.parse()?;
            let value: u16 = lit.base10_parse().map_err(|_| {
                syn::Error::new(
                    lit.span(),
                    "`status` must be an HTTP status from 100 to 599",
                )
            })?;
            if !(100..=599).contains(&value) {
                return Err(syn::Error::new(
                    lit.span(),
                    "`status` must be an HTTP status from 100 to 599",
                ));
            }
            status = Some(value);
            Ok(())
        } else if meta.path.is_ident("code") {
            code = Some(meta.value()?.parse()?);
            Ok(())
        } else if meta.path.is_ident("expose") {
            let lit: LitBool = meta.value()?.parse()?;
            expose = Some(lit.value);
            Ok(())
        } else {
            Err(meta.error("unknown `http` key; expected `status`, `code` or `expose`"))
        }
    })?;

    let Some(status) = status else {
        return Err(syn::Error::new(
            attr.span(),
            "`#[http(...)]` needs `status = <100..=599>`",
        ));
    };
    Ok(HttpAttr {
        status,
        code,
        expose: expose.unwrap_or(status < 500),
    })
}
