//! Procedural macros for loco-orm. Applications use them through `loco_orm::prelude`.
//!
//! `#[model]` generates the columns, queries, changesets and relations of one struct; `#[db_enum]`
//! maps a unit enum to a text column.

// Token generators are long by nature.
#![allow(clippy::too_many_lines, clippy::struct_excessive_bools)]

mod args;
mod attached;
mod boxed;
mod encrypted_columns;
mod enums;
mod field_info;
mod field_parse;
mod gen_changes;
mod gen_console;
mod gen_consts;
mod gen_model;
mod gen_module;
mod gen_parts;
mod gen_relations;
mod gen_shape;
#[cfg(test)]
mod inline_fns;
mod model;
mod relation_parse;
mod row;
mod rule_checks;
mod rule_options;
mod secure;
mod shared_clone;
mod static_sql;
mod terminals;

use args::{
    crate_path, crate_tokens, dependent_tokens, int_value, parse_model_args, path_value,
    string_value, Extras, ModelArgs,
};
use enums::{db_enum_impl, sti_enum_impl};
use field_info::{
    bind_at_fn, is_string, opt_u32, parse_validate, FieldInfo, FieldKind, Generate, MorphInfo,
    MorphTarget, PasswordCost, Rule, RuleNames, SecureDigest, Stamp,
};
use field_parse::{
    context_variants, inject_implied_fields, parse_delegated, parse_field, replace_self_type,
    DelegatedDecl,
};
use model::{model_impl, Generator};
use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use relation_parse::{
    composite_fk_key, option_ident, parse_relation, NestedReject, RelationDecl, RelationKind,
};
use row::{derive_row_impl, projection_impl};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, ExprLit, Fields, GenericArgument, Ident, ItemEnum, ItemStruct, Lit,
    Meta, PathArguments, Result, Token, Type, Visibility,
};

