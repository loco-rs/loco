//! `#[derive(SharedClone)]`: `Clone` without the `#[inline]` the standard derive writes.
//!
//! An `#[inline]` function is compiled again in every compile unit that calls it. For a large type
//! an app only copies through this crate's generic code, that is one copy of a few kilobytes per
//! unit; this one is compiled where the type is.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Error, Fields, Result};

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    if !input.generics.params.is_empty() {
        // A generic function is compiled where it is used, whatever its attributes.
        return Err(Error::new_spanned(
            input.generics,
            "SharedClone is for a type without generics: use Clone",
        ));
    }
    let name = &input.ident;
    let arms: Vec<_> = match &input.data {
        Data::Struct(data) => vec![arm(&quote!(Self), &data.fields)],
        Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| {
                let ident = &variant.ident;
                arm(&quote!(Self::#ident), &variant.fields)
            })
            .collect(),
        Data::Union(_) => return Err(Error::new_spanned(name, "SharedClone: not for a union")),
    };
    Ok(quote! {
        #[automatically_derived]
        impl ::core::clone::Clone for #name {
            fn clone(&self) -> Self {
                match self { #(#arms)* }
            }
        }
    })
}

fn arm(path: &TokenStream, fields: &Fields) -> TokenStream {
    let members: Vec<_> = fields.members().collect();
    let names: Vec<_> = (0..members.len()).map(|i| format_ident!("f{i}")).collect();
    quote! {
        #path { #(#members: #names),* } => #path {
            #(#members: ::core::clone::Clone::clone(#names)),*
        },
    }
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn copies_every_field_in_a_function_that_is_not_inline() {
        let out = expand(
            "enum Node { Star, Call(String, Vec<Node>), In { list: Vec<Node>, negated: bool } }"
                .parse()
                .unwrap(),
        )
        .unwrap()
        .to_string();
        assert!(!out.contains("inline"), "{out}");
        assert_eq!(out.matches("Clone :: clone (").count(), 4, "{out}");
        assert!(
            out.contains("Self :: Star { } => Self :: Star { }"),
            "{out}"
        );
    }

    #[test]
    fn refuses_a_generic_type() {
        let refused = expand("struct Of<T>(T);".parse().unwrap()).unwrap_err();
        assert!(
            refused.to_string().contains("without generics"),
            "{refused}"
        );
    }
}
