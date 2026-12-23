//! `migrations![m20261202_101500_create_posts, …]` (SPEC §10.1).

use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Ident, Result, Token};

/// `migrations!(crate = loco_rs::orm; m2024_.., ..)`: the optional crate path leads.
struct List(Option<syn::Path>, Punctuated<Ident, Token![,]>);

impl Parse for List {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut krate = None;
        if input.peek(Token![crate]) && input.peek2(Token![=]) {
            input.parse::<Token![crate]>()?;
            input.parse::<Token![=]>()?;
            krate = Some(input.call(syn::Path::parse_mod_style)?);
            input.parse::<Token![;]>()?;
        }
        Ok(Self(krate, Punctuated::parse_terminated(input)?))
    }
}

/// `m20261202_101500_create_posts` → `(20261202101500, "create_posts")`.
fn version_of(ident: &Ident) -> Result<(i64, String)> {
    let text = ident.to_string();
    let bad = || {
        Error::new(
            ident.span(),
            format!(
                "migration module `{text}` must be named `m<digits>_<name>`, \
                 for example `m20261202_101500_create_posts`"
            ),
        )
    };
    let rest = text.strip_prefix('m').ok_or_else(bad)?;
    let mut digits = String::new();
    let mut name = Vec::new();
    for part in rest.split('_') {
        if name.is_empty() && !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
            digits.push_str(part);
        } else {
            name.push(part);
        }
    }
    let name = name.join("_");
    if digits.is_empty() || name.is_empty() {
        return Err(bad());
    }
    let version = digits.parse::<i64>().map_err(|_| {
        Error::new(
            ident.span(),
            format!("migration version `{digits}` does not fit in an i64"),
        )
    })?;
    Ok((version, name))
}

pub fn expand(input: Tokens) -> Result<Tokens> {
    let List(krate, idents) = syn::parse2(input)?;
    let krate = krate.map_or_else(|| quote!(::loco_orm), |path| quote!(#path));
    let mut seen: Vec<(i64, &Ident)> = Vec::new();
    let mut errors: Option<Error> = None;
    let mut adds = Vec::new();
    for ident in &idents {
        let (version, name) = version_of(ident)?;
        if let Some((_, first)) = seen.iter().find(|(v, _)| *v == version) {
            let error = Error::new(
                ident.span(),
                format!("migration version {version} is used twice: `{first}` and `{ident}`"),
            );
            match &mut errors {
                Some(all) => all.combine(error),
                None => errors = Some(error),
            }
            continue;
        }
        seen.push((version, ident));
        adds.push(quote! { .add(#version, #name, #ident::Migration) });
    }
    if let Some(errors) = errors {
        return Err(errors);
    }
    let mods = idents.iter();
    let encrypted = crate::encrypted_columns::of_application();
    let encrypted = (!encrypted.is_empty()).then(|| {
        let names = encrypted.iter();
        quote!(.__encrypted_columns(&[#(#names),*]))
    });
    Ok(quote! {
        #( pub mod #mods; )*

        /// Every migration of this directory, for `Migrator::new`.
        #[must_use]
        pub fn all() -> #krate::migrate::Migrations {
            #krate::migrate::Migrations::new() #( #adds )* #encrypted
        }
    })
}