/// On an impl or trait: each method taking `db: &E` drops it and returns a `Run`.
///
/// `.await` runs it on the executor in scope, `.on(&e)` on `e`; the method stays as
/// `__in_<name>`. `crate = path` names the ORM crate for the generated code (`::loco_orm` when not given).
#[proc_macro_attribute]
pub fn terminals(args: TokenStream, input: TokenStream) -> TokenStream {
    match terminals::terminals_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Generate the model traits, column and relation constants, the create shape, the
/// changeset setters and the loaded wrapper for a struct.
#[proc_macro_attribute]
pub fn model(args: TokenStream, input: TokenStream) -> TokenStream {
    match model_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// A common table expression as a type.
///
/// `#[cte] struct Ranked { post_id: Id<Post>, rank: i64 }` is a keyless read-only shape model named `ranked` (`#[cte(name = "..")]` renames it) with
/// `Ranked::from(select)` and `Ranked::recursive(base, step)`, both returning a `Query<Ranked>`
/// that carries its `WITH`. The select must return the fields in order, with their types.
#[proc_macro_attribute]
pub fn cte(args: TokenStream, input: TokenStream) -> TokenStream {
    match cte_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// `Clone` for a large type of loco-orm itself, compiled once in this crate rather than in every
/// crate that copies a value.
#[doc(hidden)]
#[proc_macro_derive(SharedClone)]
pub fn derive_shared_clone(input: TokenStream) -> TokenStream {
    match shared_clone::expand(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Compiles an `async fn` in the crate that defines it, and in no crate that awaits it.
/// For the ORM's own functions that run a whole command, not for one a request calls: the
/// future is a box.
#[doc(hidden)]
#[proc_macro_attribute]
pub fn boxed(_arguments: TokenStream, input: TokenStream) -> TokenStream {
    boxed::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Read a raw statement's rows into a struct by column name.
///
/// `#[derive(Row)]` on a struct of named fields implements what `raw::query::<T>(sql)` needs. `Option<T>` fields read a column
/// that can be NULL; `#[row(rename = "total")]` names the column when it is not the field's name.
/// `#[row(crate = loco_rs::orm)]` on the struct names the ORM crate, as on a model.
#[proc_macro_derive(Row, attributes(row))]
pub fn derive_row(input: TokenStream) -> TokenStream {
    match derive_row_impl(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// A named shape of a model's select list.
///
/// `#[projection(Book)]` on a struct whose fields are columns of `Book` of the same name and type (or `#[select(expr)]` for an expression, selected
/// under the field's name as Rails' `select("expr AS name")`), selected with `Book::query().select_as::<Struct>()`.
#[proc_macro_attribute]
pub fn projection(args: TokenStream, input: TokenStream) -> TokenStream {
    match projection_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Map a unit enum to a text column holding the `snake_case` variant name.
#[proc_macro_attribute]
pub fn db_enum(args: TokenStream, input: TokenStream) -> TokenStream {
    match db_enum_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// The closed family of a single-table-inheritance hierarchy.
///
/// One variant per subtype, each holding the subtype's model, named like the variant of the discriminator enum it
/// stands for (`Firm(Firm)` is `Kind::Firm`). `#[sti_enum(base = Company, kind = Kind,
/// column = kind)]`; a variant marked `#[base]` takes the rows whose discriminator is NULL.
#[proc_macro_attribute]
pub fn sti_enum(args: TokenStream, input: TokenStream) -> TokenStream {
    match sti_enum_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Declare the migration modules of a directory and `pub fn all() -> Migrations`; the
/// version is parsed from each module name, and a repeated version does not compile.
#[proc_macro]
pub fn migrations(input: TokenStream) -> TokenStream {
    match migration_list::expand(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

mod migration_list;
mod own_scope;
mod plain_impls;

/// On an `impl Model` block: the methods marked `#[console]` can be called in the console.
///
/// `cargo loco console` then runs `post.publish()`. Calling one that is not marked says to mark it. Without the
/// `console` feature the block is only the methods themselves.
///
/// ```rust,ignore
/// #[console]
/// impl Post {
///     #[console]
///     pub async fn publish(&mut self) -> Result<()> { .. }
/// }
/// ```
#[proc_macro_attribute]
pub fn console(args: TokenStream, input: TokenStream) -> TokenStream {
    match gen_console::expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Rails `scope :published, -> { .. }`.
///
/// On an `impl Model` block, every fn marked `#[scope]` (taking the query first and returning it) becomes a model static (`Post::published()`)
/// and a method of the `PostScopes` extension trait on the query, so scopes chain:
/// `Post::published().recent().limit(5)`. Option: `crate = path`.
#[proc_macro_attribute]
pub fn scopes(args: TokenStream, input: TokenStream) -> TokenStream {
    match scopes::expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Marks a query fn of a `#[scopes]` block as a scope; on its own it is an error.
#[proc_macro_attribute]
pub fn scope(_args: TokenStream, item: TokenStream) -> TokenStream {
    scopes::lone(&item.into()).into()
}

mod scopes;

/// `#[cte]` options: `name = ".."` (the common table's name) and `crate = path`.
fn cte_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let item: ItemStruct = syn::parse2(input.clone())?;
    let mut name = snake_case(&item.ident.unraw().to_string());
    let mut krate: Option<syn::Path> = None;
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    for meta in metas {
        match &meta {
            Meta::NameValue(pair) if pair.path.is_ident("name") => {
                name = string_value(&pair.value)?;
            }
            Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                krate = Some(crate_path(&pair.value)?);
            }
            other => {
                return Err(Error::new(
                    other.span(),
                    "unknown `#[cte]` option; expected `name = \"..\"` or `crate = path`",
                ))
            }
        }
    }
    let k = crate_tokens(krate.as_ref());
    let crate_arg = krate.as_ref().map(|path| quote!(, crate = #path));
    let model_args = quote!(table_name = #name, view #crate_arg);
    let model = model_impl(model_args, input)?;
    let ident = &item.ident;
    let p = quote!(#k::__private);
    Ok(quote! {
        #model
        impl #ident {
            /// The select as this common table: `WITH "name" (..) AS (select) SELECT .. FROM "name"`.
            #[must_use]
            pub fn from<S, R>(select: #k::Select<S, R>) -> #k::Query<Self>
            where
                R: #p::SameRows<<Self as #p::Shaped>::Row>,
            {
                #k::Query::<Self>::cte(select)
            }

            /// `WITH RECURSIVE`: `base`, then `UNION ALL` what `step` selects from the table so far.
            pub fn recursive<S, S2, F>(base: #k::Select<S, <Self as #p::Shaped>::Row>, step: F) -> #k::Query<Self>
            where
                F: ::core::ops::FnOnce(#k::Query<Self>) -> #k::Select<S2, <Self as #p::Shaped>::Row>,
            {
                #k::Query::<Self>::recursive_cte(base, step)
            }
        }
    })
}

// ---------------------------------------------------------------------------
// names

/// The module `#[model]` generates for a model written as a path: `crate::post::Post`
/// gives `crate::post::post`, `Post` gives `post`.
fn module_of(model: &Type) -> Option<Tokens> {
    let Type::Path(path) = model else {
        return None;
    };
    let mut path = path.path.clone();
    let last = path.segments.last_mut()?;
    last.ident = format_ident!("{}", snake_case(&last.ident.unraw().to_string()));
    last.arguments = syn::PathArguments::None;
    // The model's own module has the relations as items, so a bare `profile` there would
    // be the relation `post::profile`: reach the target module from the parent scope.
    let rooted = path.leading_colon.is_some()
        || path.segments.first().is_some_and(|first| {
            matches!(first.ident.to_string().as_str(), "crate" | "super" | "self")
        });
    Some(if rooted {
        quote!(#path)
    } else {
        quote!(super::#path)
    })
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// A relation name as the `u64` const generic of `RelOf` (FNV-1a), so a `through` can name
/// the type of its `source` relation on the join model.
fn rel_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Active Support's `singularize`, whole-string as Rails applies it: the name a
/// `has_many … through` looks for on the join model when `source` is not written, the
/// relation's name, singular (`tags` reads `tag`).
fn singular(name: &str) -> String {
    loco_inflector::singularize(name)
}

/// Active Support's `pluralize`: the table of a model (`Diagnosis` is `diagnoses`).
fn pluralize(snake: &str) -> String {
    loco_inflector::pluralize(snake)
}

fn type_text(ty: &Type) -> String {
    let text = ty.to_token_stream().to_string().replace(' ', "");
    // `Timestamp` is an alias; diagnostics name what it stands for.
    if text == "Timestamp" {
        "DateTime<Utc>".to_string()
    } else {
        text
    }
}

/// The type is `Timestamp` (or the `DateTime<Utc>` it stands for), by its last path
/// segment.
fn is_naive_datetime(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    path.path
        .segments
        .last()
        .is_some_and(|last| last.ident == "NaiveDateTime" && last.arguments.is_empty())
}

fn is_date(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    path.path
        .segments
        .last()
        .is_some_and(|last| last.ident == "Date" || last.ident == "NaiveDate")
}

fn is_integer(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    path.path
        .segments
        .last()
        .is_some_and(|last| last.ident == "i32" || last.ident == "i64")
}

fn is_timestamp(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    let Some(last) = path.path.segments.last() else {
        return false;
    };
    if last.ident == "Timestamp" {
        return last.arguments.is_empty();
    }
    last.ident == "DateTime"
        && last
            .arguments
            .to_token_stream()
            .to_string()
            .replace(' ', "")
            == "<Utc>"
}

fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    if path.qself.is_some() {
        return None;
    }
    let last = path.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    if args.args.len() != 1 {
        return None;
    }
    match args.args.first()? {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    }
}

fn last_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn is_numeric(ty: &Type) -> bool {
    matches!(
        last_ident(ty).as_deref(),
        Some("i16" | "i32" | "i64" | "f32" | "f64" | "Decimal")
    )
}

/// Names a field may not have because a model verb or a generated item uses them.
const RESERVED: &[&str] = &[
    "new",
    "query",
    "filter",
    "none",
    "all",
    "find",
    "find_by",
    "find_many",
    "first",
    "last",
    "sole",
    "exists",
    "paginate",
    "ids",
    "count",
    "change",
    "delete",
    "reload",
    "related",
    "key",
    "create",
    "update",
    "into_model",
    // The rest of what `Model`, `Keyed`, `Record` and `Writable` put on a model as `Post::verb`
    //: a relation of that name would shadow the verb.
    "becomes",
    "becomes_as",
    "unscoped",
    "touch",
    "touch_columns",
    "reload_unscoped",
    "assoc",
    "insert_select",
    "query_constraints_list",
];

// ---------------------------------------------------------------------------
// parsing

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    fn expand(args: &str, item: &str) -> String {
        let args: Tokens = args.parse().unwrap();
        let item: Tokens = item.parse().unwrap();
        model_impl(args, item).unwrap().to_string()
    }

    const POST: &str = "pub struct Post { pub id: Id<Post>, \
        #[column(generate = Uuid::new_v4)] pub pid: Uuid, \
        #[validate(email, length(minimum = 1, message = \"x\"))] pub title: String }";

    /// `#[model(crate = ..)]`: the generated code names the ORM only through the given path.
    #[test]
    fn crate_path_replaces_every_loco_orm() {
        let out = expand("crate = my_reexport::orm", POST);
        assert!(!out.contains("loco_orm"), "{out}");
        assert!(out.contains("my_reexport :: orm"));
        let default = expand("", POST);
        assert!(default.contains(":: loco_orm"));
    }

    /// The compiled code that drops a value depends on the span of its type. One the macro makes
    /// moves with every edit of `#[model(..)]`, and everything that drops the value with it.
    #[test]
    fn a_struct_with_fields_is_spanned_in_the_source() {
        let item = format!("\n\n\n#[has_many(comments: Comment)]\n{POST}");
        let out = model_impl("callbacks".parse().unwrap(), item.parse().unwrap()).unwrap();
        let mut checked = Vec::new();
        for item in syn::parse2::<syn::File>(out).unwrap().items {
            let syn::Item::Struct(item) = item else {
                continue;
            };
            if item.fields.is_empty() {
                continue;
            }
            let end = match &item.fields {
                syn::Fields::Named(fields) => fields.brace_token.span.close(),
                syn::Fields::Unnamed(fields) => fields.paren_token.span.close(),
                syn::Fields::Unit => unreachable!(),
            };
            let mut spans = vec![item.struct_token.span, item.ident.span(), end];
            spans.extend(item.semi_token.map(|semi| semi.span));
            spans.extend(item.generics.gt_token.map(|gt| gt.span));
            for span in spans {
                // A span the macro makes is at the start of the file.
                assert!(
                    span.start().line > 3,
                    "{} is spanned by the macro",
                    item.ident
                );
            }
            checked.push(item.ident.to_string());
        }
        for name in [
            "Post",
            "PostChangeset",
            "LoadedPost",
            "NewPost",
            "PostChanges",
        ] {
            assert!(checked.iter().any(|have| have == name), "{checked:?}");
        }
    }

    /// What a relation needs beyond its own facts is written once in the ORM, not per relation.
    #[test]
    fn a_relation_adds_few_impls() {
        let impls = |relations: &str| {
            expand(
                "",
                &format!("{relations} pub struct Post {{ pub id: Id<Post> }}"),
            )
            .split_whitespace()
            .filter(|word| *word == "impl")
            .count()
        };
        let (none, one) = (impls(""), impls("#[has_many(comments: Comment)]"));
        assert!(one - none <= 8, "{} impls for a relation", one - none);
    }

    /// What a column does by its type is written once in the ORM: a column adds its names and
    /// types to a model, not the bodies that use them.
    #[test]
    fn a_column_adds_few_tokens() {
        let words = |columns: &str| {
            expand(
                "",
                &format!("pub struct Post {{ pub id: Id<Post>, {columns} }}"),
            )
            .split_whitespace()
            .count()
        };
        let one = words("pub title: String,");
        let two = words("pub title: String, pub body: String,");
        assert!(two - one <= 340, "{} tokens for a column", two - one);
    }

    /// What every model does with the database is written in the ORM. A model whose rules and
    /// relations ask it nothing has no function over an executor and no `async` body: each would
    /// be type-checked and laid out again in every model.
    #[test]
    fn a_plain_model_holds_no_async_body() {
        for (args, key) in [
            ("timestamps", "pub id: Id<Post>,"),
            ("primary_key = none", ""),
            ("primary_key = none, join_hooks", ""),
        ] {
            let out = expand(
                args,
                &format!(
                    "#[belongs_to(author: Author)] pub struct Post {{ {key} \
                     #[validate(presence)] pub title: String }}"
                ),
            );
            for word in ["async", "Executor"] {
                assert!(
                    !out.split_whitespace().any(|w| w == word),
                    "`{word}` in #[model({args})]"
                );
            }
        }
    }

    /// The same for the attributes a generated model writes on its fields, and for a model with
    /// relations, a lock and a password.
    #[test]
    fn crate_path_replaces_loco_orm_in_field_attributes() {
        for field in [
            "#[column(decimal(19, 4))] pub f: Decimal",
            "#[column(decimal(19, 4))] pub f: Option<Decimal>",
            "#[column(precision = 0)] pub f: Timestamp",
            "#[column(precision = 0)] pub f: Option<Timestamp>",
            "#[column(char = 3)] pub f: String",
            "#[column(char = 3)] pub f: Option<String>",
            "#[column(normalize = squish)] pub f: String",
            "#[column(secure_token)] pub f: String",
            "#[lock_version] pub f: i32",
            "#[soft_delete] pub f: Option<Timestamp>",
            "#[timestamp(created)] pub f: Timestamp",
            "#[validate(presence, numericality(greater_than = 0))] pub f: Decimal",
            "#[param(skip)] pub f: String",
            "#[transient] pub f: String",
            "pub f: Json<Value>",
        ] {
            let item = format!(
                "#[belongs_to(owner: Owner, foreign_key = owner_id)] \
                 #[has_many(parts: Part, foreign_key = post_id, dependent = delete)] \
                 pub struct Post {{ pub id: Id<Post>, pub owner_id: Id<Owner>, {field} }}"
            );
            let out = expand("crate = my_reexport::orm, params, callbacks", &item);
            assert!(!out.contains("loco_orm"), "{field}: {out}");
        }
    }

    /// A model of many parts: relations, scopes, a lock, soft deletion, enums, a password.
    const RICH: &str = "#[belongs_to(owner: Owner, foreign_key = owner_id)] \
        #[has_many(parts: Part, foreign_key = post_id, dependent = delete)] \
        #[has_many(tags: Tag, through = parts)] \
        #[has_one(cover: Cover, foreign_key = post_id)] \
        #[has_secure_password] \
        pub struct Post { pub id: Id<Post>, pub owner_id: Id<Owner>, \
        #[column(decimal(19, 4))] pub price: Decimal, #[column(char = 3)] pub code: Option<String>, \
        #[column(normalize = squish)] pub title: String, #[column(secure_token)] pub token: String, \
        #[validate(email, length(minimum = 1), on = publish)] pub email: String, \
        #[lock_version] pub version: i32, #[soft_delete] pub gone_at: Option<Timestamp>, \
        #[transient] pub note: String }";

    /// A generated function that is not `#[inline]` is a root of the model's crate: it is compiled
    /// on every build, called or not.
    #[test]
    fn every_generated_function_is_inline() {
        for (args, item) in [
            ("", POST),
            ("params, callbacks, timestamps, to_param = title", RICH),
        ] {
            let out: Tokens = expand(args, item).parse().unwrap();
            assert_eq!(out.to_string(), inline_fns::inline_fns(out).to_string());
        }
    }

    /// An `impl` beside the user's own is numbered after them, so writing one more would make an
    /// incremental build take every generated one for new. A derive's is always beside its struct.
    #[test]
    fn no_generated_impl_is_beside_the_users_own() {
        let mut outs = vec![
            expand("", POST),
            expand("params, callbacks, timestamps, to_param = title", RICH),
        ];
        let block = |mark: &str| -> Tokens {
            format!(
                "impl Post {{ {mark} fn live(q: ModelQuery<Post>) -> ModelQuery<Post> {{ q }} }}"
            )
            .parse()
            .unwrap()
        };
        outs.push(
            scopes::expand(Tokens::new(), block("#[scope]"))
                .unwrap()
                .to_string(),
        );
        outs.push(
            gen_console::expand(Tokens::new(), block(""))
                .unwrap()
                .to_string(),
        );
        let status = "pub enum Status { Draft, Live }".parse().unwrap();
        outs.push(db_enum_impl(Tokens::new(), status).unwrap().to_string());
        for out in &outs {
            let file: syn::File = syn::parse_str(out).unwrap();
            for item in &file.items {
                let text = quote!(#item).to_string();
                assert!(
                    !matches!(item, syn::Item::Impl(_) | syn::Item::Macro(_)),
                    "{text}"
                );
                let syn::Item::Struct(item) = item else {
                    continue;
                };
                for word in ["Clone", "Debug", "Default", "PartialEq"] {
                    let derives = item.attrs.iter().filter(|a| a.path().is_ident("derive"));
                    let mut words = derives.map(|a| quote!(#a).to_string());
                    assert!(!words.any(|w| w.contains(word)), "{word} of {}", item.ident);
                }
            }
        }
    }

    /// Wrapping the finders is part of the one expansion. An attribute left in the output sends the
    /// block through the compiler and back once more for every model, on every build.
    #[test]
    fn no_generated_block_is_expanded_again() {
        for (args, item) in [
            ("", POST),
            ("params, callbacks, timestamps, to_param = title", RICH),
        ] {
            let out = expand(args, item);
            assert!(!out.contains(":: terminals"), "{out}");
        }
        let out = enums::db_enum_impl(
            Tokens::new(),
            "pub enum Status { Draft, Live }".parse().unwrap(),
        )
        .unwrap()
        .to_string();
        assert!(!out.contains(":: terminals"), "{out}");
    }

    /// The generated code names the ORM through its two imports. Spelled in full, the path was a
    /// third of the tokens the compiler reads for a model on every build.
    #[test]
    fn a_plain_model_spells_the_crate_path_in_its_imports_only() {
        let out = expand(
            "params, callbacks",
            "#[belongs_to(owner: Owner, foreign_key = owner_id)] \
             #[has_many(parts: Part, foreign_key = post_id)] \
             pub struct Post { pub id: Id<Post>, pub owner_id: Id<Owner>, pub title: String }",
        );
        assert!(out.contains("use :: loco_orm :: __private as __post_private"));
        assert_eq!(out.matches("loco_orm").count(), 2, "{out}");
    }

    #[test]
    fn a_named_row_takes_a_crate_path() {
        let out = row::derive_row_impl(
            "#[row(crate = my_reexport::orm)] pub struct Line { pub title: String }"
                .parse()
                .unwrap(),
        )
        .unwrap()
        .to_string();
        assert!(!out.contains("loco_orm"), "{out}");
        assert!(out.contains("my_reexport :: orm :: raw :: FromRow"));
    }

    /// What `#[model(args)]` makes of `item`, or its error.
    fn made(args: &str, item: &str) -> std::result::Result<String, String> {
        let args: Tokens = args.parse().unwrap();
        let item: Tokens = item.parse().unwrap();
        model_impl(args, item)
            .map(|out| out.to_string())
            .map_err(|error| error.to_string())
    }

    /// An option that changes nothing in what is generated does nothing: it must be refused.
    #[test]
    fn every_option_does_something_or_is_refused() {
        let used = |what: &str, without: (&str, &str), with: (&str, &str)| {
            let base = made(without.0, without.1).unwrap_or_else(|e| panic!("{what}: {e}"));
            if let Ok(out) = made(with.0, with.1) {
                assert_ne!(base, out, "{what} is accepted and does nothing");
            }
        };
        let item = "#[belongs_to(owner: Owner)] pub struct Post { pub id: Id<Post>, \
            pub shop_id: Id<Shop>, pub title: String, pub kind: Kind, pub created_at: Timestamp }";
        for option in [
            "table_name = \"x\"",
            "database = \"x\"",
            "table_prefix = \"x\"",
            "table_suffix = \"x\"",
            "singular",
            "view",
            "sti(column = kind)",
            "sti(column = kind, kinds = [Kind::A])",
            "callbacks",
            "inspect",
            "wire",
            "enumerate_columns",
            "select_star",
            "alias_attribute(name = \"title\")",
            "cache_versioning",
            "collection_cache_versioning",
            "cache_timestamp_format = number",
            "ignored_columns",
            "ignored_columns = [\"x\"]",
            "cache_key = \"x\"",
            "param_delimiter = \"_\"",
            "model_name = \"X\"",
            "to_param = title",
            "crate = x::y",
            "params",
            "join_hooks",
            "destroy_async_batch_size = 10",
            "strict_loading_mode = \"n_plus_one_only\"",
            "strict_loading_by_default",
            "lock_optimistically = false",
            "filter_attributes",
            "filter_attributes = [X]",
            "default_scope = f",
            "default_scope_all_queries = f",
            "default_load = [owner]",
            "default_eager_load = [owner]",
            "timestamps",
            "record_timestamps = false",
            "implicit_order_column = [title]",
            "implicit_order_column = [title, none]",
            "primary_key = none",
            "primary_key = (shop_id, id)",
            "query_constraints = (shop_id, id)",
            "contexts = [publish]",
            "validate = f",
            "validate(with = f, on = create)",
        ] {
            used(option, ("", item), (option, item));
        }
        for (base, option) in [
            ("primary_key = none", "join_hooks"),
            (
                "strict_loading_by_default",
                "strict_loading_mode = \"n_plus_one_only\"",
            ),
            ("table_name = \"x\"", "table_prefix = \"y\""),
            ("table_name = \"x\"", "table_suffix = \"y\""),
            ("table_name = \"x\"", "singular"),
            ("table_name = \"x\"", "table_name = \"x\""),
        ] {
            let item = "pub struct Post { pub post_id: Id<Post>, pub title: String }";
            let keyed = item.replace("post_id", "id");
            let item = if base == "primary_key = none" {
                item
            } else {
                &keyed
            };
            used(option, (base, item), (&format!("{base}, {option}"), item));
        }
        let field = |attrs: &str, ty: &str| {
            format!("pub struct Post {{ pub id: Id<Post>, {attrs} pub f: {ty} }}")
        };
        for ty in ["Option<String>", "Decimal", "Option<Timestamp>"] {
            for option in [
                "#[column(default)]",
                "#[column(default_function)]",
                "#[column(stored(a, b))]",
                "#[column(readonly)]",
                "#[column(generated)]",
                "#[column(generate)]",
                "#[column(generate = f)]",
                "#[column(normalize = f)]",
                "#[column(apply_to_nil)]",
                "#[column(secure_password)]",
                "#[column(secure_token)]",
                "#[column(initial = f)]",
                "#[column(precision = 3)]",
                "#[column(name = \"g\")]",
                "#[column(char = 3)]",
                "#[column(char(3))]",
                "#[column(max_len = 3)]",
                "#[column(decimal(5, 2))]",
                "#[column(decimal(5))]",
                "#[transient]",
                "#[transient(decimal)]",
                "#[timestamp(created)]",
                "#[timestamp(none)]",
                "#[lock_version]",
                "#[soft_delete]",
                "#[param(skip)]",
                "#[param(anything)]",
            ] {
                used(
                    option,
                    ("params", &field("", ty)),
                    ("params", &field(option, ty)),
                );
            }
        }
        for (ty, base, option) in [
            (
                "Option<String>",
                "#[column(normalize = f)]",
                "#[column(normalize = f, apply_to_nil)]",
            ),
            (
                "String",
                "#[column(secure_password)]",
                "#[column(secure_password(cost = 5))]",
            ),
            (
                "String",
                "#[column(secure_token)]",
                "#[column(secure_token(initialize))]",
            ),
            (
                "String",
                "#[column(name = \"a\")]",
                "#[column(name = \"b\", name = \"a\")]",
            ),
            (
                "String",
                "#[column(default)]",
                "#[column(default)] #[column(default)]",
            ),
            ("i32", "#[lock_version]", "#[lock_version(x)]"),
            ("Option<Timestamp>", "#[soft_delete]", "#[soft_delete(x)]"),
            ("String", "#[transient]", "#[transient = 3]"),
            (
                "String",
                "#[transient]",
                "#[transient] #[column(initial = f)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, touch)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, no_from)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, scope = f)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, id_text)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, required)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, dependent = delete)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, foreign_type = x)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B, counter_cache = x)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B)] #[column(default)]",
            ),
            (
                "Morph",
                "#[polymorphic(A, B)]",
                "#[polymorphic(A, B)] #[column(readonly)]",
            ),
        ] {
            used(
                option,
                ("params", &field(base, ty)),
                ("params", &field(option, ty)),
            );
        }
        for option in [
            "default",
            "default_function",
            "stored(a)",
            "readonly",
            "generated",
            "generate = f",
            "normalize = f",
            "secure_token",
            "precision = 3",
            "char = 3",
            "decimal(5, 2)",
        ] {
            let option = format!("#[transient] #[column({option})]");
            assert!(made("", &field(&option, "String")).is_err(), "{option}");
        }
        let auto = "pub struct Post { #[primary_key(auto)] pub no: Id<Post> }";
        assert!(made("", auto).is_err());
        for kind in [
            "belongs_to(others: Other",
            "has_one(others: Other",
            "has_many(others: Other",
            "has_and_belongs_to_many(others: Other",
            "has_many(others: Other, through = links",
            "has_one(others: Other, through = links",
            "has_many(others: Other, as = owner",
        ] {
            let relation = |option: &str| {
                format!(
                    "#[has_many(links: Link)] #[{kind}{option})] pub struct Post {{ \
                     pub id: Id<Post>, pub others_id: Id<Other>, pub x: i64, pub y: i64 }}"
                )
            };
            for option in [
                "disable_joins",
                "default = f",
                "optional",
                "required",
                "strict_loading",
                "strict_loading = false",
                "readonly",
                "deprecated",
                "touch",
                "touch = x",
                "foreign_key = x",
                "primary_key = x",
                "scope = f",
                "scope_with = f",
                "scope_on = f",
                "source = x",
                "source_type = X",
                "foreign_type = x",
                "dependent = delete",
                "dependent = nullify",
                "dependent = destroy_async",
                "autosave",
                "validate",
                "validate = false",
                "presence",
                "size(min = 1)",
                "nested",
                "before_add = f",
                "after_remove = f",
                "counter_cache",
                "counter_cache = x",
                "inverse_of = x",
            ] {
                let with = relation(&format!(", {option}"));
                used(
                    &format!("{kind}, {option})"),
                    ("params", &relation("")),
                    ("params", &with),
                );
            }
            for option in ["allow_destroy", "index_errors", "reject_empty", "limit = 3"] {
                let with = relation(&format!(", nested({option})"));
                let without = relation(", nested");
                if made("params", &without).is_ok() {
                    used(
                        &format!("{kind}, nested({option}))"),
                        ("params", &without),
                        ("params", &with),
                    );
                }
            }
        }
    }

    /// Where an option would do nothing, the error names what does.
    #[test]
    fn a_refused_option_says_what_to_write() {
        for (args, item, says) in [
            ("", "pub struct A1 { pub id: Id<A1>, #[column(max_len = 3)] pub f: String }", "limit(n)"),
            ("", "pub struct A1 { pub id: Id<A1>, #[column(char(8))] pub f: String }", "`char = 8`"),
            ("", "pub struct A1 { pub id: Id<A1>, #[timestamp(none)] pub f: Timestamp }", "needs no"),
            ("", "pub struct A1 { pub id: Id<A1>, #[column(apply_to_nil)] pub f: String }", "normalize"),
            ("join_hooks", "pub struct A1 { pub id: Id<A1> }", "`callbacks`"),
            ("singular, table_name = \"x\"", "pub struct A1 { pub id: Id<A1> }", "as written"),
            ("", "#[has_one(b: B1, nested(limit = 2))] pub struct A1 { pub id: Id<A1> }", "takes one"),
            ("", "#[has_many(b: B1, as = c, inverse_of = d)] pub struct A1 { pub id: Id<A1> }", "`as`"),
            ("", "#[belongs_to(b: B1, optional)] pub struct A1 { pub id: Id<A1>, pub b_id: Id<B1> }", "Option"),
            ("", "pub struct A1 { pub id: Id<A1>, #[validate(length(minimum = 1, too_long = \"x\"))] pub f: String }", "does not have"),
            ("", "pub struct A1 { pub id: Id<A1>, #[validate(length(maximum = 1, too_long = \"x\", message = \"y\"))] pub f: String }", "`message`"),
        ] {
            let error = made(args, item).unwrap_err();
            assert!(error.contains(says), "{item}: {error}");
        }
    }

    /// `belongs_to(.., default = f)` fills the key the relation has, named or not.
    #[test]
    fn a_default_parent_fills_the_key_of_any_name() {
        let out = expand("", "#[belongs_to(owner: Owner, default = first_owner)] pub struct Post { pub id: Id<Post> }");
        assert!(out.contains("first_owner (& * __d"), "{out}");
    }

    #[test]
    fn hooks_keyword_names_callbacks() {
        let args: Tokens = "hooks".parse().unwrap();
        let item: Tokens = POST.parse().unwrap();
        let error = model_impl(args, item).unwrap_err().to_string();
        assert!(error.contains("callbacks"), "{error}");
    }

    #[test]
    fn migrations_takes_a_crate_path() {
        let out = migration_list::expand(
            "crate = my_reexport::orm; m20240101_000001_create_posts"
                .parse()
                .unwrap(),
        )
        .unwrap()
        .to_string();
        assert!(!out.contains("loco_orm"), "{out}");
        assert!(out.contains("my_reexport :: orm :: migrate :: Migrations"));
    }

    #[test]
    fn db_enum_takes_a_crate_path() {
        let enum_item = "pub enum Status { Open, Closed }";
        let out = db_enum_impl(
            "crate = my_reexport::orm".parse().unwrap(),
            enum_item.parse().unwrap(),
        )
        .unwrap()
        .to_string();
        assert!(!out.contains("loco_orm"), "{out}");
    }

    #[test]
    fn singular_follows_the_rails_inflector() {
        for (plural, one) in [
            ("tags", "tag"),
            ("categories", "category"),
            ("courses", "course"),
            ("houses", "house"),
            ("responses", "response"),
            ("addresses", "address"),
            ("boxes", "box"),
            ("branches", "branch"),
            ("statuses", "status"),
            ("aliases", "alias"),
            ("buses", "bus"),
            ("sheep", "sheep"),
            ("diagnoses", "diagnosis"),
            ("analyses", "analysis"),
        ] {
            assert_eq!(singular(plural), one, "{plural}");
        }
    }
}
