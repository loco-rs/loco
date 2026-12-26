//! `migrations![m20261202_101500_create_posts, …]`.

use std::path::{Path, PathBuf};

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

/// The directory of the migration files and the file that lists them, when the compiler says
/// where the list is: `src/migrations/` of `src/migrations/mod.rs` or `src/migrations.rs`.
fn place(idents: &Punctuated<Ident, Token![,]>) -> Option<(PathBuf, PathBuf)> {
    if !proc_macro::is_available() {
        return None;
    }
    let file = idents.first()?.span().unwrap().local_file()?;
    let parent = file.parent()?;
    let dir = match file.file_stem()?.to_str()? {
        "mod" | "lib" | "main" => parent.to_path_buf(),
        stem => parent.join(stem),
    };
    Some((dir, file))
}

/// An error for each migration file of `dir` the list leaves out: it would never run. A name
/// that stands anywhere else in `file`, such as in a comment, was left out on purpose. `None`
/// when the listed modules are not all in `dir`: the list is then not this directory's.
fn unlisted(idents: &Punctuated<Ident, Token![,]>, dir: &Path, file: &Path) -> Option<Error> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let is_module =
                path.extension().is_some_and(|e| e == "rs") || path.join("mod.rs").is_file();
            let name = path.file_stem()?.to_str()?.to_owned();
            is_module.then_some(name)
        })
        .collect();
    found.sort();
    if !idents.iter().all(|i| found.iter().any(|f| i == f)) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let mentioned = |name: &str| {
        text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == name)
    };
    let last = idents.last()?.span();
    found
        .iter()
        .filter(|name| {
            syn::parse_str::<Ident>(name).is_ok_and(|ident| version_of(&ident).is_ok())
                && !mentioned(name)
        })
        .map(|name| {
            Error::new(
                last,
                format!(
                    "the migration `{name}` is not listed, so it would never run: add `{name},` \
                     to this list, or name it in a comment here to leave it out"
                ),
            )
        })
        .reduce(|mut all, error| {
            all.combine(error);
            all
        })
}

pub fn expand(input: Tokens) -> Result<Tokens> {
    let List(krate, idents) = syn::parse2(input)?;
    let krate = krate.map_or_else(|| quote!(::loco_orm), |path| quote!(#path));
    let mut seen: Vec<(i64, String, &Ident)> = Vec::new();
    let mut errors: Option<Error> = None;
    let mut adds = Vec::new();
    for ident in &idents {
        let (version, name) = version_of(ident)?;
        // Rails' `DuplicateMigrationVersionError` and `DuplicateMigrationNameError`.
        let same = seen.iter().find_map(|(v, n, first)| {
            if *v == version {
                Some(format!(
                    "migration version {version} is used twice: `{first}` and `{ident}`"
                ))
            } else if *n == name {
                Some(format!(
                    "migration name `{name}` is used twice: `{first}` and `{ident}`; rename one, \
                     its version keeps it applied"
                ))
            } else {
                None
            }
        });
        if let Some(same) = same {
            let error = Error::new(ident.span(), same);
            match &mut errors {
                Some(all) => all.combine(error),
                None => errors = Some(error),
            }
            continue;
        }
        adds.push(quote! { .add(#version, #name, #ident::Migration) });
        seen.push((version, name, ident));
    }
    if let Some(errors) = errors {
        return Err(errors);
    }
    if let Some((dir, file)) = place(&idents)
        && let Some(error) = unlisted(&idents, &dir, &file)
    {
        return Err(error);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_migrations_of_one_name_are_an_error() {
        let error = |list: &str| {
            expand(list.parse().unwrap())
                .map(drop)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            error("m1_add_index, m2_add_index"),
            "migration name `add_index` is used twice: `m1_add_index` and `m2_add_index`; rename \
             one, its version keeps it applied"
        );
        assert!(error("m1_a, m1_b").contains("version 1 is used twice"));
    }

    #[test]
    fn a_file_the_list_leaves_out_is_an_error() {
        let dir = std::env::temp_dir().join(format!("migration_list_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("m3_c")).unwrap();
        let list = dir.join("mod.rs");
        for file in [
            "m1_a.rs",
            "m2_b.rs",
            "m3_c/mod.rs",
            "helpers.rs",
            "m4_d.sql",
        ] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        let idents = |text: &str| {
            syn::parse::Parser::parse_str(Punctuated::<Ident, Token![,]>::parse_terminated, text)
                .unwrap()
        };
        let errors = |listed: &str, file: &str| {
            std::fs::write(&list, file).unwrap();
            unlisted(&idents(listed), &dir, &list)
                .map(|error| error.into_iter().map(|e| e.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            errors("m1_a", "migrations![m1_a]").unwrap(),
            ["m2_b", "m3_c"].map(|name| format!(
                "the migration `{name}` is not listed, so it would never run: add `{name},` to \
                 this list, or name it in a comment here to leave it out"
            ))
        );
        assert!(errors("m1_a, m2_b, m3_c", "migrations![m1_a, m2_b, m3_c]").is_none());
        assert!(errors("m1_a, m2_b", "// not yet: m3_c\nmigrations![m1_a, m2_b]").is_none());
        assert!(errors("m9_elsewhere", "migrations![m9_elsewhere]").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
