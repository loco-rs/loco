//! `Clone`, `Debug`, `Default` and `PartialEq` of a generated struct, as `#[derive]` writes them.
//!
//! A derived `impl` is always beside its struct, in the user's module; these go with the other
//! generated ones into a scope of their own (see `own_scope`).

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Field, Fields};

pub(crate) struct Struct<'a> {
    name: &'a Ident,
    fields: Vec<(&'a Ident, Span)>,
}

impl<'a> Struct<'a> {
    pub(crate) fn new(name: &'a Ident, fields: &'a Fields) -> Self {
        let named = |field: &'a Field| {
            // An error is shown at the field's type; a lint sees generated code.
            let at = Span::call_site().located_at(field.ty.span());
            Some((field.ident.as_ref()?, at))
        };
        Self {
            name,
            fields: fields.iter().filter_map(named).collect(),
        }
    }

    pub(crate) fn clone(&self) -> TokenStream {
        let name = self.name;
        let fields = self
            .fields
            .iter()
            .map(|(field, at)| quote_spanned!(*at=> #field: __C::clone(&self.#field),));
        quote! {
            #[automatically_derived]
            impl ::core::clone::Clone for #name {
                #[inline]
                fn clone(&self) -> Self {
                    #[allow(unused_imports)]
                    use ::core::clone::Clone as __C;
                    Self { #(#fields)* }
                }
            }
        }
    }

    pub(crate) fn debug(&self) -> TokenStream {
        let name = self.name;
        let count = self.fields.len();
        let title = name.unraw().to_string();
        let fields = self.fields.iter().map(|(field, at)| {
            let label = field.unraw().to_string();
            quote_spanned!(*at=> (#label, &self.#field),)
        });
        quote! {
            #[automatically_derived]
            impl ::core::fmt::Debug for #name {
                #[inline]
                fn fmt(&self, __f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    let mut __d = __f.debug_struct(#title);
                    let __fields: [(&str, &dyn ::core::fmt::Debug); #count] = [#(#fields)*];
                    for (__name, __value) in __fields {
                        __d.field(__name, __value);
                    }
                    __d.finish()
                }
            }
        }
    }

    pub(crate) fn default(&self) -> TokenStream {
        let name = self.name;
        let fields = self
            .fields
            .iter()
            .map(|(field, at)| quote_spanned!(*at=> #field: __D::default(),));
        quote! {
            #[automatically_derived]
            impl ::core::default::Default for #name {
                #[inline]
                fn default() -> Self {
                    #[allow(unused_imports)]
                    use ::core::default::Default as __D;
                    Self { #(#fields)* }
                }
            }
        }
    }

    pub(crate) fn partial_eq(&self) -> TokenStream {
        let name = self.name;
        let fields = self
            .fields
            .iter()
            .map(|(field, at)| quote_spanned!(*at=> && self.#field == __other.#field));
        quote! {
            #[automatically_derived]
            impl ::core::cmp::PartialEq for #name {
                #[inline]
                fn eq(&self, __other: &Self) -> bool {
                    true #(#fields)*
                }
            }
        }
    }
}
