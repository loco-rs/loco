//! Procedural macros for loco-orm. Applications use them through `loco_orm::prelude`.
//!
//! `#[model]` generates everything listed in SPEC §2.5 for one struct; `#[db_enum]`
//! maps a unit enum to a text column.

// Token generators are long by nature.
#![allow(clippy::too_many_lines, clippy::struct_excessive_bools)]

mod inflector;
#[cfg(test)]
mod inflector_cases;
mod inline_fns;
mod static_sql;

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, ExprLit, Fields, GenericArgument, Ident, ItemEnum, ItemStruct, Lit,
    Meta, PathArguments, Result, Token, Type, Visibility,
};

/// Generate the model traits, column and relation constants, the create shape, the
/// changeset setters and the loaded wrapper for a struct.
#[proc_macro_attribute]
pub fn model(args: TokenStream, input: TokenStream) -> TokenStream {
    match model_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// A common table expression as a type: `#[cte] struct Ranked { post_id: Id<Post>, rank: i64 }`
/// is a keyless read-only shape model named `ranked` (`#[cte(name = "..")]` renames it) with
/// `Ranked::from(select)` and `Ranked::recursive(base, step)`, both returning a `Query<Ranked>`
/// that carries its `WITH`. The select must return the fields in order, with their types.
#[proc_macro_attribute]
pub fn cte(args: TokenStream, input: TokenStream) -> TokenStream {
    match cte_impl(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Read a raw statement's rows into a struct by column name (D1336): `#[derive(Row)]` on a struct
/// of named fields implements what `raw::query::<T>(sql)` needs. `Option<T>` fields read a column
/// that can be NULL; `#[row(rename = "total")]` names the column when it is not the field's name.
#[proc_macro_derive(Row, attributes(row))]
pub fn derive_row(input: TokenStream) -> TokenStream {
    match derive_row_impl(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// A named shape of a model's select list (D1336): `#[projection(Book)]` on a struct whose fields
/// are columns of `Book` of the same name and type (or `#[select(expr)]` for an expression, selected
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

/// The closed family of a single-table-inheritance hierarchy: one variant per subtype,
/// each holding the subtype's model, named like the variant of the discriminator enum it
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

/// `#[cte]` options: `name = ".."` (the common table's name) and `crate = path`.
fn cte_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let item: ItemStruct = syn::parse2(input.clone())?;
    let mut name = snake_case(&item.ident.unraw().to_string());
    let mut krate: Option<syn::Path> = None;
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    for meta in metas {
        match &meta {
            Meta::NameValue(pair) if pair.path.is_ident("name") => {
                name = string_value(&pair.value)?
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
    let model_args = quote!(table = #name, view #crate_arg);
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

/// Active Support's `singularize` (D1119), whole-string as Rails applies it: the name a
/// `has_many … through` looks for on the join model when `source` is not written, the
/// relation's name, singular (`tags` reads `tag`).
fn singular(name: &str) -> String {
    inflector::singularize(name)
}

/// Active Support's `pluralize` (D1119): the table of a model (`Diagnosis` is `diagnoses`).
fn pluralize(snake: &str) -> String {
    inflector::pluralize(snake)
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

/// Names a field may not have because a model verb or a generated item uses them
/// (SPEC §2.6).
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
    "one",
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
    // (D220): a relation of that name would shadow the verb.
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

struct ModelArgs {
    table: Option<String>,
    /// `#[model(view)]`: read-only; keyed only by an explicit `#[key]`.
    view: bool,
    /// `#[model(key = none)]`: a writable table without a key.
    keyless: bool,
    /// `key = (a, b)`: the fields of a composite primary key, in key order.
    composite: Vec<Ident>,
    /// `query_constraints = (a, b)`: the fields a row is addressed by for `update`, `reload`,
    /// `delete` and `destroy` when that is not its key (D251).
    constraints: Vec<Ident>,
    /// `#[model(callbacks)]`: the application provides `impl Callbacks for Model` (SPEC §6.9).
    callbacks: bool,
    /// `#[model(inspect)]`: the application provides `impl Inspect for Model` (D3601).
    inspect: bool,
    /// `#[model(wire)]`: the record can be rebuilt from named column values (`Model::__from_named`), as the wire
    /// formats (MessagePack, Rails' YAML) need.
    wire: bool,
    /// `#[model(enumerate_columns)]`: `to_sql` lists every column, not `"table".*` (Rails
    /// `enumerate_columns_in_select_statements`).
    enumerate_columns: bool,
    /// `#[model(select_star)]`: a read selects `"table".*`, and a column the table no longer has
    /// reads as NULL (Rails' cached columns after `remove_column`).
    select_star: bool,
    /// `#[model(alias_attribute(new_name = "name"))]`: Rails `alias_attribute :new_name, :name`.
    aliases: Vec<(String, String)>,
    /// `#[model(table_prefix = "..", table_suffix = "..", singular)]`: Rails `table_name_prefix`,
    /// `table_name_suffix` and `pluralize_table_names = false`, fixed at the macro. They shape the
    /// derived table name only; an explicit `table = ".."` is used as written.
    table_prefix: Option<String>,
    table_suffix: Option<String>,
    singular: bool,
    /// The path of the ORM crate (`crate = loco_rs::orm`), `::loco_orm` when not given.
    krate: Option<syn::Path>,
    /// `#[model(default_scope = f)]` and `default_scope_all_queries = f`, in the order
    /// written; the flag is `all_queries` (D109).
    scopes: Vec<(Expr, bool)>,
    /// `#[model(default_load = [a, b])]`: relations every `Model::query()` loads (D246).
    default_load: Vec<Ident>,
    /// `#[model(default_eager_load = [a, b])]`: relations every `Model::query()` reads from its own
    /// statement's `LEFT JOIN` (Rails `default_scope { includes(..).references(..) }`, D1340).
    default_eager: Vec<Ident>,
    /// `#[model(strict_loading_by_default)]` (Rails `self.strict_loading_by_default = true`, D1345).
    strict_by_default: bool,
    /// `#[model(strict_loading_mode = "n_plus_one_only")]` (Rails `self.strict_loading_mode`, D2114).
    n_plus_one: bool,
    /// `#[model(params)]`: generate `<Model>Params`, the serde shape nested attributes take (D124).
    params: bool,
    /// `#[model(join_hooks)]`: a keyless join model runs `JoinHooks::after_destroy` on each row an association removes (D2808).
    join_hooks: bool,
    /// `#[model(implicit_order = [a, b])]` / `[a, none]` (D162): the columns `first` and `last`
    /// order by before the key; a trailing `none` leaves the key out.
    implicit: Vec<Ident>,
    implicit_only: bool,
    /// `#[model(record_timestamps = false)]`: the managed timestamps are not set unless a write asks.
    no_record_timestamps: bool,
    /// `#[model(database = "name")]`: the base (database) this model's queries route to.
    database: Option<String>,
    /// `#[model(timestamps)]` (D1971): injects `created_at` / `updated_at` unless listed.
    timestamps: bool,
    /// `#[model(validate = f)]` / `validate(with = f, on = ..)` (D221): model-level validators in
    /// the order written, each with the contexts it runs in (empty: every context).
    validators: Vec<(syn::Path, Vec<Ident>)>,
    /// `#[model(sti(column = field, kinds = [E::A, E::B]))]`: a single-table-inheritance
    /// subtype (D116).
    sti: Option<StiArgs>,
    /// `#[model(filter_attributes = [..])]` (D254): the model's own `filter_attributes`.
    filter: Option<Vec<Expr>>,
    /// `#[model(filter_attributes)]` or `filter_attributes = [..]`: `Debug` is generated to redact
    /// (D254, opt-in: any other model keeps the derived `Debug`).
    filter_debug: bool,
    /// Cache keys, `to_param` and the param delimiter (D255).
    extras: Extras,
}

/// `#[model(cache_versioning, collection_cache_versioning, cache_timestamp_format = f, cache_key = "..",
/// to_param = field, param_delimiter = "..")]` (D255): Rails' class attributes of
/// `ActiveRecord::Integration`, fixed per model.
#[derive(Default, Clone)]
struct Extras {
    cache_versioning: bool,
    collection_cache_versioning: bool,
    cache_format: Option<Ident>,
    cache_key: Option<String>,
    /// `#[model(ignored_columns)]` (Rails `self.ignored_columns = [..]`): the struct leaves out
    /// columns the table has, so Rails' `to_sql` lists the columns instead of `"t".*`.
    ignored_columns: bool,
    /// The names listed in `ignored_columns = [..]`, for reflection.
    ignored_names: Vec<String>,
    to_param: Option<Ident>,
    param_delimiter: Option<String>,
}

/// A subtype's discriminator field and the kinds it covers: its own (the first) and its
/// descendants'.
struct StiArgs {
    column: Ident,
    kinds: Vec<Expr>,
    /// `within = [Base, Parent]`: the models a query of this subtype may be `widen`ed to.
    within: Vec<syn::Path>,
    /// `base = Product`: the root of the hierarchy, whose name a polymorphic reference to this
    /// subtype stores (Rails `polymorphic_name` is the `base_class` name, so `book.reviews`
    /// asks for `reviewable_type = 'Product'`).
    base: Option<syn::Path>,
    /// `default = Kind::A` on the base: the kind a new row starts with when the create names no
    /// discriminator (Rails' `inheritance_column` default, D455).
    default: Option<Expr>,
}

fn parse_sti(list: &syn::MetaList) -> Result<StiArgs> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut column = None;
    let mut kinds = Vec::new();
    let mut within = Vec::new();
    let mut base = None;
    let mut default = None;
    for meta in metas {
        match &meta {
            Meta::NameValue(pair) if pair.path.is_ident("base") => {
                let Expr::Path(path) = &pair.value else {
                    return Err(Error::new(pair.value.span(), "`base = Product`"));
                };
                base = Some(path.path.clone());
            }
            Meta::NameValue(pair) if pair.path.is_ident("default") => {
                default = Some(pair.value.clone());
            }
            Meta::NameValue(pair) if pair.path.is_ident("within") => {
                let Expr::Array(array) = &pair.value else {
                    return Err(Error::new(pair.value.span(), "`within = [Base, Parent]`"));
                };
                for elem in &array.elems {
                    let Expr::Path(path) = elem else {
                        return Err(Error::new(elem.span(), "`within` lists model types"));
                    };
                    within.push(path.path.clone());
                }
            }
            Meta::NameValue(pair) if pair.path.is_ident("column") => {
                let Expr::Path(path) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`column` names the discriminator field",
                    ));
                };
                column = path.path.get_ident().cloned();
            }
            Meta::NameValue(pair) if pair.path.is_ident("kinds") => {
                let Expr::Array(array) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`kinds = [Kind::A, Kind::B]`",
                    ));
                };
                kinds = array.elems.iter().cloned().collect();
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "expected `column = field`, `kinds = [Kind::A, ..]` or `default = Kind::A`",
                ));
            }
        }
    }
    // No `kinds`: the base model of the hierarchy, whose `becomes_as` clears the column.
    match column {
        Some(column) => {
            if let (Some(default), false) = (&default, kinds.is_empty()) {
                return Err(Error::new(
                    default.span(),
                    "`default = ..` belongs to the base of the hierarchy (no `kinds`)",
                ));
            }
            Ok(StiArgs {
                column,
                kinds,
                within,
                base,
                default,
            })
        }
        None => Err(Error::new(list.span(), "`sti(..)` needs `column = field`")),
    }
}

/// `dependent: ..` as an `Option<Dependent>`; any other word than `delete`, `delete_all` and
/// `nullify` is `other`.
fn dependent_tokens(p: &Tokens, dependent: Option<&Ident>, other: &str) -> Tokens {
    let restrict_word = other;
    let other = Ident::new(other, Span::call_site());
    match dependent.map(ToString::to_string).as_deref() {
        Some("delete") => quote!(::core::option::Option::Some(#p::Dependent::Delete)),
        Some("delete_all") => quote!(::core::option::Option::Some(#p::Dependent::DeleteAll)),
        Some("nullify") => quote!(::core::option::Option::Some(#p::Dependent::Nullify)),
        Some("restrict_with_error") if restrict_word == "Restrict" => {
            quote!(::core::option::Option::Some(#p::Dependent::RestrictWithError))
        }
        Some("restrict_with_exception") if restrict_word == "Restrict" => {
            quote!(::core::option::Option::Some(#p::Dependent::RestrictWithException))
        }
        Some("destroy_async") if restrict_word == "Restrict" => {
            quote!(::core::option::Option::Some(#p::Dependent::DestroyAsync))
        }
        Some(_) => quote!(::core::option::Option::Some(#p::Dependent::#other)),
        None => quote!(::core::option::Option::None),
    }
}

/// `crate = loco_rs::orm`: where the ORM crate is reachable from the application.
fn crate_path(value: &Expr) -> Result<syn::Path> {
    match value {
        Expr::Path(path) => Ok(path.path.clone()),
        other => Err(Error::new(
            other.span(),
            "`crate` takes a path, for example `crate = loco_rs::orm`",
        )),
    }
}

/// The path as a prefix for generated code; `::loco_orm` when none was given.
fn crate_tokens(path: Option<&syn::Path>) -> Tokens {
    path.map_or_else(|| quote!(::loco_orm), |path| quote!(#path))
}

fn string_value(expr: &Expr) -> Result<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Ok(text.value()),
        other => Err(Error::new(other.span(), "expected a string literal")),
    }
}

/// `validate(with = f, on = create)`, `validate(with = f, on = [create, special])` (D221).
fn parse_model_validator(list: &syn::MetaList) -> Result<(syn::Path, Vec<Ident>)> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut with = None;
    let mut contexts = Vec::new();
    for meta in &metas {
        let Meta::NameValue(pair) = meta else {
            return Err(Error::new(
                meta.span(),
                "expected `with = f` or `on = context`",
            ));
        };
        if pair.path.is_ident("with") {
            let Expr::Path(path) = &pair.value else {
                return Err(Error::new(
                    pair.value.span(),
                    "`with` takes a function path",
                ));
            };
            with = Some(path.path.clone());
        } else if pair.path.is_ident("on") {
            let names: Vec<&Expr> = match &pair.value {
                Expr::Array(array) => array.elems.iter().collect(),
                other => vec![other],
            };
            for name in names {
                let id = match name {
                    Expr::Path(path) => path.path.get_ident(),
                    _ => None,
                };
                let Some(id) = id else {
                    return Err(Error::new(
                        name.span(),
                        "expected a context name such as `create`",
                    ));
                };
                contexts.push(context_variant(id));
            }
        } else {
            return Err(Error::new(
                pair.path.span(),
                "`#[model(validate(..))]` takes `with = f` and `on = ..`",
            ));
        }
    }
    let Some(with) = with else {
        return Err(Error::new(list.span(), "`validate(..)` needs `with = f`"));
    };
    Ok((with, contexts))
}

fn parse_model_args(args: Tokens) -> Result<ModelArgs> {
    let mut out = ModelArgs {
        table: None,
        view: false,
        keyless: false,
        composite: Vec::new(),
        constraints: Vec::new(),
        callbacks: false,
        inspect: false,
        wire: false,
        enumerate_columns: false,
        select_star: false,
        aliases: Vec::new(),
        table_prefix: None,
        table_suffix: None,
        singular: false,
        krate: None,
        scopes: Vec::new(),
        default_load: Vec::new(),
        default_eager: Vec::new(),
        strict_by_default: false,
        n_plus_one: false,
        params: false,
        join_hooks: false,
        implicit: Vec::new(),
        implicit_only: false,
        no_record_timestamps: false,
        database: None,
        timestamps: false,
        validators: Vec::new(),
        sti: None,
        filter: None,
        filter_debug: false,
        extras: Extras::default(),
    };
    if args.is_empty() {
        return Ok(out);
    }
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    for meta in metas {
        let name = meta
            .path()
            .get_ident()
            .map(std::string::ToString::to_string)
            .unwrap_or_default();
        match (name.as_str(), &meta) {
            ("table", Meta::NameValue(pair)) => out.table = Some(string_value(&pair.value)?),
            ("database", Meta::NameValue(pair)) => out.database = Some(string_value(&pair.value)?),
            ("table_prefix", Meta::NameValue(pair)) => {
                out.table_prefix = Some(string_value(&pair.value)?);
            }
            ("table_suffix", Meta::NameValue(pair)) => {
                out.table_suffix = Some(string_value(&pair.value)?);
            }
            ("singular", Meta::Path(_)) => out.singular = true,
            ("view", Meta::Path(_)) => out.view = true,
            ("sti", Meta::List(list)) => out.sti = Some(parse_sti(list)?),
            ("callbacks", Meta::Path(_)) => out.callbacks = true,
            ("inspect", Meta::Path(_)) => out.inspect = true,
            ("wire", Meta::Path(_)) => out.wire = true,
            ("enumerate_columns", Meta::Path(_)) => out.enumerate_columns = true,
            ("select_star", Meta::Path(_)) => out.select_star = true,
            ("alias_attribute", Meta::List(list)) => {
                let pairs =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                for pair in pairs {
                    let Meta::NameValue(pair) = &pair else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `alias_attribute(new_name = \"column\")`",
                        ));
                    };
                    let alias = pair
                        .path
                        .get_ident()
                        .map(std::string::ToString::to_string)
                        .unwrap_or_default();
                    out.aliases.push((alias, string_value(&pair.value)?));
                }
            }
            ("cache_versioning", Meta::Path(_)) => out.extras.cache_versioning = true,
            ("collection_cache_versioning", Meta::Path(_)) => {
                out.extras.collection_cache_versioning = true;
            }
            ("cache_timestamp_format", Meta::NameValue(pair)) => match &pair.value {
                Expr::Path(path)
                    if ["usec", "number", "nsec", "db"]
                        .iter()
                        .any(|f| path.path.is_ident(f)) =>
                {
                    out.extras.cache_format = path.path.get_ident().cloned();
                }
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`cache_timestamp_format` is `usec`, `number`, `nsec` or `db`",
                    ))
                }
            },
            ("ignored_columns", Meta::Path(_)) => out.extras.ignored_columns = true,
            ("ignored_columns", Meta::NameValue(pair)) => {
                let Expr::Array(list) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`ignored_columns = [\"first_name\", ..]`",
                    ));
                };
                out.extras.ignored_columns = true;
                for elem in &list.elems {
                    out.extras.ignored_names.push(string_value(elem)?);
                }
            }
            ("cache_key", Meta::NameValue(pair)) => {
                out.extras.cache_key = Some(string_value(&pair.value)?);
            }
            ("param_delimiter", Meta::NameValue(pair)) => {
                out.extras.param_delimiter = Some(string_value(&pair.value)?);
            }
            ("to_param", Meta::NameValue(pair)) => match &pair.value {
                Expr::Path(path) if path.path.get_ident().is_some() => {
                    out.extras.to_param = path.path.get_ident().cloned();
                }
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`to_param` names a `String` field: `#[model(to_param = name)]`",
                    ))
                }
            },
            ("hooks", Meta::Path(_)) => {
                return Err(Error::new(
                    meta.span(),
                    "`#[model(hooks)]` is now `#[model(callbacks)]` (and `impl Callbacks for Model`)",
                ));
            }
            ("crate", Meta::NameValue(pair)) => out.krate = Some(crate_path(&pair.value)?),
            ("params", Meta::Path(_)) => out.params = true,
            ("join_hooks", Meta::Path(_)) => out.join_hooks = true,
            ("strict_loading_mode", Meta::NameValue(pair)) => match &pair.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(mode),
                    ..
                }) if mode.value() == "n_plus_one_only" => out.n_plus_one = true,
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(mode),
                    ..
                }) if mode.value() == "all" => out.n_plus_one = false,
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`strict_loading_mode` takes \"all\" or \"n_plus_one_only\"",
                    ))
                }
            },
            ("strict_loading_by_default", Meta::Path(_)) => out.strict_by_default = true,
            ("strict_loading_by_default", Meta::NameValue(pair)) => match &pair.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(b),
                    ..
                }) => out.strict_by_default = b.value,
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`strict_loading_by_default` takes `true` or `false`",
                    ))
                }
            },
            // Bare: redact with the process-wide default (`loco_orm::filter::set_default`).
            ("filter_attributes", Meta::Path(_)) => out.filter_debug = true,
            ("filter_attributes", Meta::NameValue(pair)) => {
                out.filter_debug = true;
                let Expr::Array(list) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`filter_attributes` takes a list of `AttrFilter`s: `filter_attributes = [AttrFilter::name_contains(\"token\")]`; `[]` filters nothing",
                    ));
                };
                out.filter = Some(list.elems.iter().cloned().collect());
            }
            ("default_scope" | "default_scope_all_queries", Meta::NameValue(pair)) => {
                if !matches!(&pair.value, Expr::Path(_) | Expr::Closure(_)) {
                    return Err(Error::new(
                        pair.value.span(),
                        "`default_scope` takes the path of a `fn(Query<Self>) -> Query<Self>` or a closure `|q| q.join(..)` (a scope that joins, D1337)",
                    ));
                }
                out.scopes
                    .push((pair.value.clone(), name == "default_scope_all_queries"));
            }
            (name @ ("default_load" | "default_eager_load"), Meta::NameValue(pair)) => {
                let Expr::Array(array) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        format!("`{name}` takes a list of relations of this model: `{name} = [projects]`"),
                    ));
                };
                for item in &array.elems {
                    let Expr::Path(path) = item else {
                        return Err(Error::new(
                            item.span(),
                            format!("`{name}` names a relation of this model"),
                        ));
                    };
                    let Some(ident) = path.path.get_ident() else {
                        return Err(Error::new(
                            item.span(),
                            format!("`{name}` names a relation of this model"),
                        ));
                    };
                    if name == "default_load" {
                        out.default_load.push(ident.clone());
                    } else {
                        out.default_eager.push(ident.clone());
                    }
                }
            }
            ("timestamps", Meta::Path(_)) => out.timestamps = true,
            ("record_timestamps", Meta::NameValue(pair)) => match &pair.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(b),
                    ..
                }) => {
                    out.no_record_timestamps = !b.value;
                }
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`record_timestamps` takes `true` or `false`",
                    ))
                }
            },
            ("implicit_order", Meta::NameValue(pair)) => {
                let Expr::Array(list) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`implicit_order` takes a list of field names: `implicit_order = [title, author_name]`; end it with `none` to leave the key out",
                    ));
                };
                if !list
                    .elems
                    .iter()
                    .any(|e| !matches!(e, Expr::Path(p) if p.path.is_ident("none")))
                {
                    return Err(Error::new(
                        list.span(),
                        "`implicit_order` needs at least one field before `none`",
                    ));
                }
                for item in &list.elems {
                    match item {
                        Expr::Path(path) if path.path.is_ident("none") => out.implicit_only = true,
                        Expr::Path(path) if !out.implicit_only => {
                            let Some(ident) = path.path.get_ident() else {
                                return Err(Error::new(
                                    item.span(),
                                    "`implicit_order` lists field names; `none` may only come last",
                                ));
                            };
                            out.implicit.push(ident.clone());
                        }
                        _ => {
                            return Err(Error::new(
                                item.span(),
                                "`implicit_order` lists field names; `none` may only come last",
                            ))
                        }
                    }
                }
            }
            ("key", Meta::NameValue(pair)) if matches!(&pair.value, Expr::Path(path) if path.path.is_ident("none")) =>
            {
                out.keyless = true;
            }
            ("key", Meta::NameValue(pair)) if matches!(&pair.value, Expr::Tuple(_)) => {
                let Expr::Tuple(tuple) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "a composite key names 2 to 4 fields: `#[model(key = (shop_id, id))]`",
                    ));
                };
                if !(2..=4).contains(&tuple.elems.len()) {
                    return Err(Error::new(
                        tuple.span(),
                        "a composite key names 2 to 4 fields: `#[model(key = (shop_id, id))]`",
                    ));
                }
                for item in &tuple.elems {
                    match item {
                        Expr::Path(path) => {
                            let Some(ident) = path.path.get_ident().cloned() else {
                                return Err(Error::new(
                                    item.span(),
                                    "a composite key lists field names: `key = (shop_id, id)`",
                                ));
                            };
                            if out.composite.contains(&ident) {
                                return Err(Error::new(
                                    item.span(),
                                    "a field appears twice in the composite key",
                                ));
                            }
                            out.composite.push(ident);
                        }
                        _ => {
                            return Err(Error::new(
                                item.span(),
                                "a composite key lists field names: `key = (shop_id, id)`",
                            ))
                        }
                    }
                }
            }
            ("query_constraints", Meta::NameValue(pair)) => {
                let items: Vec<&Expr> = match &pair.value {
                    Expr::Tuple(tuple) => tuple.elems.iter().collect(),
                    Expr::Paren(paren) => vec![&*paren.expr],
                    other => vec![other],
                };
                if items.is_empty() || items.len() > 6 {
                    return Err(Error::new(
                        pair.value.span(),
                        "`query_constraints` names one to six fields: `#[model(query_constraints = (blog_id, id))]`",
                    ));
                }
                for item in items {
                    match item {
                        Expr::Path(path) => {
                            let Some(ident) = path.path.get_ident().cloned() else {
                                return Err(Error::new(
                                    item.span(),
                                    "`query_constraints` lists field names: `query_constraints = (blog_id, id)`",
                                ));
                            };
                            if out.constraints.contains(&ident) {
                                return Err(Error::new(
                                    item.span(),
                                    "a field appears twice in `query_constraints`",
                                ));
                            }
                            out.constraints.push(ident);
                        }
                        _ => {
                            return Err(Error::new(
                                item.span(),
                                "`query_constraints` lists field names: `query_constraints = (blog_id, id)`",
                            ))
                        }
                    }
                }
            }
            ("key", _) => {
                return Err(Error::new(
                    meta.span(),
                    "`#[model(key = ..)]` takes `none` or a tuple of fields `(a, b)`; for one key, name a field `id` or mark it `#[key]`",
                ));
            }
            ("validate", Meta::NameValue(pair)) => {
                let Expr::Path(path) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`validate` takes the path of a `fn(&Validator<Self>)`",
                    ));
                };
                out.validators.push((path.path.clone(), Vec::new()));
            }
            ("validate", Meta::List(list)) => out.validators.push(parse_model_validator(list)?),
            ("schema", _) => {
                // TODO(spec §2.2): schema.
                return Err(Error::new(
                    meta.span(),
                    format!("`#[model({name})]` is not supported yet"),
                ));
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "unknown `#[model]` option; expected `table = \"..\"`, `table_prefix = \"..\"`, `table_suffix = \"..\"`, `singular`, `view`, `timestamps`, `record_timestamps = bool`, `validate = f`, `implicit_order = [..]`, `callbacks`, `enumerate_columns`, `select_star`, `crate = path`, `default_scope = f` or `key = none`",
                ));
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum RelationKind {
    BelongsTo,
    HasMany,
    HasOne,
    /// `has_and_belongs_to_many` over a join table with no model (D101).
    Habtm,
}

/// The names of `(a, b, ..)`: two to four plain identifiers.
fn ident_tuple(tuple: &syn::ExprTuple) -> Result<Vec<Ident>> {
    let mut names = Vec::new();
    for item in &tuple.elems {
        match item {
            Expr::Path(path) if path.path.get_ident().is_some() => {
                names.extend(path.path.get_ident().cloned());
            }
            other => return Err(Error::new(other.span(), "expected a field name")),
        }
    }
    if !(2..=4).contains(&names.len()) {
        return Err(Error::new(
            tuple.span(),
            "a composite link names two to four fields: `(shop_id, order_id)`",
        ));
    }
    Ok(names)
}

/// The key a `belongs_to` over a composite foreign key reads from the record `recv`:
/// `Some(CompositeKey((a, b)))`, `None` when a field is NULL.
fn composite_fk_key(p: &Tokens, relation: &RelationDecl, recv: &Tokens) -> Tokens {
    let fields = relation
        .foreign_key
        .iter()
        .chain(&relation.foreign_key_rest);
    let parts = fields.map(|f| quote!(#p::KeyField::key_option(&#recv.#f)?));
    quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))())
}

struct RelationDecl {
    kind: RelationKind,
    name: Ident,
    target: Type,
    foreign_key: Option<Ident>,
    /// The further fields of `foreign_key = (a, b)` (D206): the composite link's columns after
    /// the first, in key order.
    foreign_key_rest: Vec<Ident>,
    /// `primary_key = col`: the column the link compares on the other side (D170): a target
    /// column of a `belongs_to`, an own column of a `has_one`/`has_many`.
    primary_key: Option<Ident>,
    /// The further fields of `primary_key = (a, b)` (D206).
    primary_key_rest: Vec<Ident>,
    /// `touch`: the parent's `updated_at` moves when this record is written (SPEC §6.6).
    touch: bool,
    /// `touch = col` (Rails `belongs_to :x, touch: :col`): the parent's `col` moves too (D219).
    touch_column: Option<Ident>,
    /// `deprecated`: using the association is reported (D131).
    deprecated: bool,
    /// `disable_joins` (DJ, D231): a `through` read one statement per link, no JOIN.
    disable_joins: bool,
    /// `readonly` (Rails `-> { readonly }`): the rows the relation loads are `Readonly<T>` (D219).
    readonly: bool,
    /// `strict_loading` (Rails `has_many :x, strict_loading: true`): the rows it loads are strict (D1345).
    strict_loading: bool,
    /// `strict_loading = false` (Rails `strict_loading: false`): the relation reads lazily on a strict row (D2807).
    strict_loading_off: bool,
    /// `through = relation`: a relation of this model that leads to the join model (§5.1).
    through: Option<Ident>,
    /// `source = relation`: the join model's relation that reaches the target.
    source: Option<Ident>,
    /// `source_type = Model`: the model a polymorphic `source` is read as.
    source_type: Option<Type>,
    /// `as = field`: the target's `#[morph_to]` field that points back here (§5.5).
    morph_as: Option<Ident>,
    /// `as = field, foreign_type = col`: the field's kind column, checked at compile time (D223).
    morph_type: Option<Ident>,
    /// `as = field, foreign_key = col`: the field's key column, checked at compile time (D223).
    morph_key: Option<Ident>,
    /// `inverse_of = relation`: the target's relation that points back here (D110).
    inverse_of: Option<Ident>,
    /// `dependent = delete | delete_all | nullify | restrict` (§6.6).
    dependent: Option<Ident>,
    /// `ensuring_owner_was = path` (with `dependent = destroy_async`): the key it was written with and the
    /// predicate the job asks of the owner (when it still exists) before it destroys the children.
    ensuring_owner_was: Option<(Ident, syn::Path)>,
    /// `autosave` / `autosave = false` (D114).
    autosave: Option<bool>,
    /// `validate` / `validate = false`: whether the graph validates the associated records (D114).
    validate: Option<bool>,
    /// `presence` on a `has_many` / `has_one` (Rails `validates :players, presence: true`, D1850).
    presence: bool,
    /// `required` on a `has_one` (Rails `has_one :x, required: true`): a new owner with none attached
    /// is `must exist`.
    required_one: bool,
    /// `required` (`Some(false)`) or `required = always` (`Some(true)`) on a `belongs_to` (D260):
    /// a save checks the parent exists; `always` also when the key did not change.
    required: Option<bool>,
    /// `optional` on a `belongs_to` (D1971): the injected foreign key is `Option<Id<Parent>>`.
    optional: bool,
    /// `default = path` on a `belongs_to` (D403, Rails `belongs_to :x, default: -> { .. }`): an
    /// async fn that names the parent when the key is NULL before validation.
    default: Option<syn::Path>,
    /// `size(min = n, max = m)` (D221): `validates_size_of` over the association; checked by
    /// `valid_with(Relation.holding(..))`.
    size: Option<(Option<Expr>, Option<Expr>)>,
    /// `before_add` / `after_add` / `before_remove` / `after_remove = f`: a typed
    /// `fn(&Owner, Member<Target>) -> Result<()>` run around a collection's writes (D209).
    callbacks: Vec<(&'static str, Expr)>,
    /// `nested(allow_destroy, limit = n, reject_if = f, update_only, index_errors)` (D124).
    nested: Option<NestedDecl>,
    /// `counter_cache = field`: the parent's count column (§6.6).
    counter_cache: Option<Ident>,
    /// `counter_cache(active = false)`: the column is named but not read or kept by the
    /// association (Rails `counter_cache: { active: false }`, D223).
    counter_inactive: bool,
    /// `scope = |q| ..` or `scope = Model::named_scope`: a typed `fn(Query<Target>) -> Query<Target>`
    /// applied wherever the relation is read (D101).
    scope: Option<Expr>,
    /// `scope_with = |q, owner| ..`: a scope that reads the owner, `fn(Query<Target>, &Source)
    /// -> Query<Target>` (Rails `->(owner) { .. }`, K1). Applied by `record.related(..)` only.
    scope_with: Option<Expr>,
    /// `scope_on = |q: Query<Link>| ..` on a `through` relation: a scope on the intermediate link
    /// that reaches `Link` (Rails `where(posts: { .. })` in the through relation's own scope).
    /// A `Link` that no hop of the relation reaches panics the first time the relation is read.
    scope_on: Option<Expr>,
    /// `join_table = "name"`: the table of a `has_and_belongs_to_many`.
    join_table: Option<syn::LitStr>,
    /// `foreign_key = ".."`: the join table's column for this model (habtm).
    habtm_self: Option<syn::LitStr>,
    /// `association_foreign_key = ".."`: the join table's column for the target (habtm).
    habtm_other: Option<syn::LitStr>,
}

#[derive(Default)]
struct NestedDecl {
    allow_destroy: bool,
    update_only: bool,
    index_errors: bool,
    limit: Option<Expr>,
    /// `limit_fn = path`: a `fn() -> usize` (Rails' `limit: -> { .. }`).
    limit_fn: Option<Expr>,
    /// `limit_of = path`: a `fn(&Owner) -> usize` (Rails' `limit: :method`, called on the owner).
    limit_of: Option<Expr>,
    /// `reject_if_of = path`: a `fn(Option<&Owner>, &Params) -> bool` (`None`: the owner is a new record) (Rails' `reject_if: :method`).
    reject_of: Option<Expr>,
    /// `reject_if = path`, `reject_all_blank` or `reject_empty`.
    reject: Option<NestedReject>,
}

enum NestedReject {
    AllBlank,
    Empty,
    With(Expr),
}

struct RelationBody {
    name: Ident,
    target: Type,
    options: Vec<(Ident, Expr)>,
}

impl Parse for RelationBody {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let target: Type = input.parse()?;
        let mut options = Vec::new();
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key = Ident::parse_any(input)?;
            // A bare flag (`touch`) is `touch = true`.
            let value: Expr = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                input.parse()?
            } else if input.peek(syn::token::Paren) {
                let inner;
                let paren = syn::parenthesized!(inner in input);
                Expr::Tuple(syn::ExprTuple {
                    attrs: Vec::new(),
                    paren_token: paren,
                    elems: Punctuated::<Expr, Token![,]>::parse_terminated(&inner)?,
                })
            } else {
                syn::parse_quote!(true)
            };
            options.push((key, value));
        }
        Ok(Self {
            name,
            target,
            options,
        })
    }
}

fn option_ident(key: &Ident, value: Expr) -> Result<Ident> {
    match value {
        Expr::Path(path) if path.path.get_ident().is_some() => Ok(path
            .path
            .get_ident()
            .cloned()
            .unwrap_or_else(|| key.clone())),
        other => Err(Error::new(
            other.span(),
            format!("`{key}` takes a name: write `{key} = name`"),
        )),
    }
}

fn parse_relation(attr: &Attribute, kind: RelationKind) -> Result<RelationDecl> {
    let body: RelationBody = attr.parse_args()?;
    let mut decl = RelationDecl {
        kind,
        name: body.name,
        target: body.target,
        foreign_key: None,
        foreign_key_rest: Vec::new(),
        primary_key: None,
        primary_key_rest: Vec::new(),
        touch: false,
        touch_column: None,
        deprecated: false,
        disable_joins: false,
        readonly: false,
        strict_loading: false,
        strict_loading_off: false,
        through: None,
        source: None,
        source_type: None,
        morph_as: None,
        morph_type: None,
        morph_key: None,
        inverse_of: None,
        dependent: None,
        ensuring_owner_was: None,
        autosave: None,
        validate: None,
        presence: false,
        required_one: false,
        required: None,
        optional: false,
        default: None,
        size: None,
        callbacks: Vec::new(),
        nested: None,
        counter_cache: None,
        counter_inactive: false,
        scope: None,
        scope_with: None,
        scope_on: None,
        join_table: None,
        habtm_self: None,
        habtm_other: None,
    };
    let has = !matches!(kind, RelationKind::BelongsTo | RelationKind::Habtm);
    for (key, value) in body.options {
        let name = key.to_string();
        let literal = |value: &Expr| match value {
            Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(text),
                ..
            }) => Ok(text.clone()),
            other => Err(Error::new(other.span(), "expected a string literal")),
        };
        match name.as_str() {
            "join_table" if kind == RelationKind::Habtm => decl.join_table = Some(literal(&value)?),
            "foreign_key" if kind == RelationKind::Habtm => {
                decl.habtm_self = Some(literal(&value)?)
            }
            "association_foreign_key" if kind == RelationKind::Habtm => {
                decl.habtm_other = Some(literal(&value)?);
            }
            "disable_joins" => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.disable_joins = flag.value,
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`disable_joins` is a flag: write `disable_joins`",
                    ))
                }
            },
            "default" if kind == RelationKind::BelongsTo => match value {
                Expr::Path(path) => decl.default = Some(path.path.clone()),
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`default` names an async fn: `default = path::to::fn`",
                    ))
                }
            },
            "optional" if kind == RelationKind::BelongsTo => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.optional = flag.value,
                other => {
                    return Err(Error::new(other.span(), "`optional` is a flag: write `optional`"))
                }
            },
            "required" if kind == RelationKind::HasOne => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.required_one = flag.value,
                other => {
                    return Err(Error::new(other.span(), "`required` is a flag: write `required`"))
                }
            },
            "required" if kind == RelationKind::BelongsTo => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.required = flag.value.then_some(false),
                Expr::Path(path) if path.path.is_ident("always") => decl.required = Some(true),
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`required` is a flag, or `required = always` to check the parent when the key did not change",
                    ))
                }
            },
            "strict_loading" => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => {
                    decl.strict_loading = flag.value;
                    decl.strict_loading_off = !flag.value;
                }
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`strict_loading` is a flag: write `strict_loading`, or `strict_loading = false`",
                    ))
                }
            },
            "readonly" => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.readonly = flag.value,
                other => {
                    return Err(Error::new(other.span(), "`readonly` is a flag: write `readonly`"))
                }
            },
            "deprecated" => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.deprecated = flag.value,
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`deprecated` is a flag: write `deprecated`",
                    ))
                }
            },
            // Rails raises `ConfigurationError` when a `has_many` / `has_one` names
            // `query_constraints:` (D240): the same rows are `foreign_key = (a, b)`.
            "query_constraints" if matches!(kind, RelationKind::HasMany | RelationKind::HasOne) => {
                let shape = if kind == RelationKind::HasMany { "has_many" } else { "has_one" };
                return Err(Error::new(
                    key.span(),
                    format!(
                        "Setting `query_constraints:` option on `{shape} :{}` is not allowed. To get the same behavior, use the `foreign_key` option instead.",
                        decl.name
                    ),
                ));
            }
            "touch" if kind == RelationKind::HasMany => {
                return Err(Error::new(
                    key.span(),
                    "`touch` is for a singular relation: `belongs_to` or `has_one` (Rails allows it only there)",
                ));
            }
            "touch" if kind != RelationKind::Habtm => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) => decl.touch = flag.value,
                Expr::Path(path) if kind == RelationKind::BelongsTo && path.path.get_ident().is_some() => {
                    decl.touch = true;
                    decl.touch_column = path.path.get_ident().cloned();
                }
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`touch` is a flag, or on a `belongs_to` the name of a timestamp column of the parent: `touch = happy_at`",
                    ))
                }
            },
            "foreign_key" => match value {
                Expr::Path(path) if path.path.get_ident().is_some() => {
                    decl.foreign_key = path.path.get_ident().cloned();
                }
                Expr::Tuple(tuple) => {
                    let names = ident_tuple(&tuple)?;
                    decl.foreign_key = names.first().cloned();
                    decl.foreign_key_rest = names[1..].to_vec();
                }
                other => {
                    return Err(Error::new(other.span(), "expected a field name"));
                }
            },
            "primary_key" if kind != RelationKind::Habtm => match value {
                Expr::Path(path) if path.path.get_ident().is_some() => {
                    decl.primary_key = path.path.get_ident().cloned();
                }
                Expr::Tuple(tuple) => {
                    let names = ident_tuple(&tuple)?;
                    decl.primary_key = names.first().cloned();
                    decl.primary_key_rest = names[1..].to_vec();
                }
                other => return Err(Error::new(other.span(), "expected a field name")),
            },
            "scope" => decl.scope = Some(value),
            "scope_with" => decl.scope_with = Some(value),
            "scope_on" => decl.scope_on = Some(value),
            "through" if has => decl.through = Some(option_ident(&key, value)?),
            "source" if has => decl.source = Some(option_ident(&key, value)?),
            "source_type" if has => match value {
                Expr::Path(path) => {
                    decl.source_type = Some(Type::Path(syn::TypePath {
                        qself: path.qself,
                        path: path.path,
                    }));
                }
                other => return Err(Error::new(other.span(), "expected a model type")),
            },
            "as" if has => decl.morph_as = Some(option_ident(&key, value)?),
            "foreign_type" if has => decl.morph_type = Some(option_ident(&key, value)?),
            "dependent" if has || kind == RelationKind::BelongsTo => {
                let how = option_ident(&key, value)?;
                if kind == RelationKind::BelongsTo && !["delete", "delete_all"].contains(&how.to_string().as_str()) {
                    return Err(Error::new(
                        how.span(),
                        "a `belongs_to` `dependent` is `delete` (through the target's own delete) or `delete_all` (one DELETE), run after the owner's DELETE",
                    ));
                }
                if !["delete", "delete_all", "nullify", "restrict", "restrict_with_error", "restrict_with_exception", "destroy_async"]
                    .contains(&how.to_string().as_str())
                {
                    return Err(Error::new(
                        how.span(),
                        "`dependent` is `delete` (each row through its own delete), `delete_all` \
                         (one DELETE), `nullify`, `restrict`, `restrict_with_error`, `restrict_with_exception` or `destroy_async`",
                    ));
                }
                decl.dependent = Some(how);
            }
            "ensuring_owner_was" if has => match value {
                Expr::Path(path) => decl.ensuring_owner_was = Some((key.clone(), path.path)),
                other => {
                    return Err(Error::new(
                        other.span(),
                        "`ensuring_owner_was` is the path of a function taking the owner and answering a bool (`loco_orm::destroyed`)",
                    ))
                }
            },
            "autosave" | "validate" | "presence" => {
                let flag = match &value {
                    Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Bool(flag),
                        ..
                    }) => flag.value,
                    other => {
                        return Err(Error::new(
                            other.span(),
                            format!("`{name}` is a flag: write `{name}` or `{name} = false`"),
                        ))
                    }
                };
                if name == "autosave" {
                    decl.autosave = Some(flag);
                } else if name == "presence" {
                    decl.presence = flag;
                } else {
                    decl.validate = Some(flag);
                }
            }
            "size" => {
                let Expr::Tuple(args) = &value else {
                    return Err(Error::new(
                        value.span(),
                        "write `size(min = n)`, `size(max = n)` or `size(min = n, max = m)`",
                    ));
                };
                let (mut min, mut max) = (None, None);
                for arg in &args.elems {
                    match arg {
                        Expr::Assign(assign) => match &*assign.left {
                            Expr::Path(left) if left.path.is_ident("min") => {
                                min = Some((*assign.right).clone());
                            }
                            Expr::Path(left) if left.path.is_ident("max") => {
                                max = Some((*assign.right).clone());
                            }
                            other => {
                                return Err(Error::new(other.span(), "`size` takes `min = n` and `max = n`"))
                            }
                        },
                        other => {
                            return Err(Error::new(other.span(), "`size` takes `min = n` and `max = n`"))
                        }
                    }
                }
                decl.size = Some((min, max));
            }
            "nested" => {
                let bare =
                    matches!(&value, Expr::Lit(ExprLit { lit: Lit::Bool(flag), .. }) if flag.value);
                let elems = match &value {
                    Expr::Tuple(args) => args.elems.clone(),
                    _ if bare => Punctuated::new(),
                    other => {
                        return Err(Error::new(
                            other.span(),
                            "write `nested` or `nested(allow_destroy, limit = n, reject_if = f, update_only, index_errors)`",
                        ));
                    }
                };
                let mut nested = NestedDecl::default();
                for arg in &elems {
                    match arg {
                        Expr::Path(path) if path.path.is_ident("allow_destroy") => nested.allow_destroy = true,
                        Expr::Path(path) if path.path.is_ident("update_only") => nested.update_only = true,
                        Expr::Path(path) if path.path.is_ident("index_errors") => nested.index_errors = true,
                        Expr::Path(path) if path.path.is_ident("reject_all_blank") => {
                            nested.reject = Some(NestedReject::AllBlank);
                        }
                        Expr::Path(path) if path.path.is_ident("reject_empty") => {
                            nested.reject = Some(NestedReject::Empty);
                        }
                        Expr::Assign(assign) => match &*assign.left {
                            Expr::Path(left) if left.path.is_ident("limit") => {
                                nested.limit = Some((*assign.right).clone());
                            }
                            Expr::Path(left) if left.path.is_ident("reject_if") => {
                                nested.reject = Some(NestedReject::With((*assign.right).clone()));
                            }
                            Expr::Path(left) if left.path.is_ident("limit_fn") => {
                                nested.limit_fn = Some((*assign.right).clone());
                            }
                            Expr::Path(left) if left.path.is_ident("limit_of") => {
                                nested.limit_of = Some((*assign.right).clone());
                            }
                            Expr::Path(left) if left.path.is_ident("reject_if_of") => {
                                nested.reject_of = Some((*assign.right).clone());
                            }
                            other => {
                                return Err(Error::new(
                                    other.span(),
                                    "`nested` takes `limit = n`, `limit_fn = path`, `limit_of = path`, `reject_if = path` and `reject_if_of = path`",
                                ))
                            }
                        },
                        other => {
                            return Err(Error::new(
                                other.span(),
                                "`nested` options: allow_destroy, update_only, index_errors, reject_all_blank, limit = n, reject_if = path",
                            ))
                        }
                    }
                }
                if nested.update_only && matches!(decl.kind, RelationKind::HasMany | RelationKind::Habtm) {
                    return Err(Error::new(
                        key.span(),
                        "`update_only` is for a `has_one` or `belongs_to`: a collection has no single record to update",
                    ));
                }
                if decl.autosave.is_none() {
                    decl.autosave = Some(true);
                }
                decl.nested = Some(nested);
            }
            "before_add" | "after_add" | "before_remove" | "after_remove"
                if matches!(kind, RelationKind::HasMany | RelationKind::Habtm) =>
            {
                let which = match name.as_str() {
                    "before_add" => "BEFORE_ADD",
                    "after_add" => "AFTER_ADD",
                    "before_remove" => "BEFORE_REMOVE",
                    _ => "AFTER_REMOVE",
                };
                decl.callbacks.push((which, value));
            }
            "counter_cache" if matches!(kind, RelationKind::BelongsTo | RelationKind::HasMany) => {
                // a bare `counter_cache` on a `has_many` is `counter_cache: true`: the owner's
                // `<assoc>_count` column (HB, D218)
                // the hash form: `counter_cache(column = books_total, active = false)`
                if let (Expr::Tuple(args), RelationKind::HasMany) = (&value, kind) {
                    let mut column = format_ident!("{}_count", decl.name.unraw());
                    for arg in &args.elems {
                        match arg {
                            Expr::Assign(assign) => match (&*assign.left, &*assign.right) {
                                (Expr::Path(left), right) if left.path.is_ident("column") => {
                                    column = option_ident(&key, right.clone())?;
                                }
                                (
                                    Expr::Path(left),
                                    Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(flag), .. }),
                                ) if left.path.is_ident("active") => decl.counter_inactive = !flag.value,
                                (other, _) => {
                                    return Err(Error::new(
                                        other.span(),
                                        "`counter_cache(..)` takes `column = col` and `active = bool`",
                                    ))
                                }
                            },
                            other => {
                                return Err(Error::new(
                                    other.span(),
                                    "`counter_cache(..)` takes `column = col` and `active = bool`",
                                ))
                            }
                        }
                    }
                    decl.counter_cache = Some(column);
                    continue;
                }
                decl.counter_cache = Some(match (&value, kind) {
                    (
                        Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Bool(flag),
                            ..
                        }),
                        RelationKind::HasMany,
                    ) if flag.value => format_ident!("{}_count", decl.name.unraw()),
                    _ => option_ident(&key, value)?,
                });
            }
            "inverse_of" | "inverse" => {
                decl.inverse_of = Some(option_ident(&key, value)?);
            }
            "polymorphic" => {
                return Err(Error::new(
                    key.span(),
                    "a polymorphic reference is a field: write `#[morph_to(A, B)]` on it (§5.5)",
                ));
            }
            "query_constraints" => {
                // Rails raises `ConfigurationError` from `Reflection.create` (D235).
                return Err(Error::new(
                    key.span(),
                    "setting `query_constraints` on a relation is not allowed. \
                     To get the same behavior, use `foreign_key = (a, b)` instead",
                ));
            }
            _ => {
                return Err(Error::new(
                    key.span(),
                    format!("relation option `{key}` is not supported here (SPEC §5.1)"),
                ));
            }
        }
    }
    if let Some((key, _)) = &decl.ensuring_owner_was
        && decl.dependent.as_ref().map(ToString::to_string).as_deref() != Some("destroy_async")
    {
        return Err(Error::new(
            key.span(),
            format!("relation option `{key}` is not supported here (SPEC §5.1)"),
        ));
    }
    if decl.through.is_some() {
        for (set, what) in [
            (decl.foreign_key.is_some(), "foreign_key"),
            (decl.morph_as.is_some(), "as"),
        ] {
            if set {
                return Err(Error::new(
                    decl.name.span(),
                    format!("`{what}` does not combine with `through`: put it on the relation `through` names"),
                ));
            }
        }
    } else if decl.source.is_some() || decl.source_type.is_some() {
        return Err(Error::new(
            decl.name.span(),
            "`source` and `source_type` go with `through`",
        ));
    }
    if decl.disable_joins && decl.through.is_none() {
        return Err(Error::new(
            decl.name.span(),
            "`disable_joins` goes with `through`: a plain relation has no join to disable",
        ));
    }
    if decl.morph_as.is_some() {
        // `as` names the polymorphic field, which fixes both columns; `foreign_type` and
        // `foreign_key` here only state them (Rails spells them out on both sides), and a
        // mismatch with the field is a compile error (D223).
        decl.morph_key = decl.foreign_key.take();
    } else if decl.morph_type.is_some() {
        return Err(Error::new(
            decl.name.span(),
            "`foreign_type` goes with `as`: it names the kind column of the polymorphic field",
        ));
    }
    Ok(decl)
}

struct MorphTarget {
    ty: Type,
    variant: Ident,
    stored: String,
    /// `primary_key = col`: the reference holds this column's text, not the target's key
    /// (Rails `belongs_to :writer, primary_key: :name, polymorphic: true`, D415).
    primary_key: Option<Ident>,
}

struct MorphInfo {
    key_enum: Ident,
    record_enum: Ident,
    targets: Vec<MorphTarget>,
    /// `touch`: the target row's `updated_at` moves when this record is written (Rails
    /// `belongs_to :x, polymorphic: true, touch: true`).
    touch: bool,
    /// `dependent = delete`: the target row is deleted, callbacks and dependents with it, after this record
    /// (Rails `belongs_to :x, polymorphic: true, dependent: :destroy`, `delegated_type .., dependent: :destroy`).
    dependent: bool,
    /// `touch = col`: the target column that moves with `updated_at` (Rails
    /// `belongs_to :x, polymorphic: true, touch: :wheels_owned_at`, D235).
    touch_columns: Vec<Ident>,
    /// `no_from`: no `From<Key>` per target, for targets that share a key type (D235): the
    /// reference is built from the enum's variants.
    no_from: bool,
    /// `scope = f`: a `fn(Query<Target>) -> Query<Target>` applied to every target when this
    /// field is loaded (Rails `belongs_to :x, -> { where .. }, polymorphic: true`, D510b);
    /// reads only, a write ignores it.
    scope: Option<Expr>,
    /// `counter_cache = col`: every target's count column, moved when this record is written
    /// (Rails `belongs_to :x, polymorphic: true, counter_cache: true`).
    counter_cache: Option<Ident>,
    /// `foreign_type = col`: the column holding the target's kind (Rails `foreign_type:`);
    /// `<field>_type` otherwise (D223).
    foreign_type: Option<String>,
    /// `foreign_key = col`: the column holding the target's key; `<field>_id` otherwise.
    foreign_key: Option<String>,
    /// `id = (a, b)`: the target's composite key spread over these columns (D394); empty for a
    /// single key column.
    id_columns: Vec<String>,
    /// Per `id = (..)` column: the ordinary model field (index into the fields) that is the
    /// same column. The morph owns no such column; it reads the field's value (D447).
    shared: Vec<Option<usize>>,
    /// `required` (`Some(false)`) or `required = always` (`Some(true)`): the target must exist
    /// (D260, Rails `belongs_to :x, polymorphic: true, required: true`).
    required: Option<bool>,
    /// `id_text`: the key column is text (`varchar`) while the targets' keys are not (Rails
    /// `t.string :resource_id` on a polymorphic reference, D415). The key is written and
    /// compared as its text and parsed back on a read.
    id_text: bool,
}

impl MorphInfo {
    /// `primary_key = col` on every target: the reference holds the column's text.
    fn by_column(&self) -> bool {
        self.targets.iter().all(|t| t.primary_key.is_some())
    }

    /// The key column is text: `id_text`, or a reference by a target column.
    fn text_key(&self) -> bool {
        self.id_text || self.by_column()
    }

    /// The type of a key enum variant: the target's key, `String` for `primary_key = col`.
    fn variant_ty(&self, p: &Tokens, target: &MorphTarget) -> Tokens {
        let ty = &target.ty;
        if target.primary_key.is_some() {
            quote!(::std::string::String)
        } else {
            quote!(<#ty as #p::Keyed>::Key)
        }
    }

    /// The type the key column holds for a target: the target's key, or `String` for `id_text`.
    fn column_ty(&self, p: &Tokens, target: &Type) -> Tokens {
        if self.text_key() {
            quote!(::std::string::String)
        } else {
            quote!(<#target as #p::Keyed>::Key)
        }
    }

    /// The bind of a key held in `expr` (a place expression of the target's key type).
    fn bind_of(&self, p: &Tokens, expr: &Tokens) -> Tokens {
        if self.text_key() {
            quote!(#p::SqlType::to_bind(&::std::string::ToString::to_string(&#expr)))
        } else {
            quote!(#p::SqlType::to_bind(&#expr))
        }
    }

    /// The logical type of the key column.
    fn logical(&self, p: &Tokens, first: &Type) -> Tokens {
        if self.text_key() {
            quote!(#p::LogicalType::Text)
        } else {
            quote!(<<#first as #p::Keyed>::Key as #p::SqlType>::LOGICAL)
        }
    }

    /// Reads the key of `target` at `index`: a required column, parsed back for `id_text`.
    fn read_key(
        &self,
        p: &Tokens,
        morph_target: &MorphTarget,
        index: &Tokens,
        model_name: &str,
        id_column: &str,
    ) -> Tokens {
        let target = &morph_target.ty;
        if morph_target.primary_key.is_some() {
            return quote!(#p::decode_required::<::std::string::String>(row, #index, #model_name, #id_column)?);
        }
        if self.id_text {
            quote! {{
                let __text = #p::decode_required::<::std::string::String>(
                    row, #index, #model_name, #id_column,
                )?;
                match __text.parse::<<#target as #p::Keyed>::Key>() {
                    ::core::result::Result::Ok(__key) => __key,
                    ::core::result::Result::Err(_) => {
                        return ::core::result::Result::Err(#p::Error::Decode {
                            model: #model_name,
                            column: ::std::string::String::from(#id_column),
                            message: ::std::format!("`{}` is not a key of `{}`", __text, <#target as #p::Model>::NAME),
                        });
                    }
                }
            }}
        } else {
            quote!(#p::decode_required::<<#target as #p::Keyed>::Key>(row, #index, #model_name, #id_column)?)
        }
    }

    /// The kind and key columns of the field named `column`.
    fn columns(&self, column: &str) -> (String, String) {
        (
            self.foreign_type
                .clone()
                .unwrap_or_else(|| format!("{column}_type")),
            self.id_columns
                .first()
                .cloned()
                .or_else(|| self.foreign_key.clone())
                .unwrap_or_else(|| format!("{column}_id")),
        )
    }

    /// Per key column: an ordinary field of the model already is that column.
    fn shared_mask(&self) -> Vec<bool> {
        (0..self.id_columns.len())
            .map(|at| self.shared.get(at).is_some_and(Option::is_some))
            .collect()
    }

    /// How many key columns the morph itself stores.
    fn owned_ids(&self) -> usize {
        let shared = self.shared_mask().into_iter().filter(|s| *s).count();
        self.id_columns.len().max(1) - shared
    }

    /// Every key column of the field named `column`: the `id = (..)` tuple, or the one key.
    fn key_columns(&self, column: &str) -> Vec<String> {
        if self.id_columns.is_empty() {
            vec![self.columns(column).1]
        } else {
            self.id_columns.clone()
        }
    }
}

enum FieldKind {
    Plain,
    Morph(Box<MorphInfo>),
}

/// The pairs a morph write sets for its key: every key column, less the ones an ordinary field
/// of the model writes itself (D447).
fn morph_split(p: &Tokens, id_columns: &[String], mask: &[bool]) -> Tokens {
    if mask.iter().any(|shared| *shared) {
        quote!(#p::split_key_owned(&[#(#id_columns),*], &[#(#mask),*], id))
    } else {
        quote!(#p::split_key(&[#(#id_columns),*], id))
    }
}

/// `Model::__bind_at`: the bind of the column at one position of `COLUMNS`, each arm the same
/// expression `__binds` writes for that column, so reading one column clones one value.
fn bind_at_fn(p: &Tokens, binds: &[Tokens]) -> Tokens {
    if binds.is_empty() {
        return quote! {
            fn __bind_at(&self, _at: usize) -> ::core::option::Option<#p::Bind> {
                ::core::option::Option::None
            }
        };
    }
    let arms = binds
        .iter()
        .enumerate()
        .map(|(at, bind)| quote!(#at => #bind));
    quote! {
        fn __bind_at(&self, at: usize) -> ::core::option::Option<#p::Bind> {
            ::core::option::Option::Some(match at {
                #(#arms,)*
                _ => return ::core::option::Option::None,
            })
        }
    }
}

/// Which managed timestamp a field is (SPEC §2.3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stamp {
    Created,
    Updated,
}

struct FieldInfo {
    ident: Ident,
    /// The type without `Option`.
    ty: Type,
    nullable: bool,
    column: String,
    key: bool,
    /// Marked `#[key]` (not only named `id`).
    key_attr: bool,
    has_default: bool,
    /// `#[column(default_function)]`: the database fills the column with a function or a sequence
    /// (a nil assigned to it is no change and is left out of the `INSERT`).
    default_function: bool,
    /// `#[column(stored(color, size))]` (Rails `store_accessor` / `store accessors:`): the keys of a
    /// store column, listed by `Model::stored_attributes()` (D2115).
    stored: Vec<String>,
    /// `#[column(stored(..Parent, width))]`: the keys the parent model's store column already lists (Rails: a
    /// subclass's `stored_attributes` start with its parent's).
    stored_from: Option<syn::Path>,
    managed: bool,
    /// The managed timestamp this field is, when it is one.
    stamp: Option<Stamp>,
    /// Marked `#[lock_version]` (SPEC §6.5).
    lock_version: bool,
    /// Marked `#[soft_delete]` (SPEC §6.7).
    soft_delete: bool,
    /// `#[column(readonly)]` (Rails `attr_readonly`): the changeset has no setter for it.
    readonly: bool,
    /// `#[column(generated)]` (a generated column, D790): the database computes it, so no
    /// setter, no INSERT or UPDATE column; the row still reads it.
    generated: bool,
    kind: FieldKind,
    /// The `#[validate(..)]` rules, each a statement over `__v` (the `Option<&T>` value)
    /// and `__e` (the errors).
    rules: Vec<Rule>,
    /// `#[column(generate)]` / `#[column(generate = path)]`: a column the create shape does
    /// not require.
    generate: Option<Generate>,
    /// `#[column(normalize = path)]` (Rails `normalizes`, D219): `path` runs on every value the
    /// create shape or a changeset writes to the column.
    normalize: Option<syn::Path>,
    /// `#[column(normalize = f, apply_to_nil)]` (Rails `normalizes .., apply_to_nil: true`): `f` takes and
    /// returns an `Option`, and also runs when the value written is NULL.
    normalize_nil: bool,
    /// `#[column(secure_token)]` / `secure_token(length = n)` (Rails `has_secure_token`, D219).
    secure_token: Option<usize>,
    /// `#[column(secure_password)]` / `secure_password(cost = n)` (Rails `has_secure_password`, D255):
    /// the digest column; the cost is the bcrypt cost.
    secure_password: Option<u32>,
    /// `secure_password(reset_token(expires_in = secs))`: the password-reset token's life; `None` for
    /// `reset_token = false` (Rails `has_secure_password reset_token: ..`, default 15 minutes).
    secure_reset_expires: Option<u64>,
    /// `secure_token(initialize)` (Rails `has_secure_token on: :initialize`): `new()` already holds it.
    secure_initialize: bool,
    /// `#[column(initial = path)]` (D266, Rails `attribute :x, default: -> { .. }`): `Model::new()`
    /// holds `path()` already; a function is called again by every `new()`.
    initial: Option<syn::Path>,
    /// `#[transient]` (D219): an attribute that is not a column. It is defaulted on decode, set
    /// on the create shape and the changeset, and read by validators; nothing is stored.
    transient: bool,
    /// `#[transient(decimal(precision = p, scale = s))]` (D249): assignment casts a float, text
    /// or decimal as Rails' `attribute :n, :decimal` does.
    decimal_cast: Option<(Option<u32>, Option<u32>)>,
    /// `#[column(char = N)]` (D788): a fixed-width text column. Writes and finders right-pad the
    /// value with spaces to `N`; a record read trims the padding.
    char_len: Option<u32>,
    /// `#[column(decimal(p, s))]` (D1854): a record read casts the value as Rails' decimal type does: rounded to
    /// the scale, then to `p` significant digits (at most 16 for a float, `Float::DIG + 1`).
    decimal_pq: Option<(u32, u32)>,
    /// A second `#[morph_to]` over the column pair an earlier field already stores (Rails
    /// `belongs_to :thing, polymorphic: true, foreign_type: .., foreign_key: ..` next to
    /// `belongs_to :sponsorable, polymorphic: true`, D447): the index of that earlier field.
    /// The alias owns no column; it reads the pair and writes through to it.
    alias_of: Option<usize>,
}

fn opt_u32(v: Option<u32>) -> Tokens {
    match v {
        Some(n) => quote!(::core::option::Option::Some(#n)),
        None => quote!(::core::option::Option::None),
    }
}

/// How a `#[column(generate ..)]` column gets its value on create.
enum Generate {
    /// `generate = path`: `path()` fills it when the caller left it unset.
    Path(syn::Path),
    /// `generate`: a callback fills it with `Draft::set`; unset at the INSERT is `Blank`.
    Callback,
}

/// One `#[validate]` rule, as the statement the model's check runs.
struct Rule {
    /// The rule's name as written (`presence`, `length`, `unique`, ..), for `validators`.
    name: String,
    /// A statement over `__d` (the draft), `__v` and `__e`; a `query` rule one over `__d`,
    /// `__db` and `__e` that may `.await`.
    stmt: Tokens,
    /// Whether the rule needs the database (`unique`).
    query: bool,
    /// The contexts it runs in (`on = ..`), as `Create`/`Update`/`SpecialCase`.
    contexts: Vec<Ident>,
}

impl FieldInfo {
    const fn required(&self) -> bool {
        !self.nullable
            && !self.generated
            && !self.has_default
            && !self.managed
            && !self.key
            && self.generate.is_none()
            && self.secure_token.is_none()
    }

    fn width(&self) -> usize {
        match &self.kind {
            FieldKind::Plain => 1,
            FieldKind::Morph(_) if self.alias_of.is_some() => 0,
            FieldKind::Morph(morph) => 1 + morph.owned_ids(),
        }
    }
}

/// `add` with a message of the rule's own when it has one (Rails' `message:`): the kind
/// stays typed, only the text changes.
fn add_with(col: &Tokens, add: &Tokens, message: Option<String>) -> Tokens {
    match message {
        Some(message) => quote! {
            if let ::core::option::Option::Some(__k) = __r {
                __e.add_kind_with(#col, __k, #message);
            }
        },
        None => add.clone(),
    }
}

/// `add`, then the refused value on the entry it added (Rails records `value:` in `errors.details`
/// for `inclusion`, `exclusion`, `format`: `{error: :inclusion, value: "x"}`).
fn add_valued(p: &Tokens, col: &Tokens, add: &Tokens) -> Tokens {
    quote! {
        let __bad = __r.is_some();
        #add
        if __bad {
            if let ::core::option::Option::Some(__val) = #p::__private::unique_value::<Self>(__d, #p::validate::column_name(#col)) {
                __e.with_last_value(__val);
            }
        }
    }
}

/// The `message = ".."` of a rule that takes nothing else (`email(message = "..")`).
fn message_only(meta: &Meta) -> Result<Option<String>> {
    let Meta::List(list) = meta else {
        return Ok(None);
    };
    let mut message = None;
    for pair in list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
        match &pair {
            Meta::NameValue(pair) if pair.path.is_ident("message") => {
                message = Some(string_value(&pair.value)?);
            }
            _ => return Err(Error::new(pair.span(), "expected `message = \"..\"`")),
        }
    }
    Ok(message)
}

fn is_string(ty: &Type) -> bool {
    let inner = option_inner(ty).unwrap_or(ty);
    last_ident(inner).is_some_and(|name| name == "String")
}

/// `#[validate(presence, length(min = 3, max = 20), range(min = 1, max = 5), inclusion = [..],
/// exclusion = [..], absence, format = predicate, custom = check)]` (SPEC §6.9): each rule
/// becomes a statement over `__v: Option<&T>` and `__e: &mut ValidationErrors`.
fn parse_validate(
    attr: &Attribute,
    ident: &Ident,
    krate: &Tokens,
    text: bool,
    ty: &Type,
) -> Result<Vec<Rule>> {
    let p = krate.clone();
    let col = quote!(Self::#ident);
    let metas = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut out: Vec<(Tokens, bool, String)> = Vec::new();
    // `on = create`, `on = [create, special_case]`: the contexts of every rule of this
    // attribute (Rails' `validates :a, x, y, on: :create`).
    let mut contexts = Vec::new();
    for meta in &metas {
        if let Meta::NameValue(pair) = meta
            && pair.path.is_ident("on")
        {
            let names: Vec<&Expr> = match &pair.value {
                Expr::Array(array) => array.elems.iter().collect(),
                other => vec![other],
            };
            for name in names {
                let id = match name {
                    Expr::Path(path) => path.path.get_ident(),
                    _ => None,
                };
                let Some(id) = id else {
                    return Err(Error::new(
                        name.span(),
                        "expected a context name such as `create`",
                    ));
                };
                contexts.push(context_variant(id));
            }
        }
    }
    // `when = f` / `unless = f`: Rails' `if:` / `unless:` (`if` is a keyword, so it cannot be an attribute
    // key): `f: fn(&Draft<Self>) -> bool` gates every rule of this attribute.
    let mut gate: Option<Tokens> = None;
    for meta in &metas {
        if let Meta::NameValue(pair) = meta {
            let negate = pair.path.is_ident("unless");
            if pair.path.is_ident("when") || negate {
                let Expr::Path(path) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`when` and `unless` take the path of a `fn(&Draft<Self>) -> bool`",
                    ));
                };
                let f = &path.path;
                let one = if negate {
                    quote! { !(#f)(__d) }
                } else {
                    quote! { (#f)(__d) }
                };
                gate = Some(match gate {
                    Some(prev) => quote! { (#prev) && (#one) },
                    None => one,
                });
            }
        }
    }
    // `allow_nil` / `allow_blank` / `strict` beside the rules (Rails `validates :a, length: .., allow_blank: true, strict: true`):
    // a NULL (or a blank) value is not checked by any rule of the attribute; a failing rule raises instead of collecting.
    let mut strict = false;
    for meta in &metas {
        if let Meta::Path(path) = meta {
            let skip = if path.is_ident("allow_nil") {
                Some(quote! { __v.is_some() })
            } else if path.is_ident("allow_blank") {
                Some(quote! { __v.is_some_and(|__x| !#p::validate::Blank::is_blank(__x)) })
            } else {
                if path.is_ident("strict") {
                    strict = true;
                }
                None
            };
            if let Some(skip) = skip {
                gate = Some(match gate {
                    Some(prev) => quote! { (#prev) && (#skip) },
                    None => skip,
                });
            }
        }
    }
    for meta in metas {
        let name = meta
            .path()
            .get_ident()
            .map(std::string::ToString::to_string)
            .unwrap_or_default();
        let add =
            quote! { if let ::core::option::Option::Some(__k) = __r { __e.add_kind(#col, __k); } };
        let mut query = false;
        let rule = match (name.as_str(), &meta) {
            ("on" | "when" | "unless", Meta::NameValue(_)) => continue,
            ("allow_nil" | "allow_blank" | "strict", Meta::Path(_)) => continue,
            ("unique", Meta::Path(_) | Meta::List(_)) => {
                query = true;
                let mut scope: Vec<Ident> = Vec::new();
                let (mut ci, mut allow_null, mut message) = (false, false, None);
                // `case_sensitive`: Rails' explicit `case_sensitive: true`, which keeps the check
                // from being skipped on an unchanged record (D230).
                let mut explicit_case = false;
                // `conditions = f` (D221): `f: fn(&Draft<Self>) -> Cond<Self>` limits the rows
                // that count (Rails `conditions: -> { where(approved: true) }`).
                let mut conditions: Option<syn::Path> = None;
                if let Meta::List(list) = &meta {
                    let pairs =
                        list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                    for pair in pairs {
                        match &pair {
                            Meta::Path(path) if path.is_ident("case_insensitive") => ci = true,
                            Meta::Path(path) if path.is_ident("case_sensitive") => {
                                explicit_case = true;
                            }
                            Meta::Path(path) if path.is_ident("allow_null") => allow_null = true,
                            Meta::NameValue(pair) if pair.path.is_ident("message") => {
                                message = Some(string_value(&pair.value)?);
                            }
                            Meta::NameValue(pair) if pair.path.is_ident("conditions") => {
                                let Expr::Path(path) = &pair.value else {
                                    return Err(Error::new(
                                        pair.value.span(),
                                        "`conditions` takes the path of a `fn(&Draft<Self>) -> Cond<Self>`",
                                    ));
                                };
                                conditions = Some(path.path.clone());
                            }
                            Meta::NameValue(pair) if pair.path.is_ident("scope") => {
                                let items: Vec<&Expr> = match &pair.value {
                                    Expr::Tuple(tuple) => tuple.elems.iter().collect(),
                                    other => vec![other],
                                };
                                for item in items {
                                    let id = match item {
                                        Expr::Path(path) => path.path.get_ident(),
                                        _ => None,
                                    };
                                    let Some(id) = id else {
                                        return Err(Error::new(
                                            item.span(),
                                            "expected a column name",
                                        ));
                                    };
                                    scope.push(id.clone());
                                }
                            }
                            _ => {
                                return Err(Error::new(
                                    pair.span(),
                                    "expected `scope = column`, `scope = (a, b)`, \
                                     `case_insensitive`, `case_sensitive`, `allow_null`, `conditions = f` or `message = \"..\"`",
                                ));
                            }
                        }
                    }
                }
                let conditions_tokens = match &conditions {
                    Some(path) => quote! {
                        ::core::option::Option::Some(#p::validate::cond_node(#path(__d)))
                    },
                    None => quote!(::core::option::Option::None),
                };
                let add = match message {
                    Some(message) => {
                        quote! { __e.add_kind_with(#col, #p::error::ErrorKind::Taken, #message); }
                    }
                    None => quote! { __e.add_kind(#col, #p::error::ErrorKind::Taken); },
                };
                // Rails' `errors.details` carries the refused value (`{error: :taken, value: ..}`).
                let add = quote! {
                    #add
                    if let ::core::option::Option::Some(__v) = #p::__private::unique_value::<Self>(__d, #p::validate::column_name(#col)) {
                        __e.with_last_value(__v);
                    }
                };
                quote! {
                    let __spec = #p::validate::UniqueSpec {
                        column: #p::validate::column_name(#col),
                        scope: &[#(#p::validate::column_name(Self::#scope)),*],
                        case_insensitive: #ci,
                        case_option: #explicit_case,
                        allow_null: #allow_null,
                        conditions: #conditions_tokens,
                    };
                    // One `taken` per query that finds a row: a deterministic column with previous schemes is
                    // checked once per key, as Rails' uniqueness validator does.
                    for _ in 0..#p::__private::unique_taken::<Self, _>(__d, __db, &__spec).await? {
                        #add
                    }
                }
            }
            ("presence" | "absence", Meta::Path(_) | Meta::List(_)) => {
                // `presence(message = "Empty")` overrides the default text, as Rails' `message:`.
                let mut message = None;
                if let Meta::List(list) = &meta {
                    let pairs =
                        list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                    for pair in pairs {
                        match &pair {
                            Meta::NameValue(pair) if pair.path.is_ident("message") => {
                                message = Some(string_value(&pair.value)?);
                            }
                            _ => {
                                return Err(Error::new(pair.span(), "expected `message = \"..\"`"))
                            }
                        }
                    }
                }
                let call = if name == "presence" {
                    quote!(#p::validate::presence(__v))
                } else {
                    quote!(#p::validate::absence(__v))
                };
                let add = match message {
                    Some(message) => quote! {
                        if let ::core::option::Option::Some(__k) = __r {
                            __e.add_kind_with(#col, __k, #message);
                        }
                    },
                    None => add.clone(),
                };
                quote! { let __r = #call; #add }
            }
            ("acceptance", Meta::Path(_)) => {
                quote! { let __r = #p::validate::acceptance(__v); #add }
            }
            ("numericality", Meta::Path(_)) => {
                // A typed number is a number: the rule fails on NULL (`validates_numericality_of`
                // without `allow_nil`), which Rails reports as `not_a_number`.
                quote! { let __r = #p::validate::numericality(__v); #add }
            }
            ("numericality", Meta::List(list)) => {
                // `numericality(greater_than = n, less_than = n, .., odd, even, only_integer, allow_nil,
                // message = "..")`: Rails' NumericalityValidator options. Each failing option adds its own
                // error, in the order written (`only_integer` first, as Rails parses before comparing).
                let mut checks: Vec<(Tokens, Tokens)> = Vec::new();
                let mut only_integer = false;
                let mut in_range: Option<Expr> = None;
                let mut allow_nil = false;
                let mut message = None;
                let pairs =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                for pair in pairs {
                    match &pair {
                        Meta::Path(path) if path.is_ident("odd") => {
                            checks.push((quote!(Odd), quote!(::core::option::Option::None)));
                        }
                        Meta::Path(path) if path.is_ident("even") => {
                            checks.push((quote!(Even), quote!(::core::option::Option::None)));
                        }
                        Meta::Path(path) if path.is_ident("only_integer") => only_integer = true,
                        Meta::Path(path) if path.is_ident("allow_nil") => allow_nil = true,
                        Meta::NameValue(pair) if pair.path.is_ident("in_range") => {
                            in_range = Some(pair.value.clone());
                        }
                        Meta::NameValue(pair) if pair.path.is_ident("message") => {
                            message = Some(string_value(&pair.value)?);
                        }
                        Meta::NameValue(pair) => {
                            let which = [
                                ("greater_than", "Gt"),
                                ("greater_than_or_equal_to", "Ge"),
                                ("equal_to", "Eq"),
                                ("less_than", "Lt"),
                                ("less_than_or_equal_to", "Le"),
                                ("other_than", "Ne"),
                            ]
                            .into_iter()
                            .find(|(k, _)| pair.path.is_ident(k));
                            let Some((_, variant)) = which else {
                                return Err(Error::new(
                                    pair.span(),
                                    "unknown `numericality` option",
                                ));
                            };
                            let variant = format_ident!("{}", variant);
                            let value = &pair.value;
                            checks.push((
                                quote!(#variant),
                                quote!(::core::option::Option::Some(&(#value))),
                            ));
                        }
                        other => {
                            return Err(Error::new(
                                other.span(),
                                "expected `greater_than = n`, `greater_than_or_equal_to`, `equal_to`, `less_than`, \
                                 `less_than_or_equal_to`, `other_than`, `odd`, `even`, `only_integer`, `allow_nil` or `message = \"..\"`",
                            ));
                        }
                    }
                }
                // Rails checks the comparisons in its own order (`greater_than` .. `other_than`), then `odd` /
                // `even`, whatever order the options were written in (`options.slice(*RESERVED_OPTIONS)`).
                let rank = |t: &Tokens| match t.to_string().as_str() {
                    "Gt" => 0,
                    "Ge" => 1,
                    "Eq" => 2,
                    "Lt" => 3,
                    "Le" => 4,
                    "Ne" => 5,
                    "Odd" => 6,
                    _ => 7,
                };
                checks.sort_by_key(|c| rank(&c.0));
                if only_integer {
                    checks.insert(
                        0,
                        (quote!(OnlyInteger), quote!(::core::option::Option::None)),
                    );
                }
                let push = match message {
                    Some(message) => quote! { __e.add_kind_with(#col, __k, #message); },
                    None => quote! { __e.add_kind(#col, __k); },
                };
                // Rails' numericality errors carry the number refused (`value:` in `errors.details`).
                let record = quote! {
                    if let ::core::option::Option::Some(__val) = #p::__private::unique_value::<Self>(__d, #p::validate::column_name(#col)) {
                        __e.with_last_value(__val);
                    }
                };
                let push = quote! { #push #record };
                let check_kinds: Vec<&Tokens> = checks.iter().map(|c| &c.0).collect();
                let check_bounds: Vec<&Tokens> = checks.iter().map(|c| &c.1).collect();
                let missing = if allow_nil {
                    quote! {}
                } else {
                    quote! { __e.add_kind(#col, #p::error::ErrorKind::NotANumber { value: None }); }
                };
                // `in: 1..5` (`1..=5`): one error `in`, "must be in 1..5", after the others.
                let in_check = in_range.as_ref().map(|range| {
                    quote! {
                        {
                            let __range = #range;
                            if !__range.contains(__n) {
                                __e.add_kind(#col, #p::error::ErrorKind::In {
                                    count: ::std::format!("{}..{}", __range.start(), __range.end()),
                                });
                                #record
                            }
                        }
                    }
                });
                quote! {
                    match __v {
                        ::core::option::Option::None => { #missing }
                        ::core::option::Option::Some(__n) => {
                            #(
                                if let ::core::option::Option::Some(__k) =
                                    #p::validate::numeric_check(__n, #p::validate::NumCheck::#check_kinds, #check_bounds)
                                {
                                    #push
                                }
                            )*
                            #in_check
                        }
                    }
                }
            }
            ("length", Meta::List(list)) => {
                let mut bounds = [quote!(None), quote!(None), quote!(None)];
                let mut message = None;
                let pairs =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                for pair in pairs {
                    let Meta::NameValue(pair) = &pair else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `min = n`, `max = n`, `is = n` or `message = \"..\"`",
                        ));
                    };
                    let value = &pair.value;
                    let at = if pair.path.is_ident("min") {
                        0
                    } else if pair.path.is_ident("max") {
                        1
                    } else if pair.path.is_ident("is") {
                        2
                    } else if pair.path.is_ident("message") {
                        message = Some(string_value(value)?);
                        continue;
                    } else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `min`, `max`, `is` or `message`",
                        ));
                    };
                    bounds[at] = quote!(::core::option::Option::Some((#value) as usize));
                }
                let [min, max, is] = bounds;
                let add = add_with(&col, &add, message);
                quote! { let __r = #p::validate::length(__v, #min, #max, #is); #add }
            }
            ("range", Meta::List(list)) => {
                let mut bounds = [quote!(None), quote!(None)];
                let mut message = None;
                let mut digits: Option<Expr> = None;
                let pairs =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                for pair in pairs {
                    let Meta::NameValue(pair) = &pair else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `min = v`, `max = v` or `message = \"..\"`",
                        ));
                    };
                    let value = &pair.value;
                    let at = if pair.path.is_ident("min") {
                        0
                    } else if pair.path.is_ident("max") {
                        1
                    } else if pair.path.is_ident("message") {
                        message = Some(string_value(value)?);
                        continue;
                    } else if pair.path.is_ident("digits") {
                        digits = Some(value.clone());
                        continue;
                    } else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `min`, `max`, `digits` or `message`",
                        ));
                    };
                    bounds[at] = quote!(::core::option::Option::Some(&(#value)));
                }
                let [min, max] = bounds;
                let add = add_valued(&p, &col, &add_with(&col, &add, message));
                match digits {
                    Some(d) if text => {
                        let ty_text = ty.to_token_stream().to_string().replace(' ', "");
                        return Err(Error::new(
                            d.span(),
                            format!(
                                "column `{ident}` is `{ty_text}`; `range(.., digits = n)` rounds a \
                                 Decimal to significant digits, so it needs a Decimal column"
                            ),
                        ));
                    }
                    Some(d) => {
                        quote! { let __r = #p::validate::range_digits(__v, #min, #max, #d); #add }
                    }
                    None => quote! { let __r = #p::validate::range(__v, #min, #max); #add },
                }
            }
            ("email" | "url" | "uuid", Meta::Path(_) | Meta::List(_)) => {
                if !text {
                    return Err(Error::new(
                        meta.span(),
                        format!("`#[validate({name})]` checks a `String` column"),
                    ));
                }
                let message = message_only(&meta)?;
                let add = add_valued(&p, &col, &add_with(&col, &add, message));
                let func = format_ident!("{}", name);
                quote! { let __r = #p::validate::#func(__v.map(::std::string::String::as_str)); #add }
            }
            (
                "inclusion" | "exclusion" | "format" | "custom",
                Meta::NameValue(_) | Meta::List(_),
            ) => {
                // `inclusion = [..]`, or `inclusion(list = [..], message = "..")`; `format = f`
                // or `format(with = f, message = "..")`.
                let (value, message) = match &meta {
                    Meta::NameValue(pair) => (pair.value.clone(), None),
                    Meta::List(list) => {
                        let key = if matches!(name.as_str(), "inclusion" | "exclusion") {
                            "list"
                        } else {
                            "with"
                        };
                        let (mut value, mut message) = (None, None);
                        let pairs =
                            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                        for pair in pairs {
                            match &pair {
                                Meta::NameValue(pair) if pair.path.is_ident(key) => {
                                    value = Some(pair.value.clone())
                                }
                                Meta::NameValue(pair) if pair.path.is_ident("message") => {
                                    message = Some(string_value(&pair.value)?);
                                }
                                _ => {
                                    return Err(Error::new(
                                        pair.span(),
                                        format!("expected `{key} = ..` or `message = \"..\"`"),
                                    ));
                                }
                            }
                        }
                        let Some(value) = value else {
                            return Err(Error::new(list.span(), format!("expected `{key} = ..`")));
                        };
                        (value, message)
                    }
                    Meta::Path(path) => {
                        return Err(Error::new(
                            path.span(),
                            format!("`{name}` takes a value: `{name} = ..` or `{name}(.., message = \"..\")`"),
                        ));
                    }
                };
                let add = add_with(&col, &add, message.clone());
                let add = if name == "custom" {
                    add
                } else {
                    add_valued(&p, &col, &add)
                };
                match name.as_str() {
                    "inclusion" => {
                        quote! { let __r = #p::validate::inclusion(__v, &(#value)); #add }
                    }
                    "exclusion" => {
                        quote! { let __r = #p::validate::exclusion(__v, &(#value)); #add }
                    }
                    "format" if text => quote! {
                        let __r = #p::validate::format_str(__v.map(::std::string::String::as_str), #value);
                        #add
                    },
                    "format" => quote! { let __r = #p::validate::format(__v, #value); #add },
                    _ => {
                        let report = match message {
                            Some(message) => {
                                quote! { __e.add_kind_with(#col, #p::error::ErrorKind::Invalid, #message); }
                            }
                            None => quote! { __e.add(#col, __m); },
                        };
                        quote! {
                            if let ::core::option::Option::Some(__x) = __v {
                                if let ::core::result::Result::Err(__m) = (#value)(__x) {
                                    #report
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "unknown `#[validate]` rule: expected `presence`, `absence`, `length(..)`, \
                     `range(..)`, `inclusion = [..]`, `exclusion = [..]`, `format = f`, `custom = f`, \
                     `email`, `url`, `uuid`, `unique` or `on = context`",
                ));
            }
        };
        out.push((rule, query, name.clone()));
    }
    Ok(out
        .into_iter()
        .filter(|(_, _, name)| name != "on")
        .map(|(stmt, query, name)| Rule {
            // What `%{value}` reads in a message: the attribute's value, for every entry the rule adds.
            stmt: {
                let stmt = quote! {
                    {
                        let __from = __e.len();
                        #stmt
                        if __e.len() > __from {
                            if let ::core::option::Option::Some(__val) = #p::__private::unique_value::<Self>(__d, #p::validate::column_name(#col)) {
                                __e.attempted_since(__from, &__val);
                            }
                        }
                    }
                };
                stmt
            },
            query,
            name,
            contexts: contexts.clone(),
        })
        .map(|rule: Rule| Rule {
            stmt: {
                let stmt = if strict {
                    let inner = &rule.stmt;
                    quote! {
                        {
                            let __strict_from = __e.len();
                            #inner
                            if __e.len() > __strict_from {
                                __e.mark_strict(__strict_from);
                            }
                        }
                    }
                } else {
                    rule.stmt.clone()
                };
                match &gate {
                    Some(gate) => quote! { if #gate { #stmt } },
                    None => stmt,
                }
            },
            query: rule.query,
            name: rule.name,
            contexts: rule.contexts,
        })
        .collect())
}

/// `special_case` is the context variant `SpecialCase`.
fn context_variant(name: &Ident) -> Ident {
    let camel: String = name
        .unraw()
        .to_string()
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect();
    Ident::new(&camel, name.span())
}

fn parse_morph(attr: &Attribute, field_ty: &Type) -> Result<MorphInfo> {
    let metas = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut targets = Vec::new();
    let mut touch = false;
    let mut touch_columns: Vec<Ident> = Vec::new();
    let mut no_from = false;
    let mut scope: Option<Expr> = None;
    let mut counter_cache = None;
    let mut foreign_type = None;
    let mut foreign_key = None;
    let mut id_columns: Vec<String> = Vec::new();
    let mut required = None;
    let mut dependent = false;
    let mut id_text = false;
    for meta in metas {
        let (path, stored) = match &meta {
            // `primary_key = name`: the previous target is referenced by that column.
            Meta::NameValue(pair) if pair.path.is_ident("primary_key") => {
                let key = pair
                    .path
                    .get_ident()
                    .cloned()
                    .unwrap_or_else(|| Ident::new("primary_key", pair.path.span()));
                let column = option_ident(&key, pair.value.clone())?;
                match targets.last_mut() {
                    Some(MorphTarget {
                        primary_key: slot @ None,
                        ..
                    }) => *slot = Some(column),
                    Some(_) => {
                        return Err(Error::new(
                            pair.span(),
                            "`primary_key` is given twice for one target",
                        ));
                    }
                    None => {
                        return Err(Error::new(
                            pair.span(),
                            "`primary_key = column` follows the target model it applies to",
                        ));
                    }
                }
                continue;
            }
            Meta::Path(path) if path.is_ident("id_text") => {
                id_text = true;
                continue;
            }
            Meta::Path(path) if path.is_ident("required") => {
                required = Some(false);
                continue;
            }
            Meta::NameValue(pair) if pair.path.is_ident("required") => {
                match &pair.value {
                    Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Bool(flag),
                        ..
                    }) => {
                        required = flag.value.then_some(false);
                    }
                    Expr::Path(value) if value.path.is_ident("always") => required = Some(true),
                    other => {
                        return Err(Error::new(
                            other.span(),
                            "`required` is a flag, or `required = always` to check the target when the reference did not change",
                        ));
                    }
                }
                continue;
            }
            // `touch = wheels_owned_at`: the lower-case option names a column of the targets.
            Meta::NameValue(pair) if pair.path.is_ident("touch") => {
                let key = pair
                    .path
                    .get_ident()
                    .cloned()
                    .unwrap_or_else(|| Ident::new("touch", pair.path.span()));
                touch = true;
                touch_columns.push(option_ident(&key, pair.value.clone())?);
                continue;
            }
            // `dependent = delete`: the target is destroyed with this record.
            Meta::NameValue(pair) if pair.path.is_ident("dependent") => {
                match &pair.value {
                    Expr::Path(value) if value.path.is_ident("delete") => dependent = true,
                    other => {
                        return Err(Error::new(
                            other.span(),
                            "a `#[morph_to]` `dependent` is `delete` (through the target's own delete)",
                        ));
                    }
                }
                continue;
            }
            // `foreign_type = imageable_class`, `foreign_key = imageable_identifier`: the two
            // columns when they are not `<field>_type` and `<field>_id` (D223).
            Meta::NameValue(pair)
                if pair.path.is_ident("foreign_type") || pair.path.is_ident("foreign_key") =>
            {
                let key = pair
                    .path
                    .get_ident()
                    .cloned()
                    .unwrap_or_else(|| Ident::new("foreign_key", pair.path.span()));
                let column = option_ident(&key, pair.value.clone())?.unraw().to_string();
                if key == "foreign_type" {
                    foreign_type = Some(column);
                } else {
                    foreign_key = Some(column);
                }
                continue;
            }
            // `id = (title, author)`: the composite key of the targets, one column each (D394).
            Meta::NameValue(pair) if pair.path.is_ident("id") => {
                let Expr::Tuple(tuple) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`id` names the key columns as a tuple: `id = (a, b)`",
                    ));
                };
                for element in &tuple.elems {
                    let Expr::Path(path) = element else {
                        return Err(Error::new(element.span(), "`id = (..)` holds column names"));
                    };
                    let Some(column) = path.path.get_ident() else {
                        return Err(Error::new(element.span(), "`id = (..)` holds column names"));
                    };
                    id_columns.push(column.unraw().to_string());
                }
                if id_columns.len() < 2 {
                    return Err(Error::new(
                        tuple.span(),
                        "`id = (..)` names two or more key columns",
                    ));
                }
                continue;
            }
            // `counter_cache = wheels_count`: the lower-case option names a column, not a model.
            Meta::NameValue(pair) if pair.path.is_ident("counter_cache") => {
                let key = pair
                    .path
                    .get_ident()
                    .cloned()
                    .unwrap_or_else(|| Ident::new("counter_cache", pair.path.span()));
                counter_cache = Some(option_ident(&key, pair.value.clone())?);
                continue;
            }
            Meta::Path(path) if path.is_ident("no_from") => {
                no_from = true;
                continue;
            }
            // `scope = f`: a typed scope over every target (D510b).
            Meta::NameValue(pair) if pair.path.is_ident("scope") => {
                scope = Some(pair.value.clone());
                continue;
            }
            // The lower-case flag `touch` is not a model: models are CamelCase.
            Meta::Path(path) if path.is_ident("touch") => {
                touch = true;
                continue;
            }
            Meta::Path(path) => (path.clone(), None),
            Meta::NameValue(pair) => (pair.path.clone(), Some(string_value(&pair.value)?)),
            Meta::List(list) => {
                return Err(Error::new(
                    list.span(),
                    "expected `Model` or `Model = \"stored\"`",
                ));
            }
        };
        let Some(last) = path.segments.last() else {
            return Err(Error::new(path.span(), "expected a model"));
        };
        let variant = last.ident.clone();
        let stored = stored.unwrap_or_else(|| variant.to_string());
        let ty: Type = syn::parse2(path.to_token_stream())?;
        targets.push(MorphTarget {
            ty,
            variant,
            stored,
            primary_key: None,
        });
    }
    if targets.is_empty() {
        return Err(Error::new(
            attr.span(),
            "`#[morph_to]` needs at least one target model",
        ));
    }
    let with_column = targets.iter().filter(|t| t.primary_key.is_some()).count();
    if with_column != 0 && with_column != targets.len() {
        return Err(Error::new(
            attr.span(),
            "`primary_key = column` is given for every target or for none: the key column holds one kind of value",
        ));
    }
    if with_column != 0 && id_text {
        return Err(Error::new(
            attr.span(),
            "`primary_key = column` and `id_text` do not combine: the column's text is the reference already",
        ));
    }
    if with_column != 0 {
        // A column's text is not a key: there is no `From<Key>` per target.
        no_from = true;
    }
    let Some(name) = last_ident(field_ty) else {
        return Err(Error::new(
            field_ty.span(),
            "a `#[morph_to]` field needs a named enum type",
        ));
    };
    if !id_columns.is_empty() {
        let unsupported = [
            (foreign_key.is_some(), "foreign_key"),
            (counter_cache.is_some(), "counter_cache"),
            (touch, "touch"),
            (required.is_some(), "required"),
            (id_text, "id_text"),
            (with_column != 0, "primary_key"),
        ];
        if let Some((_, option)) = unsupported.iter().find(|(set, _)| *set) {
            return Err(Error::new(
                attr.span(),
                format!("`id = (..)` does not combine with `{option}` yet: a composite-key reference only reads, writes and filters"),
            ));
        }
    }
    let key_enum = Ident::new(&name, field_ty.span());
    let record_enum = format_ident!("{}Record", name);
    Ok(MorphInfo {
        key_enum,
        record_enum,
        targets,
        touch,
        dependent,
        touch_columns,
        no_from,
        scope,
        counter_cache,
        foreign_type,
        foreign_key,
        id_columns,
        shared: Vec::new(),
        required,
        id_text,
    })
}

fn parse_field(field: &mut syn::Field, krate: &Tokens) -> Result<FieldInfo> {
    let Some(ident) = field.ident.clone() else {
        return Err(Error::new(field.span(), "`#[model]` needs named fields"));
    };
    let name = ident.unraw().to_string();
    if RESERVED.contains(&name.as_str()) {
        return Err(Error::new(
            ident.span(),
            format!(
                "field `{name}` collides with a model verb; rename the field and keep the column with `#[column(name = \"{name}\")]`"
            ),
        ));
    }
    let mut column = name.clone();
    let mut key_attr = false;
    let mut has_default = false;
    let mut default_function = false;
    let mut stored: Vec<String> = Vec::new();
    let mut stored_from: Option<syn::Path> = None;
    let mut generate: Option<Generate> = None;
    let mut normalize: Option<syn::Path> = None;
    let mut normalize_nil = false;
    let mut precision: Option<u32> = None;
    // `#[column(decimal(p, s))]`: the scale Rails rounds an assigned decimal to (D2503).
    let mut decimal_scale: Option<u32> = None;
    let mut secure_token: Option<usize> = None;
    let mut secure_password: Option<u32> = None;
    let mut secure_reset_expires: Option<u64> = Some(900);
    let mut secure_initialize = false;
    let mut initial: Option<syn::Path> = None;
    let mut transient = false;
    let mut decimal_cast = None;
    let mut char_len: Option<u32> = None;
    let mut decimal_pq: Option<(u32, u32)> = None;
    let mut unmanaged = false;
    let mut declared: Option<Stamp> = None;
    let mut lock_version = false;
    let mut soft_delete = false;
    let mut readonly = false;
    let mut gen_col = false;
    let mut morph_attr = None;
    let mut rules: Vec<Rule> = Vec::new();
    let mut kept = Vec::new();
    for attr in std::mem::take(&mut field.attrs) {
        if attr.path().is_ident("column") {
            let metas = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            for meta in metas {
                let option = meta
                    .path()
                    .get_ident()
                    .map(std::string::ToString::to_string)
                    .unwrap_or_default();
                match (option.as_str(), &meta) {
                    ("default", Meta::Path(_)) => has_default = true,
                    ("default_function", Meta::Path(_)) => {
                        has_default = true;
                        default_function = true;
                    }
                    ("stored", Meta::List(list)) => {
                        let (parent, keys) = list.parse_args_with(|input: ParseStream| {
                            let parent = if input.peek(Token![..]) {
                                input.parse::<Token![..]>()?;
                                let path: syn::Path = input.parse()?;
                                let _ = input.parse::<Option<Token![,]>>()?;
                                Some(path)
                            } else {
                                None
                            };
                            let keys = Punctuated::<Ident, Token![,]>::parse_terminated(input)?;
                            Ok((parent, keys))
                        })?;
                        stored_from = stored_from.or(parent);
                        stored.extend(keys.iter().map(std::string::ToString::to_string));
                    }
                    ("readonly", Meta::Path(_)) => readonly = true,
                    ("generated", Meta::Path(_)) => gen_col = true,
                    ("generate", Meta::Path(_)) => generate = Some(Generate::Callback),
                    ("generate", Meta::NameValue(pair)) => {
                        let Expr::Path(path) = &pair.value else {
                            return Err(Error::new(
                                pair.value.span(),
                                "`generate` takes the path of a `fn() -> T`, for example `generate = Uuid::new_v4`",
                            ));
                        };
                        generate = Some(Generate::Path(path.path.clone()));
                    }
                    ("normalize", Meta::NameValue(pair)) => {
                        let Expr::Path(path) = &pair.value else {
                            return Err(Error::new(
                                pair.value.span(),
                                "`normalize` takes the path of a function, for example `normalize = str::trim`-like `fn(String) -> String`",
                            ));
                        };
                        normalize = Some(path.path.clone());
                    }
                    ("apply_to_nil", Meta::Path(_)) => normalize_nil = true,
                    ("secure_password", Meta::Path(_)) => secure_password = Some(12),
                    ("secure_password", Meta::List(list)) => {
                        let mut cost = 12u32;
                        for inner in
                            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?
                        {
                            match &inner {
                                Meta::NameValue(pair) if pair.path.is_ident("cost") => {
                                    let Expr::Lit(syn::ExprLit {
                                        lit: syn::Lit::Int(n),
                                        ..
                                    }) = &pair.value
                                    else {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "the cost is an integer",
                                        ));
                                    };
                                    cost = n.base10_parse()?;
                                    if !(4..=31).contains(&cost) {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "a bcrypt cost is 4 to 31",
                                        ));
                                    }
                                }
                                Meta::NameValue(pair) if pair.path.is_ident("reset_token") => {
                                    let Expr::Lit(syn::ExprLit {
                                        lit: syn::Lit::Bool(flag),
                                        ..
                                    }) = &pair.value
                                    else {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "`reset_token = false` turns the reset token off; `reset_token(expires_in = secs)` sets its life",
                                        ));
                                    };
                                    if !flag.value {
                                        secure_reset_expires = None;
                                    }
                                }
                                Meta::List(reset) if reset.path.is_ident("reset_token") => {
                                    for part in reset.parse_args_with(
                                        Punctuated::<Meta, Token![,]>::parse_terminated,
                                    )? {
                                        match &part {
                                            Meta::NameValue(pair) if pair.path.is_ident("expires_in") => {
                                                let Expr::Lit(syn::ExprLit {
                                                    lit: syn::Lit::Int(n),
                                                    ..
                                                }) = &pair.value
                                                else {
                                                    return Err(Error::new(
                                                        pair.value.span(),
                                                        "`expires_in` is a number of seconds",
                                                    ));
                                                };
                                                secure_reset_expires = Some(n.base10_parse()?);
                                            }
                                            _ => {
                                                return Err(Error::new(
                                                    part.span(),
                                                    "`reset_token` takes `expires_in = secs`",
                                                ))
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    return Err(Error::new(
                                        inner.span(),
                                        "`secure_password` takes `cost = n`, `reset_token = false` and `reset_token(expires_in = secs)`",
                                    ))
                                }
                            }
                        }
                        secure_password = Some(cost);
                    }
                    ("initial", Meta::NameValue(pair)) => {
                        let Expr::Path(path) = &pair.value else {
                            return Err(Error::new(
                                pair.value.span(),
                                "`initial` takes the path of a `fn() -> T`, for example `initial = default_name`",
                            ));
                        };
                        initial = Some(path.path.clone());
                    }
                    ("precision", Meta::NameValue(pair)) => {
                        // `#[column(precision = n)]` (D266): a time column keeps `n` fractional
                        // digits, as Rails' `precision:` casts on assignment. It is a
                        // `normalize` with the type's truncation.
                        let Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Int(digits),
                            ..
                        }) = &pair.value
                        else {
                            return Err(Error::new(
                                pair.value.span(),
                                "`precision` takes a number of fractional digits, `precision = 3`",
                            ));
                        };
                        let digits: u32 = digits.base10_parse()?;
                        if digits > 6 {
                            return Err(Error::new(
                                pair.value.span(),
                                "a time column keeps at most 6 fractional digits (Rails: `No timestamp type has precision of 7`)",
                            ));
                        }
                        precision = Some(digits);
                    }
                    ("secure_token", Meta::Path(_)) => secure_token = Some(24),
                    ("secure_token", Meta::List(list)) => {
                        let mut length = 24usize;
                        for inner in
                            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?
                        {
                            match &inner {
                                Meta::Path(path) if path.is_ident("initialize") => {
                                    secure_initialize = true
                                }
                                Meta::NameValue(pair) if pair.path.is_ident("length") => {
                                    let Expr::Lit(syn::ExprLit {
                                        lit: syn::Lit::Int(n),
                                        ..
                                    }) = &pair.value
                                    else {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "the token length is an integer",
                                        ));
                                    };
                                    length = n.base10_parse()?;
                                    if length < 24 {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "a secure token is at least 24 characters (Rails `MinimumLengthError`)",
                                        ));
                                    }
                                }
                                _ => {
                                    return Err(Error::new(
                                        inner.span(),
                                        "`secure_token` takes `length = n` and `initialize`",
                                    ))
                                }
                            }
                        }
                        secure_token = Some(length);
                    }
                    ("name", Meta::NameValue(pair)) => column = string_value(&pair.value)?,
                    // TODO(spec §2.3, §9): char(n), max_len and decimal(p, s) are accepted
                    // and not yet checked before send.
                    ("char", Meta::NameValue(pair)) => {
                        let Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Int(width),
                            ..
                        }) = &pair.value
                        else {
                            return Err(Error::new(
                                pair.value.span(),
                                "`char` takes the column width, `char = 8`",
                            ));
                        };
                        let width: u32 = width.base10_parse()?;
                        if width == 0 {
                            return Err(Error::new(
                                pair.value.span(),
                                "a `char` column is at least 1 wide",
                            ));
                        }
                        char_len = Some(width);
                    }
                    ("decimal", Meta::List(list)) => {
                        let nums = list.parse_args_with(
                            Punctuated::<syn::LitInt, Token![,]>::parse_terminated,
                        )?;
                        let nums: Vec<u32> = nums
                            .iter()
                            .map(syn::LitInt::base10_parse)
                            .collect::<Result<_>>()?;
                        match nums.as_slice() {
                            [p, s] => {
                                decimal_pq = Some((*p, *s));
                                decimal_scale = Some(*s);
                            }
                            [p] => decimal_pq = Some((*p, 0)),
                            _ => {
                                return Err(Error::new(
                                    list.span(),
                                    "`decimal(precision, scale)` takes the column's precision and scale",
                                ))
                            }
                        }
                    }
                    ("char", Meta::List(_)) | ("max_len", Meta::NameValue(_)) => {}
                    _ => {
                        return Err(Error::new(meta.span(), "unknown `#[column]` option"));
                    }
                }
            }
        } else if attr.path().is_ident("transient") {
            transient = true;
            if matches!(attr.meta, Meta::List(_)) {
                attr.parse_nested_meta(|m| {
                    if !m.path.is_ident("decimal") {
                        return Err(m.error("expected `decimal(precision = p, scale = s)`"));
                    }
                    let (mut precision, mut scale) = (None, None);
                    if !m.input.peek(syn::token::Paren) {
                        decimal_cast = Some((None, None));
                        return Ok(());
                    }
                    m.parse_nested_meta(|d| {
                        let lit: syn::LitInt = d.value()?.parse()?;
                        if d.path.is_ident("precision") {
                            precision = Some(lit.base10_parse::<u32>()?);
                        } else if d.path.is_ident("scale") {
                            scale = Some(lit.base10_parse::<u32>()?);
                        } else {
                            return Err(d.error("expected `precision` or `scale`"));
                        }
                        Ok(())
                    })?;
                    decimal_cast = Some((precision, scale));
                    Ok(())
                })?;
            }
        } else if attr.path().is_ident("key") {
            key_attr = true;
        } else if attr.path().is_ident("morph_to") {
            morph_attr = Some(attr);
        } else if attr.path().is_ident("timestamp") {
            let which: Ident = attr.parse_args()?;
            match which.to_string().as_str() {
                "none" => unmanaged = true,
                "created" => declared = Some(Stamp::Created),
                "updated" => declared = Some(Stamp::Updated),
                _ => {
                    return Err(Error::new(
                        which.span(),
                        "expected `#[timestamp(created)]`, `#[timestamp(updated)]` or `#[timestamp(none)]`",
                    ));
                }
            }
        } else if attr.path().is_ident("lock_version") {
            lock_version = true;
        } else if attr.path().is_ident("validate") {
            rules.extend(parse_validate(
                &attr,
                &ident,
                krate,
                is_string(&field.ty),
                &field.ty,
            )?);
        } else if attr.path().is_ident("soft_delete") {
            soft_delete = true;
        } else {
            kept.push(attr);
        }
    }
    field.attrs = kept;
    let (ty, nullable) = match option_inner(&field.ty) {
        Some(inner) => (inner.clone(), true),
        None => (field.ty.clone(), false),
    };
    if unmanaged && declared.is_some() {
        return Err(Error::new(
            field.span(),
            "`#[timestamp(none)]` and `#[timestamp(created|updated)]` exclude each other",
        ));
    }
    if lock_version && (declared.is_some() || morph_attr.is_some()) {
        return Err(Error::new(
            field.span(),
            "`#[lock_version]` cannot also be a timestamp or a `#[morph_to]`",
        ));
    }
    if declared.is_some() && !(is_timestamp(&ty) || is_naive_datetime(&ty) || is_date(&ty)) {
        return Err(Error::new_spanned(
            &field.ty,
            "a managed timestamp must be `Timestamp`, `NaiveDateTime` or `Date` (or an `Option` of one)",
        ));
    }
    if soft_delete && !(nullable && is_timestamp(&ty)) {
        return Err(Error::new_spanned(
            &field.ty,
            "`#[soft_delete]` needs an `Option<Timestamp>` field",
        ));
    }
    if soft_delete
        && (declared.is_some() || unmanaged || lock_version || key_attr || morph_attr.is_some())
    {
        return Err(Error::new(
            field.span(),
            "`#[soft_delete]` is a plain deletion marker: not a managed timestamp, the key, a lock version or a `#[morph_to]`",
        ));
    }
    if lock_version && !is_integer(&ty) {
        return Err(Error::new_spanned(
            &field.ty,
            "`#[lock_version]` needs an integer field (`i32` or `i64`, or an `Option` of one)",
        ));
    }
    let timestamp_name = name == "created_at" || name == "updated_at";
    // `created_at` / `updated_at` are managed whether the column is NOT NULL or nullable (Rails allows a NULL stamp: D2505).
    let implicit = !unmanaged && declared.is_none() && timestamp_name && is_timestamp(&ty);
    let stamp = declared.or_else(|| {
        implicit.then(|| {
            if name == "created_at" {
                Stamp::Created
            } else {
                Stamp::Updated
            }
        })
    });
    let managed = stamp.is_some();
    if timestamp_name && !unmanaged && declared.is_none() && !managed {
        // SPEC §2.3: only a `Timestamp` field of that name is managed. Any other
        // type would be written with the clock's timestamp, so it is refused.
        return Err(Error::new_spanned(
            &field.ty,
            format!(
                "`{name}` is managed by Loco and must be `Timestamp`; \
                 add `#[timestamp(none)]` to manage this column yourself"
            ),
        ));
    }
    // `generate = f` may fill a key (a `Uuid` primary key, D221); the bare callback form may not.
    let key_field = key_attr || name == "id";
    if generate.is_some()
        && (managed
            || (key_field && !matches!(generate, Some(Generate::Path(_))))
            || lock_version
            || morph_attr.is_some())
    {
        return Err(Error::new(
            field.span(),
            "`#[column(generate)]` is for a plain column (a key takes `generate = f`), not a managed timestamp, a lock version or a `#[morph_to]`",
        ));
    }
    if gen_col
        && (generate.is_some()
            || secure_token.is_some()
            || normalize.is_some()
            || key_attr
            || name == "id"
            || managed
            || lock_version
            || morph_attr.is_some())
    {
        return Err(Error::new(
            field.span(),
            "`#[column(generated)]` is for a plain column the database computes: not a key, a managed timestamp, a lock version, `generate`, `normalize` or `secure_token`",
        ));
    }
    if secure_token.is_some()
        && (generate.is_some()
            || key_attr
            || name == "id"
            || managed
            || lock_version
            || morph_attr.is_some())
    {
        return Err(Error::new(
            field.span(),
            "`#[column(secure_token)]` is for a plain `String` column that does not also say `generate`",
        ));
    }
    if matches!(generate, Some(Generate::Callback)) && nullable {
        return Err(Error::new(
            field.ty.span(),
            "`#[column(generate)]` needs a NOT NULL column: a nullable one is already optional on create",
        ));
    }
    if let Some(digits) = precision {
        if normalize.is_some() {
            return Err(Error::new(
                field.span(),
                "`precision` is a normalizer of its own; it does not go with `normalize = ..`",
            ));
        }
        let helper = if nullable {
            "truncate_to_opt"
        } else {
            "truncate_to"
        };
        let text = format!("::loco_orm::types::{helper}::<{digits}, _>");
        normalize = Some(syn::parse_str::<syn::Path>(&text)?);
    }
    if let Some(scale) = decimal_scale {
        if normalize.is_some() {
            return Err(Error::new(
                field.span(),
                "`decimal(p, s)` is a normalizer of its own; it does not go with `normalize = ..` or `precision`",
            ));
        }
        let helper = if nullable {
            "round_decimal_opt"
        } else {
            "round_decimal"
        };
        let text = format!("::loco_orm::types::{helper}::<{scale}>");
        normalize = Some(syn::parse_str::<syn::Path>(&text)?);
    }
    if let Some(width) = char_len {
        if normalize.is_some() {
            return Err(Error::new(
                field.span(),
                "`char` is a normalizer of its own; it does not go with `normalize = ..` or `precision`",
            ));
        }
        if !is_string(&ty) {
            return Err(Error::new(
                field.ty.span(),
                "`#[column(char = N)]` is for a `String` (or `Option<String>`) field",
            ));
        }
        let helper = if nullable { "pad_char_opt" } else { "pad_char" };
        let text = format!("::loco_orm::types::{helper}::<{width}>");
        normalize = Some(syn::parse_str::<syn::Path>(&text)?);
    }
    let kind = match morph_attr {
        // `Option<Morph>`: both columns are NULL together (SPEC §5.5, D207).
        Some(attr) => FieldKind::Morph(Box::new(parse_morph(&attr, &ty)?)),
        None => FieldKind::Plain,
    };
    Ok(FieldInfo {
        ident,
        ty,
        nullable,
        column,
        key: key_attr || name == "id",
        key_attr,
        has_default: has_default || lock_version || gen_col,
        default_function,
        stored,
        stored_from,
        managed,
        stamp,
        lock_version,
        soft_delete,
        readonly: readonly || gen_col,
        generated: gen_col,
        kind,
        rules,
        generate,
        normalize,
        normalize_nil,
        secure_token,
        secure_password,
        secure_reset_expires,
        secure_initialize,
        initial,
        transient,
        decimal_cast,
        char_len,
        decimal_pq,
        alias_of: None,
    })
}

// ---------------------------------------------------------------------------
/// `#[delegated_type(role(A, B), over = field)]` (D235): a typed closed set of delegates that
/// reads one `#[morph_to]` field.
struct DelegatedDecl {
    role: Ident,
    types: Vec<syn::Path>,
    /// The `#[morph_to]` field whose two columns store the reference (default: the role).
    over: Ident,
}

fn parse_delegated(attr: &Attribute) -> Result<DelegatedDecl> {
    attr.parse_args_with(|input: ParseStream| {
        let role: Ident = input.parse()?;
        let content;
        syn::parenthesized!(content in input);
        let types = Punctuated::<syn::Path, Token![,]>::parse_terminated(&content)?
            .into_iter()
            .collect::<Vec<_>>();
        if types.is_empty() {
            return Err(Error::new(
                role.span(),
                "`#[delegated_type]` needs at least one delegate model",
            ));
        }
        let mut over = role.clone();
        if input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let key: Ident = input.parse()?;
            if key != "over" {
                return Err(Error::new(
                    key.span(),
                    "unknown `#[delegated_type]` option: only `over = field` is taken (the columns are the morph field's)",
                ));
            }
            input.parse::<Token![=]>()?;
            over = input.parse()?;
        }
        Ok(DelegatedDecl { role, types, over })
    })
}

// #[model]

/// Rewrite a bare `Self` inside a field type (`Id<Self>`, `Option<Id<Self>>`) to the model's name.
fn replace_self_type(ty: &mut syn::Type, name: &syn::Ident) {
    if let syn::Type::Path(path) = ty {
        if path.qself.is_none() && path.path.is_ident("Self") {
            path.path = syn::Path::from(name.clone());
            return;
        }
        for segment in &mut path.path.segments {
            if let syn::PathArguments::AngleBracketed(args) = &mut segment.arguments {
                for arg in &mut args.args {
                    if let syn::GenericArgument::Type(inner) = arg {
                        replace_self_type(inner, name);
                    }
                }
            }
        }
    }
}

/// D1971, Rails-style: declarations imply columns. A lone `belongs_to(rel: Parent)` adds
/// `rel_id: Id<Parent>` (`Option` when `optional`), `#[model(timestamps)]` adds
/// `created_at` / `updated_at`, and a `has_many(.., counter_cache)` adds its `i64` count column
/// (default 0). A field the struct lists itself always wins, so nothing already written changes.
fn inject_implied_fields(
    fields: &mut Punctuated<syn::Field, Token![,]>,
    relations: &[RelationDecl],
    timestamps: bool,
    krate: Option<&syn::Path>,
) {
    let p = crate_tokens(krate);
    let add = |fields: &mut Punctuated<syn::Field, Token![,]>,
               name: &Ident,
               ty: Tokens,
               attr: Option<Tokens>| {
        if fields.iter().any(|f| f.ident.as_ref() == Some(name)) {
            return;
        }
        // reason: `name` is an ident and `ty` a parsed type, so `pub name: ty` always parses.
        let parsed = syn::Field::parse_named
            .parse2(quote!(#attr pub #name: #ty))
            .expect("an implied field parses");
        fields.push(parsed);
    };
    for relation in relations {
        let target = &relation.target;
        match relation.kind {
            RelationKind::BelongsTo
                if relation.foreign_key_rest.is_empty()
                    && relation.primary_key.is_none()
                    && relation.through.is_none() =>
            {
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name.unraw()));
                let ty = if relation.optional {
                    quote!(::core::option::Option<#p::Id<#target>>)
                } else {
                    quote!(#p::Id<#target>)
                };
                add(fields, &fk, ty, None);
            }
            RelationKind::HasMany if !relation.counter_inactive => {
                if let Some(column) = &relation.counter_cache {
                    add(
                        fields,
                        column,
                        quote!(i64),
                        Some(quote!(#[column(default)])),
                    );
                }
            }
            _ => {}
        }
    }
    if timestamps {
        for name in ["created_at", "updated_at"] {
            let ident = Ident::new(name, proc_macro2::Span::call_site());
            add(fields, &ident, quote!(#p::Timestamp), None);
        }
    }
}

fn model_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let args = parse_model_args(args)?;
    let mut item: ItemStruct = syn::parse2(input)?;
    if !item.generics.params.is_empty() {
        return Err(Error::new(
            item.generics.span(),
            "`#[model]` structs cannot be generic",
        ));
    }

    let mut relations = Vec::new();
    let mut delegated = Vec::new();
    let mut kept = Vec::new();
    for attr in std::mem::take(&mut item.attrs) {
        if attr.path().is_ident("delegated_type") {
            delegated.push(parse_delegated(&attr)?);
        } else if attr.path().is_ident("belongs_to") {
            relations.push(parse_relation(&attr, RelationKind::BelongsTo)?);
        } else if attr.path().is_ident("has_many") {
            relations.push(parse_relation(&attr, RelationKind::HasMany)?);
        } else if attr.path().is_ident("has_one") {
            relations.push(parse_relation(&attr, RelationKind::HasOne)?);
        } else if attr.path().is_ident("has_and_belongs_to_many") {
            relations.push(parse_relation(&attr, RelationKind::Habtm)?);
        } else {
            kept.push(attr);
        }
    }
    item.attrs = kept;

    let Fields::Named(named) = &mut item.fields else {
        return Err(Error::new(
            item.ident.span(),
            "`#[model]` needs a struct with named fields",
        ));
    };
    inject_implied_fields(
        &mut named.named,
        &relations,
        args.timestamps,
        args.krate.as_ref(),
    );
    let mut parsed = Vec::new();
    for field in &mut named.named {
        // `id: Id<Self>` reads as the model's own key (D756).
        replace_self_type(&mut field.ty, &item.ident);
        parsed.push(parse_field(field, &crate_tokens(args.krate.as_ref()))?);
    }
    let (mut fields, transients): (Vec<FieldInfo>, Vec<FieldInfo>) =
        parsed.into_iter().partition(|f| !f.transient);
    // A `#[morph_to]` over a column pair an earlier one stores is an alias of it (D447).
    for at in 0..fields.len() {
        let FieldKind::Morph(morph) = &fields[at].kind else {
            continue;
        };
        let pair = (
            morph.columns(&fields[at].column).0,
            morph.key_columns(&fields[at].column),
        );
        let primary = (0..at).find(|&earlier| {
            fields[earlier].alias_of.is_none()
                && matches!(&fields[earlier].kind, FieldKind::Morph(other)
                    if (other.columns(&fields[earlier].column).0, other.key_columns(&fields[earlier].column)) == pair)
        });
        if let Some(primary) = primary {
            if !fields[at].nullable || !fields[primary].nullable {
                return Err(Error::new(
                    fields[at].ident.span(),
                    "two `#[morph_to]` fields over one column pair must both be `Option`: \
                     the pair can be unset",
                ));
            }
            fields[at].alias_of = Some(primary);
        }
    }
    // A key column of `id = (..)` that is also an ordinary field is read from the field (D447).
    for at in 0..fields.len() {
        let FieldKind::Morph(morph) = &fields[at].kind else {
            continue;
        };
        if morph.id_columns.is_empty() {
            continue;
        }
        let shared: Vec<Option<usize>> = morph
            .id_columns
            .iter()
            .map(|name| {
                fields.iter().position(|f| {
                    matches!(f.kind, FieldKind::Plain) && !f.transient && f.column == *name
                })
            })
            .collect();
        if let FieldKind::Morph(morph) = &mut fields[at].kind {
            morph.shared = shared;
        }
    }
    if let Some(sti) = &args.sti {
        match fields.iter_mut().find(|f| f.ident == sti.column) {
            // The subtype writes its own kind on create: the field is optional there.
            Some(field) => field.has_default = true,
            None => {
                return Err(Error::new(
                    sti.column.span(),
                    "`sti(column = ..)` names a field of this struct",
                ));
            }
        }
    }
    if (args.keyless || args.view) && fields.iter().any(|f| f.soft_delete) {
        return Err(Error::new(
            item.ident.span(),
            "`#[soft_delete]` needs a keyed table: not a view or a `key = none` model",
        ));
    }
    if fields.iter().filter(|f| f.soft_delete).count() > 1 {
        return Err(Error::new(
            item.ident.span(),
            "a model has one `#[soft_delete]` field",
        ));
    }
    if fields.iter().filter(|f| f.lock_version).count() > 1 {
        return Err(Error::new(
            item.ident.span(),
            "a model has one `#[lock_version]` field",
        ));
    }

    if args.view && args.keyless {
        return Err(Error::new(
            item.ident.span(),
            "`#[model(view)]` already has no key unless a field is marked `#[key]`; drop `key = none`",
        ));
    }
    if !args.composite.is_empty() && (args.view || args.keyless) {
        return Err(Error::new(
            item.ident.span(),
            "a composite `key = (..)` cannot go with `view` or `key = none`",
        ));
    }
    if args.view || args.keyless || !args.composite.is_empty() {
        // A view, keyless or composite-key table does not assume `id` is its key.
        for field in &mut fields {
            field.key = field.key_attr;
        }
    }
    let keys: Vec<&FieldInfo> = fields.iter().filter(|f| f.key).collect();
    let mut composite: Vec<&FieldInfo> = Vec::new();
    for name in &args.composite {
        let Some(field) = fields.iter().find(|f| &f.ident == name) else {
            return Err(Error::new(
                name.span(),
                format!("`key = (..)` names `{name}`, which is not a field of this struct"),
            ));
        };
        if field.key_attr
            || !matches!(field.kind, FieldKind::Plain)
            || matches!(field.ty, syn::Type::Tuple(_))
        {
            return Err(Error::new(
                name.span(),
                "a composite key field must be a plain column, without `#[key]` (the tuple names the key)",
            ));
        }
        composite.push(field);
    }
    for name in &args.constraints {
        let Some(field) = fields.iter().find(|f| &f.ident == name) else {
            return Err(Error::new(
                name.span(),
                format!("`query_constraints` names `{name}`, which is not a field of this struct"),
            ));
        };
        if !matches!(field.kind, FieldKind::Plain) || matches!(field.ty, syn::Type::Tuple(_)) {
            return Err(Error::new(
                name.span(),
                "a `query_constraints` field must be a plain column field",
            ));
        }
    }
    // Rails derives a `has_many` / `has_one` foreign key from the owner's `query_constraints`
    // (reflection.rb `derive_fk_query_constraints`): the list is at most two columns and holds the
    // primary key; the key's place takes `<owner>_id` (`model_name.foreign_key`, whatever the key is
    // called) and the other column keeps its name on the
    // target. The link then runs over the constraints (`primary_key = (..)`, D206).
    if !args.constraints.is_empty() {
        let owner = item.ident.to_string();
        let key_name = fields.iter().find(|f| f.key).map(|f| f.ident.clone());
        for relation in relations.iter_mut().filter(|r| {
            matches!(r.kind, RelationKind::HasMany | RelationKind::HasOne)
                && r.foreign_key.is_none()
                && r.through.is_none()
                && r.morph_as.is_none()
        }) {
            if args.constraints.len() > 2 {
                return Err(Error::new(
                    relation.name.span(),
                    format!("The query constraints list on the `{owner}` model has more than 2 attributes. loco-orm is unable to derive the query constraints for the association `{}`. You need to explicitly define the query constraints for this association.", relation.name),
                ));
            }
            let Some(key) = key_name.as_ref().filter(|k| args.constraints.contains(k)) else {
                return Err(Error::new(
                    relation.name.span(),
                    format!("The query constraints on the `{owner}` model does not include the primary key so loco-orm is unable to derive the foreign key constraints for the association `{}`. You need to explicitly define the query constraints for this association.", relation.name),
                ));
            };
            let derived = format_ident!("{}_id", snake_case(&owner));
            let fks: Vec<Ident> = args
                .constraints
                .iter()
                .map(|c| if c == key { derived.clone() } else { c.clone() })
                .collect();
            if fks.len() == 1 {
                // One constraint, the key: the ordinary one-column link.
                relation.foreign_key = Some(fks[0].clone());
            } else {
                relation.foreign_key = Some(fks[0].clone());
                relation.foreign_key_rest = fks[1..].to_vec();
                if relation.primary_key.is_none() {
                    relation.primary_key = Some(args.constraints[0].clone());
                    relation.primary_key_rest = args.constraints[1..].to_vec();
                }
            }
        }
    }
    if args.keyless && !keys.is_empty() {
        return Err(Error::new(
            keys[0].ident.span(),
            "`#[key]` contradicts `#[model(key = none)]`",
        ));
    }
    if keys.len() > 1 || (keys.is_empty() && !args.view && !args.keyless && composite.is_empty()) {
        return Err(Error::new(
            item.ident.span(),
            "`#[model]` needs exactly one key: a field named `id` or one marked `#[key]` \
             (or `#[model(key = none)]`, or `#[model(view)]`)",
        ));
    }
    let key = keys.first().copied();
    if !composite.is_empty()
        && let Some(relation) = relations.iter().find(|r| {
            !matches!(r.kind, RelationKind::BelongsTo)
                && r.foreign_key_rest.is_empty()
                && r.primary_key.is_none()
                && r.through.is_none()
        })
    {
        return Err(Error::new(
            relation.name.span(),
            "a `has_many` or `has_one` over a composite key names its foreign key as a \
             tuple: `foreign_key = (shop_id, order_id)` (D206)",
        ));
    }
    if let Some(key) = key
        && (key.nullable || matches!(key.kind, FieldKind::Morph(_)))
    {
        return Err(Error::new(
            key.ident.span(),
            "the key field must be a plain NOT NULL column",
        ));
    }
    if key.is_none()
        && let Some(relation) = relations.iter().find(|r| {
            !matches!(r.kind, RelationKind::BelongsTo)
                // A composite-key model's relations carry a composite link (D206).
                && (composite.is_empty()
                    || (r.foreign_key_rest.is_empty()
                        && r.primary_key.is_none()
                        && r.through.is_none()))
        })
    {
        return Err(Error::new(
            relation.name.span(),
            "`has_many` and `has_one` need the source model's key; this model has none",
        ));
    }
    for relation in &relations {
        let name = relation.name.to_string();
        if RESERVED.contains(&name.as_str()) || fields.iter().any(|f| f.ident == relation.name) {
            return Err(Error::new(
                relation.name.span(),
                format!("relation `{name}` collides with a field or a model verb"),
            ));
        }
    }

    let debug = if args.filter_debug {
        debug_impl(&item, &fields, args.krate.as_ref())
    } else {
        quote!()
    };
    let derive_debug = if args.filter_debug {
        quote!()
    } else {
        quote!(::core::fmt::Debug,)
    };
    let generator = Generator::new(
        &item,
        &args,
        Parts {
            fields: &fields,
            transients: &transients,
            relations: &relations,
            delegated: &delegated,
            key,
            composite,
            sti: args.sti.as_ref().map(|s| (&s.column, s.kinds.as_slice())),
        },
    );
    // Every generated function is `#[inline]`: compiled where it is called, not as a root of
    // the model's crate (D3790).
    let generated = generator.generate()?;
    let generated = inline_fns::inline_fns(quote! { #debug #generated });
    Ok(quote! {
        #[allow(clippy::use_self, clippy::derive_partial_eq_without_eq)]
        #[derive(::core::clone::Clone, #derive_debug ::core::cmp::PartialEq)]
        #item
        #generated
    })
}

/// The `Debug` of a model (D254): the derived output, one `Show` hook per column for `filter_attributes`.
fn debug_impl(item: &ItemStruct, fields: &[FieldInfo], krate: Option<&syn::Path>) -> Tokens {
    let krate = crate_tokens(krate);
    let p = quote!(#krate::__private);
    let model = &item.ident;
    let name = model.to_string();
    let Fields::Named(named) = &item.fields else {
        return quote!();
    };
    let steps = named.named.iter().filter_map(|field| {
        let ident = field.ident.as_ref()?;
        let label = ident.to_string();
        let label = label.strip_prefix("r#").unwrap_or(&label).to_owned();
        Some(match fields.iter().find(|f| f.ident == *ident) {
            Some(f) if f.nullable => {
                quote! { __d.field(#label, &__active.show_opt(#label, &self.#ident)); }
            }
            Some(_) => quote! { __d.field(#label, &__active.show(#label, &self.#ident)); },
            None => quote! { __d.field(#label, &self.#ident); },
        })
    });
    quote! {
        impl ::core::fmt::Debug for #model {
            fn fmt(&self, __f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                let __active = #p::ActiveFilters::<#model>::of();
                let mut __d = __f.debug_struct(#name);
                #(#steps)*
                __d.finish()
            }
        }
    }
}

struct Generator<'a> {
    vis: &'a Visibility,
    model: &'a Ident,
    model_name: String,
    table: String,
    module: Ident,
    new_shape: Ident,
    changes_trait: Ident,
    loaded: Ident,
    fields: &'a [FieldInfo],
    /// `#[transient]` fields: not columns.
    transients: &'a [FieldInfo],
    relations: &'a [RelationDecl],
    delegated: &'a [DelegatedDecl],
    key: Option<&'a FieldInfo>,
    /// The fields of a composite key (`key = (a, b)`), empty for any other model.
    composite: Vec<&'a FieldInfo>,
    /// The fields of `query_constraints = (..)`, in the order declared (D251).
    constraints: Vec<&'a FieldInfo>,
    /// Not a view: `new`, `insert_many`, setters and bulk writes are generated.
    writable: bool,
    /// `#[model(callbacks)]`: writes run the application's `Callbacks` and need a transaction.
    callbacks: bool,
    /// `#[model(inspect)]`: `inspect` asks the application's `Inspect`.
    inspect: bool,
    wire: bool,
    /// `#[model(enumerate_columns)]`: `to_sql` lists every column.
    enumerate_columns: bool,
    /// `#[model(select_star)]`: a read selects `"table".*`; a column the table lost reads as NULL.
    select_star: bool,
    /// `#[model(alias_attribute(..))]` pairs.
    aliases: Vec<(String, String)>,
    /// The path of the ORM crate.
    krate: Tokens,
    scopes: Vec<(Expr, bool)>,
    default_load: Vec<Ident>,
    default_eager: Vec<Ident>,
    strict_by_default: bool,
    /// `#[model(strict_loading_mode = "n_plus_one_only")]` (Rails `self.strict_loading_mode`, D2114).
    n_plus_one: bool,
    implicit: Vec<Ident>,
    implicit_only: bool,
    no_record_timestamps: bool,
    database: Option<String>,
    validators: Vec<(syn::Path, Vec<Ident>)>,
    params: bool,
    join_hooks: bool,
    sti: Option<(&'a Ident, &'a [Expr])>,
    sti_within: Vec<syn::Path>,
    sti_base: Option<syn::Path>,
    sti_default: Option<Expr>,
    filter: Option<Vec<Expr>>,
    extras: Extras,
}

/// What `Generator::new` takes from the parsed struct besides the item and its arguments.
struct Parts<'a> {
    fields: &'a [FieldInfo],
    transients: &'a [FieldInfo],
    relations: &'a [RelationDecl],
    delegated: &'a [DelegatedDecl],
    key: Option<&'a FieldInfo>,
    composite: Vec<&'a FieldInfo>,
    sti: Option<(&'a Ident, &'a [Expr])>,
}

impl<'a> Generator<'a> {
    fn new(item: &'a ItemStruct, args: &ModelArgs, parts: Parts<'a>) -> Self {
        let Parts {
            fields,
            transients,
            relations,
            delegated,
            key,
            composite,
            sti,
        } = parts;
        let model = &item.ident;
        let model_name = model.to_string();
        let snake = snake_case(&model_name);
        let table = args.table.clone().unwrap_or_else(|| {
            let base = if args.singular {
                snake.clone()
            } else {
                pluralize(&snake)
            };
            format!(
                "{}{base}{}",
                args.table_prefix.as_deref().unwrap_or(""),
                args.table_suffix.as_deref().unwrap_or("")
            )
        });
        Self {
            vis: &item.vis,
            model,
            model_name: model_name.clone(),
            table,
            module: Ident::new(&snake, model.span()),
            new_shape: format_ident!("New{}", model_name),
            changes_trait: format_ident!("{}Changes", model_name),
            loaded: format_ident!("Loaded{}", model_name),
            fields,
            transients,
            relations,
            delegated,
            key,
            composite,
            constraints: args
                .constraints
                .iter()
                .filter_map(|name| fields.iter().find(|f| &f.ident == name))
                .collect(),
            writable: !args.view,
            callbacks: args.callbacks,
            inspect: args.inspect,
            wire: args.wire,
            enumerate_columns: args.enumerate_columns,
            select_star: args.select_star,
            aliases: args.aliases.clone(),
            krate: crate_tokens(args.krate.as_ref()),
            scopes: args.scopes.clone(),
            default_load: args.default_load.clone(),
            default_eager: args.default_eager.clone(),
            strict_by_default: args.strict_by_default && !args.n_plus_one,
            n_plus_one: args.strict_by_default && args.n_plus_one,
            implicit: args.implicit.clone(),
            implicit_only: args.implicit_only,
            no_record_timestamps: args.no_record_timestamps,
            database: args.database.clone(),
            validators: args.validators.clone(),
            params: args.params,
            join_hooks: args.join_hooks,
            sti,
            filter: args.filter.clone(),
            extras: args.extras.clone(),
            // `base = Base` (D1836) names the model the polymorphic reference stores; it is the first
            // widening target, as `within = [Base, ..]` would say.
            sti_within: args
                .sti
                .as_ref()
                .map(|s| {
                    let mut within = s.within.clone();
                    if let Some(base) = &s.base
                        && !within
                            .iter()
                            .any(|w| quote!(#w).to_string() == quote!(#base).to_string())
                    {
                        within.insert(0, base.clone());
                    }
                    within
                })
                .unwrap_or_default(),
            sti_base: args.sti.as_ref().and_then(|s| s.base.clone()),
            sti_default: args.sti.as_ref().and_then(|s| s.default.clone()),
        }
    }

    /// The `Model` items of Rails' `Integration` (D255): cache key settings, the cache
    /// timestamp and the `to_param` text.
    fn integration_items(&self) -> Tokens {
        let p = &self.krate;
        let x = &self.extras;
        let versioning = x.cache_versioning;
        let collection = x.collection_cache_versioning;
        let format = x
            .cache_format
            .as_ref()
            .map_or_else(|| format_ident!("usec"), Clone::clone);
        let variant = match format.to_string().as_str() {
            "number" => format_ident!("Number"),
            "nsec" => format_ident!("Nsec"),
            "db" => format_ident!("Db"),
            _ => format_ident!("Usec"),
        };
        let name = x
            .cache_key
            .clone()
            .unwrap_or_else(|| pluralize(&snake_case(&self.model_name)));
        let stamps: Vec<&Ident> = self
            .fields
            .iter()
            .filter(|f| f.stamp == Some(Stamp::Updated))
            .map(|f| &f.ident)
            .collect();
        let first_stamp = stamps.first().copied().cloned();
        let timestamp = first_stamp.as_ref().map(|first_stamp| {
            quote! {
                fn __cache_timestamp(&self) -> ::core::option::Option<#p::Timestamp> {
                    [#(#p::CacheStamp::cache_stamp(&self.#stamps)),*].into_iter().flatten().max()
                }
                fn __collection_timestamp(&self) -> ::core::option::Option<#p::Timestamp> {
                    #p::CacheStamp::cache_stamp(&self.#first_stamp)
                }
            }
        });
        let ignored = x.ignored_columns;
        let ignored_names = &x.ignored_names;
        let delimiter = x.param_delimiter.as_ref().map(|d| {
            quote! { const PARAM_DELIMITER: &'static str = #d; }
        });
        let suffix = x.to_param.as_ref().map(|field| {
            quote! {
                fn __param_suffix(&self) -> ::core::option::Option<::std::string::String> {
                    #p::ParamText::param_text(&self.#field)
                }
            }
        });
        quote! {
            const CACHE_VERSIONING: bool = #versioning;
            const COLLECTION_CACHE_VERSIONING: bool = #collection;
            const CACHE_FORMAT: #p::CacheFormat = #p::CacheFormat::#variant;
            const CACHE_KEY_NAME: &'static str = #name;
            const IGNORED_COLUMNS: bool = #ignored;
            const IGNORED_COLUMN_NAMES: &'static [&'static str] = &[#(#ignored_names),*];
            #delimiter
            #timestamp
            #suffix
        }
    }

    /// Whether the model implements `Keyed`: one key field or a composite key.
    fn has_key(&self) -> bool {
        self.key.is_some() || !self.composite.is_empty()
    }

    /// `Model::__static_sql` (D3798): written for a model with one key column, plain columns, no
    /// single-table inheritance, no soft delete, no `select_star` and no `query_constraints`; the others keep the
    /// trait's default and render every statement.
    fn static_sql(&self) -> Option<Tokens> {
        let key = self.key?;
        if !self.composite.is_empty()
            || !self.constraints.is_empty()
            || self.sti.is_some()
            || self.sti_base.is_some()
            || self.select_star
            || self
                .fields
                .iter()
                .any(|f| f.soft_delete || !matches!(f.kind, FieldKind::Plain))
        {
            return None;
        }
        let columns: Vec<static_sql::SqlColumn<'_>> = self
            .fields
            .iter()
            .map(|f| static_sql::SqlColumn {
                name: &f.column,
                key: f.ident == key.ident,
                generated: f.generated,
                readonly: f.readonly,
            })
            .collect();
        static_sql::static_sql_fn(&self.krate, &self.table, &key.column, &columns)
    }

    fn generate(&self) -> Result<Tokens> {
        let model_impl = self.model_impl();
        let module = self.module()?;
        let consts = self.consts();
        let new_shape = self.writable.then(|| self.new_shape());
        let changes = self.changes();
        let loaded = self.loaded();
        let morphs = self.morph_enums();
        let delegates = self.delegated_items()?;
        let context_enum = self.context_enum();
        let params = (self.params && self.writable && self.has_key()).then(|| self.params_struct());
        let scope_key = self.scope_key();
        Ok(quote! {
            #model_impl
            #scope_key
            #module
            #consts
            #new_shape
            #changes
            #loaded
            #morphs
            #delegates
            #context_enum
            #params
        })
    }

    fn context_enum_name(&self) -> Ident {
        format_ident!("{}Context", self.model_name)
    }

    /// The names `on = name` rules give, besides `Create` and `Update`.
    fn named_contexts(&self) -> Vec<Ident> {
        let mut names: Vec<Ident> = Vec::new();
        let validator_contexts = self.validators.iter().flat_map(|(_, c)| c.iter());
        let rule_contexts = self
            .fields
            .iter()
            .chain(self.transients.iter())
            .flat_map(|f| f.rules.iter())
            .flat_map(|r| r.contexts.iter());
        for c in rule_contexts.chain(validator_contexts) {
            if c != "Create" && c != "Update" && !names.contains(c) {
                names.push(c.clone());
            }
        }
        names
    }

    fn has_rules(&self) -> bool {
        self.fields
            .iter()
            .chain(self.transients.iter())
            .any(|f| !f.rules.is_empty())
            || !self.validators.is_empty()
            || self
                .relations
                .iter()
                .any(|r| r.required.is_some() || r.presence || r.required_one)
            || self
                .fields
                .iter()
                .any(|f| matches!(&f.kind, FieldKind::Morph(m) if m.required.is_some()))
    }

    /// `<Model>Context`: the contexts a write of this model can run its rules in.
    fn context_enum(&self) -> Option<Tokens> {
        if !self.has_rules() {
            return None;
        }
        let vis = self.vis;
        let name = self.context_enum_name();
        let named = self.named_contexts();
        let snakes: Vec<String> = named.iter().map(|n| snake_case(&n.to_string())).collect();
        let indexes: Vec<u32> = (2..).take(named.len()).collect();
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        Some(quote! {
            /// The validation contexts of this model (`on = ..`).
            #[allow(dead_code)]
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            #vis enum #name {
                /// An insert.
                Create,
                /// An update of a stored row.
                Update,
                #(#[doc = "A named context."] #named,)*
            }

            impl #p::ValidationContext for #name {
                fn mask(self) -> u64 {
                    1u64 << (self as u32)
                }
                fn context_name(self) -> #p::ContextName {
                    #p::ContextName::__new(match self {
                        Self::Create => "create",
                        Self::Update => "update",
                        #(Self::#named => #snakes,)*
                    })
                }
            }

            impl #name {
                /// The bit of the context called `name` in this model's numbering (0 when the
                /// model has no rule in that context).
                #[doc(hidden)]
                pub fn __mask_of(name: #p::ContextName) -> u64 {
                    match name.__as_str() {
                        "create" => 1,
                        "update" => 2,
                        #(#snakes => 1u64 << #indexes,)*
                        _ => 0,
                    }
                }
            }
        })
    }

    fn required(&self) -> Vec<&FieldInfo> {
        self.fields.iter().filter(|f| f.required()).collect()
    }

    // -- scope key and CTE shape (D71.1, D71.7) ---------------------------

    /// `ScopeKey`: the table name's 64-bit FNV-1a hash as 32 base-4 digit types,
    /// so `Cond<Self> & Cond<Self>` stays `Cond<Self>`. `Shaped`: the row type a
    /// select must have to be this model's common table expression.
    fn scope_key(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.table.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        let mut key = quote!(#p::End);
        for n in 0..32 {
            let digit = match (hash >> (2 * n)) & 3 {
                0 => quote!(#p::Q0),
                1 => quote!(#p::Q1),
                2 => quote!(#p::Q2),
                _ => quote!(#p::Q3),
            };
            key = quote!(#p::H<#digit, #key>);
        }
        let shaped = if self
            .fields
            .iter()
            .any(|f| matches!(f.kind, FieldKind::Morph(_)))
        {
            quote!()
        } else {
            let types: Vec<Tokens> = self
                .fields
                .iter()
                .map(|f| {
                    let ty = &f.ty;
                    if f.nullable {
                        quote!(::core::option::Option<#ty>)
                    } else {
                        quote!(#ty)
                    }
                })
                .collect();
            let row = if types.len() == 1 {
                let only = &types[0];
                quote!(#only)
            } else {
                quote!((#(#types,)*))
            };
            quote! {
                impl #p::Shaped for #model {
                    type Row = #row;
                }
            }
        };
        quote! {
            impl #p::ScopeKey for #model {
                type Key = #key;
            }
            #shaped
        }
    }

    // -- impl Model, Keyed, Writable --------------------------------------

    fn model_impl(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let model_name = &self.model_name;
        let table = &self.table;
        let loaded = &self.loaded;
        let changes = &self.changes_trait;
        let new_shape = &self.new_shape;
        let within = &self.sti_within;

        let mut infos = Vec::new();
        let mut decodes = Vec::new();
        let mut named = Vec::new();
        let mut binds = Vec::new();
        let mut offset = 0usize;
        let mut offsets: Vec<usize> = Vec::new();
        let starts: Vec<usize> = self
            .fields
            .iter()
            .scan(0usize, |at, f| {
                let start = *at;
                *at += f.width();
                Some(start)
            })
            .collect();
        for field in self.fields {
            offsets.push(offset);
            let ident = &field.ident;
            let field_name = ident.unraw().to_string();
            let ty = &field.ty;
            let column = &field.column;
            let nullable = field.nullable;
            let has_default = field.has_default || field.key || field.managed;
            let is_key = field.key || self.composite.iter().any(|f| f.ident == field.ident);
            let readonly_col = field.readonly;
            let generated_col = field.generated;
            match &field.kind {
                FieldKind::Plain => {
                    infos.push(quote! {
                        #p::ColumnInfo {
                            name: #column,
                            field: #field_name,
                            logical: <#ty as #p::SqlType>::LOGICAL,
                            nullable: #nullable,
                            has_default: #has_default,
                            primary_key: #is_key,
                            readonly: #readonly_col,
                            generated: #generated_col,
                            encryption: <#ty as #p::SqlType>::ENCRYPTION,
                            changed: <#ty as #p::SqlType>::CHANGED,
                            inspect: <#ty as #p::SqlType>::INSPECT,
                        }
                    });
                    let post: ::core::option::Option<Tokens> = if field.char_len.is_some() {
                        Some(quote!(#krate::types::trim_char))
                    } else {
                        field.decimal_pq.map(|(precision, scale)| {
                            quote!(#krate::types::cast_decimal::<#precision, #scale>)
                        })
                    };
                    let trimmed = post.is_some();
                    named.push(match (nullable, trimmed) {
                        (true, false) => {
                            quote! { #ident: #p::named_nullable::<#ty>(__get, #model_name, #column)? }
                        }
                        (false, false) => {
                            quote! { #ident: #p::named_required::<#ty>(__get, #model_name, #column)? }
                        }
                        (true, true) => quote! {
                            #ident: #p::named_nullable::<#ty>(__get, #model_name, #column)?
                                .map(#post)
                        },
                        (false, true) => quote! {
                            #ident: #post(
                                #p::named_required::<#ty>(__get, #model_name, #column)?,
                            )
                        },
                    });
                    if nullable {
                        // The discriminator of an STI family stays strict: an unknown class name is
                        // an error (Rails `SubclassNotFound`), not NULL.
                        let reader = if self
                            .sti
                            .is_some_and(|(sti_column, _)| *sti_column == field.ident)
                        {
                            quote!(decode_nullable_strict)
                        } else if self.select_star {
                            quote!(decode_nullable_lenient)
                        } else {
                            quote!(decode_nullable)
                        };
                        decodes.push(if trimmed {
                            quote! {
                                #ident: #p::#reader::<#ty>(row, start + #offset, #model_name, #column)?
                                    .map(#post)
                            }
                        } else {
                            quote! {
                                #ident: #p::#reader::<#ty>(row, start + #offset, #model_name, #column)?
                            }
                        });
                        binds.push(quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                                ::core::option::Option::None => {
                                    #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)
                                }
                            }
                        });
                    } else {
                        decodes.push(if trimmed {
                            quote! {
                                #ident: #post(
                                    #p::decode_required::<#ty>(row, start + #offset, #model_name, #column)?,
                                )
                            }
                        } else {
                            quote! {
                                #ident: #p::decode_required::<#ty>(row, start + #offset, #model_name, #column)?
                            }
                        });
                        binds.push(quote! { #p::SqlType::to_bind(&self.#ident) });
                    }
                }
                FieldKind::Morph(morph) => {
                    let (type_column, id_column) = morph.columns(column);
                    let key_enum = &morph.key_enum;
                    let first = &morph.targets[0].ty;
                    let id_logical = morph.logical(&p, first);
                    let id_columns = morph.key_columns(column);
                    // An alias reads the pair its primary stores and owns no column (D447).
                    let alias = field.alias_of.is_some();
                    let offset = field.alias_of.map_or(offset, |primary| offsets[primary]);
                    if !alias {
                        infos.push(quote! {
                            #p::ColumnInfo {
                                name: #type_column,
                                field: #field_name,
                                logical: #p::LogicalType::Text,
                                nullable: #nullable,
                                has_default: false,
                                primary_key: false,
                                readonly: false,
                                generated: false,
                                encryption: ::core::option::Option::None,
                                changed: ::core::option::Option::None,
                                inspect: ::core::option::Option::None,
                            }
                        });
                        let mask = morph.shared_mask();
                        for (at, name) in id_columns.iter().enumerate() {
                            if mask.get(at).copied().unwrap_or(false) {
                                continue;
                            }
                            infos.push(quote! {
                                #p::ColumnInfo {
                                    name: #name,
                                    field: #field_name,
                                    logical: #id_logical,
                                    nullable: #nullable,
                                    has_default: false,
                                    primary_key: false,
                                    readonly: false,
                                    generated: false,
                                    encryption: ::core::option::Option::None,
                                changed: ::core::option::Option::None,
                                inspect: ::core::option::Option::None,
                                }
                            });
                        }
                    }
                    let id_offset = offset + 1;
                    let mask = morph.shared_mask();
                    // Key columns that are ordinary fields are read at the field's position (D447).
                    let key_at: Option<Tokens> = mask.iter().any(|s| *s).then(|| {
                        let mut owned = 0usize;
                        let parts: Vec<Tokens> = mask
                            .iter()
                            .enumerate()
                            .map(|(at, shared)| match morph.shared[at] {
                                Some(index) if *shared => {
                                    let position = starts[index];
                                    quote!(start + #position)
                                }
                                _ => {
                                    let position = id_offset + owned;
                                    owned += 1;
                                    quote!(start + #position)
                                }
                            })
                            .collect();
                        quote!(&[#(#parts),*])
                    });
                    let arms = morph.targets.iter().map(|target| {
                        let stored = &target.stored;
                        let variant = &target.variant;
                        let read = match &key_at {
                            Some(at) => {
                                let ty = &target.ty;
                                quote! {
                                    match #p::decode_key_at::<<#ty as #p::Keyed>::Key>(
                                        row, #at, #model_name, #id_column,
                                    )? {
                                        ::core::option::Option::Some(key) => key,
                                        ::core::option::Option::None => {
                                            return ::core::result::Result::Err(#p::Error::Decode {
                                                model: #model_name,
                                                column: ::std::string::String::from(#id_column),
                                                message: ::std::string::String::from(
                                                    "NULL in a column declared NOT NULL",
                                                ),
                                            });
                                        }
                                    }
                                }
                            }
                            None => morph.read_key(
                                &p,
                                target,
                                &quote!(start + #id_offset),
                                model_name,
                                &id_column,
                            ),
                        };
                        quote! { #stored => #key_enum::#variant(#read) }
                    });
                    let arms: Vec<Tokens> = arms.collect();
                    let unknown = quote! {
                        other => {
                            return ::core::result::Result::Err(#p::Error::Decode {
                                model: #model_name,
                                column: ::std::string::String::from(#type_column),
                                message: ::std::format!("`{}` is not one of the declared targets", other),
                            });
                        }
                    };
                    if nullable {
                        let first_key = morph.column_ty(&p, first);
                        let probe = match &key_at {
                            Some(at) => quote! {
                                #p::decode_key_at::<#first_key>(row, #at, #model_name, #id_column)
                            },
                            None => quote! {
                                #p::decode_nullable::<#first_key>(
                                    row, start + #id_offset, #model_name, #id_column,
                                )
                            },
                        };
                        decodes.push(quote! {
                            #ident: {
                                let stored = #p::decode_nullable::<::std::string::String>(
                                    row, start + #offset, #model_name, #type_column,
                                )?;
                                match stored {
                                    ::core::option::Option::None => {
                                        // Both columns are NULL together: a key without a kind
                                        // is a half-set reference.
                                        if #probe.is_ok_and(|id| id.is_some()) {
                                            return ::core::result::Result::Err(#p::Error::Decode {
                                                model: #model_name,
                                                column: ::std::string::String::from(#id_column),
                                                message: ::std::string::String::from(
                                                    "the key is set but the type is NULL",
                                                ),
                                            });
                                        }
                                        ::core::option::Option::None
                                    }
                                    // An empty kind with no key is no reference either (Rails reads
                                    // `sponsorable_type: ""` as nil).
                                    ::core::option::Option::Some(stored)
                                        if stored.is_empty()
                                            && #probe.is_ok_and(|id| id.is_none()) =>
                                    {
                                        ::core::option::Option::None
                                    }
                                    ::core::option::Option::Some(stored) => {
                                        ::core::option::Option::Some(match stored.as_str() {
                                            #(#arms,)*
                                            #unknown
                                        })
                                    }
                                }
                            }
                        });
                    } else {
                        decodes.push(quote! {
                            #ident: {
                                let stored = #p::decode_required::<::std::string::String>(
                                    row, start + #offset, #model_name, #type_column,
                                )?;
                                match stored.as_str() {
                                    #(#arms,)*
                                    #unknown
                                }
                            }
                        });
                    }
                    let type_arms = morph.targets.iter().map(|target| {
                        let stored = &target.stored;
                        let variant = &target.variant;
                        quote! {
                            #key_enum::#variant(_) => {
                                #p::Bind::Text(::std::string::String::from(#stored))
                            }
                        }
                    });
                    let id_arms: Vec<Tokens> = morph
                        .targets
                        .iter()
                        .map(|target| {
                            let variant = &target.variant;
                            let bind = morph.bind_of(&p, &quote!((*id)));
                            quote! { #key_enum::#variant(id) => #bind }
                        })
                        .collect();
                    let composite = !morph.id_columns.is_empty();
                    // A composite key binds as one row: the field's key columns take its parts.
                    let part = |bind: Tokens, at: usize| {
                        if composite {
                            quote!(#p::morph_key_part(#bind, #at))
                        } else {
                            bind
                        }
                    };
                    if alias {
                    } else if nullable {
                        binds.push(quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__morph) => match __morph { #(#type_arms,)* },
                                ::core::option::Option::None => #p::Bind::Null(#p::LogicalType::Text),
                            }
                        });
                        for at in 0..id_columns.len() {
                            if mask.get(at).copied().unwrap_or(false) {
                                continue;
                            }
                            let bind = part(
                                quote! {
                                    match __morph { #(#id_arms,)* }
                                },
                                at,
                            );
                            binds.push(quote! {
                                match &self.#ident {
                                    ::core::option::Option::Some(__morph) => #bind,
                                    ::core::option::Option::None => #p::Bind::Null(
                                        #id_logical,
                                    ),
                                }
                            });
                        }
                    } else {
                        binds.push(quote! { match &self.#ident { #(#type_arms,)* } });
                        for at in 0..id_columns.len() {
                            if mask.get(at).copied().unwrap_or(false) {
                                continue;
                            }
                            let bind = part(
                                quote! {
                                    match __morph { #(#id_arms,)* }
                                },
                                at,
                            );
                            binds.push(quote! {
                                {
                                    let __morph = &self.#ident;
                                    #bind
                                }
                            });
                        }
                    }
                }
            }
            offset += field.width();
        }

        let bind_at = bind_at_fn(&p, &binds);
        let static_sql = self.static_sql();
        let has_morph = self
            .fields
            .iter()
            .any(|f| matches!(f.kind, FieldKind::Morph(_)));
        // Only a hierarchy member is a `becomes` target: other models keep the default, which
        // adds no further bound check to an unsupported column type.
        let transient_defaults: Vec<Tokens> = self
            .transients
            .iter()
            .map(|f| {
                let ident = &f.ident;
                match (&f.initial, f.nullable) {
                    (Some(path), true) => quote! { #ident: ::core::option::Option::Some(#path()) },
                    (Some(path), false) => quote! { #ident: #path() },
                    (None, _) => quote! { #ident: ::core::default::Default::default() },
                }
            })
            .collect();
        let from_named = (!has_morph && (self.sti.is_some() || self.wire)).then(|| {
            quote! {
                fn __from_named(
                    __get: &dyn ::core::ops::Fn(&str) -> ::core::option::Option<#p::Bind>,
                ) -> #p::Result<Self> {
                    ::core::result::Result::Ok(Self { #(#named,)* #(#transient_defaults,)* })
                }
            }
        });
        let managed = |which: Stamp| {
            let columns = self
                .fields
                .iter()
                .filter(|f| f.stamp == Some(which))
                .map(|f| &f.column);
            quote!(&[#(#columns),*])
        };
        let created_at = managed(Stamp::Created);
        let updated_at = managed(Stamp::Updated);
        let lock_version = self.fields.iter().find(|f| f.lock_version).map_or_else(
            || quote!(::core::option::Option::None),
            |field| {
                let column = &field.column;
                quote!(::core::option::Option::Some(#column))
            },
        );

        let soft_delete = self.fields.iter().find(|f| f.soft_delete).map_or_else(
            || quote!(::core::option::Option::None),
            |field| {
                let column = &field.column;
                quote!(::core::option::Option::Some(#column))
            },
        );

        let composite_keyed = (!self.composite.is_empty()).then(|| {
            let idents: Vec<&Ident> = self.composite.iter().map(|f| &f.ident).collect();
            // A nullable component is an `Option<T>` in the key: a NULL is a value, matched
            // with `IS NULL` (Rails reads and writes `[nil, 5]`), D251.
            let tys: Vec<Tokens> = self
                .composite
                .iter()
                .map(|f| {
                    let ty = &f.ty;
                    if f.nullable { quote!(::core::option::Option<#ty>) } else { quote!(#ty) }
                })
                .collect();
            let columns: Vec<&String> = self.composite.iter().map(|f| &f.column).collect();
            quote! {
                impl #p::Keyed for #model {
                    type Key = #p::CompositeKey<(#(#tys,)*)>;
                    const KEY_COLUMN: &'static str = ::core::panic!(
                        "a composite-key model has no single key column: name a link to it with a tuple, `foreign_key = (a, b)` (an arity mismatch with the key, D243)"
                    );
                    const KEY_COLUMNS: &'static [&'static str] = &[#(#columns),*];
                    fn key(&self) -> Self::Key {
                        #p::CompositeKey((#(::core::clone::Clone::clone(&self.#idents),)*))
                    }
                }
            }
        });
        let composite_columns: Vec<&String> = self.composite.iter().map(|f| &f.column).collect();
        let ordered =
            (self.key.is_some() || !self.composite.is_empty() || !self.implicit.is_empty())
                .then(|| quote!(impl #p::Ordered for #model {}));
        let single_key = match self.key {
            Some(key) => {
                let column = &key.column;
                quote!(::core::option::Option::Some(#column))
            }
            None => quote!(::core::option::Option::None),
        };
        let keyed = self.key.map(|key| {
            let key_ident = &key.ident;
            let key_ty = &key.ty;
            let key_column = &key.column;
            quote! {
                impl #p::Keyed for #model {
                    type Key = #key_ty;
                    const KEY_COLUMN: &'static str = #key_column;
                    fn key(&self) -> #key_ty {
                        ::core::clone::Clone::clone(&self.#key_ident)
                    }
                }
            }
        });
        let touching = self
            .relations
            .iter()
            .filter(|r| r.touch)
            .map(|relation| {
                // A relation with `touch` and `counter_cache` (D262): the counter `UPDATE` carries
                // the stamp, so this touch runs only for a write that moves no counter.
                let merged = relation.kind == RelationKind::BelongsTo
                    && relation.counter_cache.is_some()
                    && relation.foreign_key_rest.is_empty();
                let fk_of = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let moved = if !merged {
                    quote!(false)
                } else if let Some(fty) = relation
                    .primary_key
                    .as_ref()
                    .and_then(|_| self.fields.iter().find(|f| f.ident == fk_of).map(|f| f.ty.clone()))
                {
                    quote! {
                        __old.is_some_and(|old| {
                            #p::KeyField::<#fty>::key_option(&old.#fk_of) != #p::KeyField::<#fty>::key_option(&self.#fk_of)
                        })
                    }
                } else {
                    let target = &relation.target;
                    quote! {
                        __old.is_some_and(|old| {
                            #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&old.#fk_of)
                                != #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk_of)
                        })
                    }
                };
                let body = (|| -> Tokens {
                if relation.kind != RelationKind::BelongsTo {
                    let (module, rname) = (&self.module, &relation.name);
                    return quote! {
                        db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                        #p::touch_children::<#module::#rname, _>(self, db).await?;
                    };
                }
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let target = &relation.target;
                let (module, rname) = (&self.module, &relation.name);
                if !relation.foreign_key_rest.is_empty() {
                    let new = composite_fk_key(&p, relation, &quote!(self));
                    let old = composite_fk_key(&p, relation, &quote!(old));
                    return quote! {
                        db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                        #p::touch_parent::<#target, _>(
                            #new,
                            __old.and_then(|old| #old),
                            db,
                        )
                        .await?;
                    };
                }
                if let Some(pk) = &relation.primary_key {
                    let fty = self.fields.iter().find(|f| f.ident == fk).map(|f| f.ty.clone());
                    if let Some(fty) = fty {
                        return quote! {
                            db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                            #p::touch_parent_on::<#target, #fty, _>(
                                #p::column_name(<#target>::#pk),
                                #p::KeyField::<#fty>::key_option(&self.#fk),
                                __old.and_then(|old| #p::KeyField::<#fty>::key_option(&old.#fk)),
                                db,
                            )
                            .await?;
                        };
                    }
                }
                let named = relation.touch_column.as_ref().map(|col| {
                    quote! { &[#p::column_name(<#target>::#col)] }
                });
                let named = named.unwrap_or_else(|| quote! { &[] });
                quote! {
                    db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                    #p::touch_parent_cols::<#target, _>(
                        #named,
                        #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk),
                        __old.and_then(|old| {
                            #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&old.#fk)
                        }),
                        db,
                    )
                    .await?;
                }
                })();
                if merged {
                    quote! { if !(__counted || #moved) { #body } }
                } else {
                    body
                }
            })
            .chain(self.fields.iter().filter_map(|field| {
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                if !morph.touch {
                    return None;
                }
                let ident = &field.ident;
                let key_enum = &morph.key_enum;
                // The reference as `Option<&Key>` of this row and of the stored one.
                let (current, previous) = if field.nullable {
                    (quote!(self.#ident.as_ref()), quote!(__old.and_then(|old| old.#ident.as_ref())))
                } else {
                    (
                        quote!(::core::option::Option::Some(&self.#ident)),
                        quote!(__old.map(|old| &old.#ident)),
                    )
                };
                let touch_columns = &morph.touch_columns;
                let touched = morph.targets.iter().map(|target| {
                    let (variant, ty) = (&target.variant, &target.ty);
                    quote! {
                        ::core::option::Option::Some(#key_enum::#variant(__id)) => {
                            let __was = match __previous {
                                ::core::option::Option::Some(#key_enum::#variant(__was)) => {
                                    ::core::option::Option::Some(::core::clone::Clone::clone(__was))
                                }
                                _ => ::core::option::Option::None,
                            };
                            #p::touch_parent_cols::<#ty, _>(
                                &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                __was,
                                db,
                            )
                            .await?;
                        }
                    }
                });
                let moved = morph.targets.iter().map(|target| {
                    let (variant, ty) = (&target.variant, &target.ty);
                    quote! {
                        ::core::option::Option::Some(#key_enum::#variant(__was))
                            if !::core::matches!(__current, ::core::option::Option::Some(#key_enum::#variant(_))) =>
                        {
                            #p::touch_parent_cols::<#ty, _>(
                                &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                ::core::option::Option::None,
                                ::core::option::Option::Some(::core::clone::Clone::clone(__was)),
                                db,
                            )
                            .await?;
                        }
                    }
                });
                let body = quote! {
                    {
                        let __current = #current;
                        let __previous = #previous;
                        match __current {
                            #(#touched)*
                            _ => {}
                        }
                        match __previous {
                            #(#moved)*
                            _ => {}
                        }
                    }
                };
                Some(if morph.counter_cache.is_some() {
                    quote! {
                        if !(__counted || __old.is_some_and(|old| old.#ident != self.#ident)) { #body }
                    }
                } else {
                    body
                })
            }))
            .collect::<Vec<_>>();
        let counting = self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind != RelationKind::BelongsTo {
                    return None;
                }
                let column = relation.counter_cache.as_ref()?;
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let target = &relation.target;
                let touch_cols = if relation.touch {
                    match &relation.touch_column {
                        Some(col) => quote! { &[#p::column_name(<#target>::#col)] },
                        None => quote! { &[] },
                    }
                } else {
                    quote! { &[] }
                };
                let merged = relation.touch;
                if !relation.foreign_key_rest.is_empty() {
                    let new = composite_fk_key(&p, relation, &quote!(self));
                    let was = composite_fk_key(&p, relation, &quote!(__old));
                    return Some(quote! {
                        {
                            let __column = #p::counter_column::<#target, _>(<#target>::#column);
                            let __new = #new;
                            match (__delta, __old) {
                                (0, ::core::option::Option::Some(__old)) => {
                                    let __was = #was;
                                    if __was != __new {
                                        #p::count_parent::<#target, _>(__column, __was, -1, db).await?;
                                        #p::count_parent::<#target, _>(__column, __new, 1, db).await?;
                                    }
                                }
                                (0, ::core::option::Option::None) => {}
                                (__sign, _) => {
                                    #p::count_parent::<#target, _>(__column, __new, i64::from(__sign), db).await?;
                                }
                            }
                        }
                    });
                }
                if let Some(pk) = &relation.primary_key {
                    let fty = self.fields.iter().find(|f| f.ident == fk).map(|f| f.ty.clone())?;
                    return Some(quote! {
                        {
                            let __column = #p::counter_column::<#target, _>(<#target>::#column);
                            let __key = #p::column_name(<#target>::#pk);
                            let __new = #p::KeyField::<#fty>::key_option(&self.#fk);
                            let __count_on = |__k: ::core::option::Option<#fty>, __d: i64| async move {
                                if __merge && #merged {
                                    #p::count_parent_on_touch::<#target, #fty, _>(__column, __key, __k, __d, #touch_cols, db).await
                                } else {
                                    #p::count_parent_on::<#target, #fty, _>(__column, __key, __k, __d, db).await
                                }
                            };
                            match (__delta, __old) {
                                (0, ::core::option::Option::Some(__old)) => {
                                    let __was = #p::KeyField::<#fty>::key_option(&__old.#fk);
                                    if __was != __new {
                                        __count_on(__was, -1).await?;
                                        __count_on(__new, 1).await?;
                                    }
                                }
                                (0, ::core::option::Option::None) => {}
                                (__sign, _) => {
                                    __count_on(__new, i64::from(__sign)).await?;
                                }
                            }
                        }
                    });
                }
                Some(quote! {
                    {
                        let __column = #p::counter_column::<#target, _>(<#target>::#column);
                        let __new = #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk);
                        let __count = |__k: ::core::option::Option<<#target as #p::Keyed>::Key>, __d: i64| async move {
                            if __merge && #merged {
                                #p::count_parent_touch::<#target, _>(__column, __k, __d, #touch_cols, db).await
                            } else {
                                #p::count_parent::<#target, _>(__column, __k, __d, db).await
                            }
                        };
                        match (__delta, __old) {
                            (0, ::core::option::Option::Some(__old)) => {
                                let __was = #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&__old.#fk);
                                if __was != __new {
                                    __count(__was, -1).await?;
                                    __count(__new, 1).await?;
                                }
                            }
                            (0, ::core::option::Option::None) => {}
                            (__sign, _) => {
                                __count(__new, i64::from(__sign)).await?;
                            }
                        }
                    }
                })
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[morph_to(.., counter_cache = col)]`: the count column every target shares.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                let column = morph.counter_cache.as_ref()?;
                let ident = &field.ident;
                let key_enum = &morph.key_enum;
                let morph_touch = morph.touch;
                let touch_columns = &morph.touch_columns;
                let arms = |delta: Tokens| {
                    morph
                        .targets
                        .iter()
                        .map(|target| {
                            let (variant, ty) = (&target.variant, &target.ty);
                            quote! {
                                #key_enum::#variant(__id) => {
                                    if __merge && #morph_touch {
                                        #p::count_parent_touch::<#ty, _>(
                                            #p::counter_column::<#ty, _>(<#ty>::#column),
                                            ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                            #delta,
                                            &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                            db,
                                        )
                                        .await?;
                                    } else {
                                        #p::count_parent::<#ty, _>(
                                            #p::counter_column::<#ty, _>(<#ty>::#column),
                                            ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                            #delta,
                                            db,
                                        )
                                        .await?;
                                    }
                                }
                            }
                        })
                        .collect::<Vec<_>>()
                };
                let (down, up, signed) = (arms(quote!(-1)), arms(quote!(1)), arms(quote!(i64::from(__sign))));
                let (current, previous) = if field.nullable {
                    (quote!(self.#ident.as_ref()), quote!(__old.#ident.as_ref()))
                } else {
                    (
                        quote!(::core::option::Option::Some(&self.#ident)),
                        quote!(::core::option::Option::Some(&__old.#ident)),
                    )
                };
                Some(quote! {
                    match (__delta, __old) {
                        (0, ::core::option::Option::Some(__old)) => {
                            if __old.#ident != self.#ident {
                                if let ::core::option::Option::Some(__was) = #previous {
                                    match __was {
                                        #(#down)*
                                    }
                                }
                                if let ::core::option::Option::Some(__now) = #current {
                                    match __now {
                                        #(#up)*
                                    }
                                }
                            }
                        }
                        (0, ::core::option::Option::None) => {}
                        (__sign, _) => {
                            if let ::core::option::Option::Some(__now) = #current {
                                match __now {
                                    #(#signed)*
                                }
                            }
                        }
                    }
                })
            }))
            .collect::<Vec<_>>();
        let dependents = self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind == RelationKind::Habtm {
                    let (module, name) = (&self.module, &relation.name);
                    return Some(quote! {
                        db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                        #p::run_dependent_habtm::<#module::#name, E>(self, db, __force).await?;
                    });
                }
                let how = relation.dependent.as_ref()?;
                if relation.kind == RelationKind::BelongsTo {
                    return None;
                }
                let variant = match how.to_string().as_str() {
                    "delete" => quote!(Delete),
                    "delete_all" => quote!(DeleteAll),
                    "nullify" => quote!(Nullify),
                    "restrict_with_error" => quote!(RestrictWithError),
                    "restrict_with_exception" => quote!(RestrictWithException),
                    "destroy_async" => quote!(DestroyAsync),
                    _ => quote!(Restrict),
                };
                let module = &self.module;
                let name = &relation.name;
                Some(match &relation.through {
                    Some(through) => quote! {
                        db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                        #p::run_dependent_through::<#module::#name, #module::#through, E>(#p::Dependent::#variant, self, db).await?;
                    },
                    None if *how == "destroy_async" => match &relation.ensuring_owner_was {
                        Some((_, check)) => quote! {
                            db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                            #p::run_dependent_async_ensuring::<#module::#name, E>(self, db, #check).await?;
                        },
                        None => quote! {
                            db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                            #p::run_dependent_async::<#module::#name, E>(self, db).await?;
                        },
                    },
                    None => quote! {
                        db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                        #p::run_dependent::<#module::#name, E>(#p::Dependent::#variant, self, db).await?;
                    },
                })
            })
            .collect::<Vec<_>>();
        let dependents_after = self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind != RelationKind::BelongsTo {
                    return None;
                }
                let how = relation.dependent.as_ref()?;
                let variant = match how.to_string().as_str() {
                    "delete" => quote!(Delete),
                    _ => quote!(DeleteAll),
                };
                let (module, name) = (&self.module, &relation.name);
                Some(quote! {
                    db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                    #p::run_dependent::<#module::#name, E>(#p::Dependent::#variant, self, db).await?;
                })
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[morph_to(.., dependent = delete)]`: delete the target row of whichever class the key names.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                if !morph.dependent {
                    return None;
                }
                let (ident, key_enum) = (&field.ident, &morph.key_enum);
                let arms = morph.targets.iter().map(|t| {
                    let (v, ty) = (&t.variant, &t.ty);
                    quote! { #key_enum::#v(__id) => #p::delete_target::<#ty, E>(::core::clone::Clone::clone(__id), db).await? }
                });
                let body = if field.nullable {
                    quote! { if let ::core::option::Option::Some(__key) = &self.#ident { match __key { #(#arms,)* } } }
                } else {
                    quote! { match &self.#ident { #(#arms,)* } }
                };
                Some(body)
            }))
            .collect::<Vec<_>>();
        let depends_after = (!dependents_after.is_empty()).then(|| {
            quote! {
                const DEPENDENTS_AFTER: bool = true;
                fn __dependents_after<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#dependents_after)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let counted_parents: Vec<Tokens> = self
            .relations
            .iter()
            .filter(|relation| relation.kind == RelationKind::BelongsTo)
            .filter_map(|relation| {
                let column = relation.counter_cache.as_ref()?;
                let target = &relation.target;
                Some(vec![quote! {
                    (
                        <#target as #p::Model>::TABLE,
                        #p::counter_column::<#target, _>(<#target>::#column),
                    )
                }])
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[morph_to(.., counter_cache = col)]` moves `col` on every target it can point at.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                let column = morph.counter_cache.as_ref()?;
                Some(
                    morph
                        .targets
                        .iter()
                        .map(|target| {
                            let ty = &target.ty;
                            quote! {
                                (
                                    <#ty as #p::Model>::TABLE,
                                    #p::counter_column::<#ty, _>(<#ty>::#column),
                                )
                            }
                        })
                        .collect::<Vec<_>>(),
                )
            }))
            .flatten()
            .collect();
        // `has_many(.., counter_cache = col)` (active): the count columns this model keeps for its
        // children (Rails `_counter_cache_columns`, D450).
        let kept_columns: Vec<_> = self
            .relations
            .iter()
            .filter(|relation| relation.kind == RelationKind::HasMany && !relation.counter_inactive)
            .filter_map(|relation| relation.counter_cache.as_ref())
            .map(|column| quote! { #p::counter_column::<Self, _>(<Self>::#column) })
            .collect();
        let kept_fn = (!kept_columns.is_empty()).then(|| {
            quote! {
                fn counter_cache_columns() -> ::std::vec::Vec<&'static str> {
                    ::std::vec![#(#kept_columns),*]
                }
            }
        });
        let counted_fn = (!counted_parents.is_empty()).then(|| {
            quote! {
                fn __counted_parents() -> ::std::vec::Vec<(&'static str, &'static str)> {
                    ::std::vec![#(#counted_parents),*]
                }
            }
        });
        let counts = (!counting.is_empty()).then(|| {
            quote! {
                const COUNTS: bool = true;
                fn __count_parents<E: #p::Executor>(
                    &self,
                    __old: ::core::option::Option<&Self>,
                    __delta: i8,
                    __merge: bool,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#counting)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let depends = (!dependents.is_empty()).then(|| {
            quote! {
                const DEPENDENTS: bool = true;
                fn __dependents<E: #p::Executor>(
                    &self,
                    db: &E,
                    __force: bool,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#dependents)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let write_kind = if self.callbacks
            || !touching.is_empty()
            || !counting.is_empty()
            || !dependents.is_empty()
            || !dependents_after.is_empty()
        {
            quote!(#p::MultiStatement)
        } else {
            quote!(#p::SingleStatement)
        };
        let touches = (!touching.is_empty()).then(|| {
            quote! {
                const TOUCHES: bool = true;
                fn __touch_parents<E: #p::Executor>(
                    &self,
                    __old: ::core::option::Option<&Self>,
                    __counted: bool,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#touching)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        // `belongs_to .. default = f` (D403): before validation, a NULL key takes what `f` names.
        let defaults = {
            let blocks: Vec<Tokens> = self
                .relations
                .iter()
                .filter_map(|r| {
                    let path = r.default.as_ref()?;
                    let column = r.foreign_key.as_ref()?;
                    Some(quote! {
                        if !::core::matches!(
                            __d.__effective(#krate::validate::column_name(Self::#column)),
                            ::core::option::Option::Some(__b) if !::core::matches!(__b, #p::Bind::Null(_))
                        ) {
                            if let ::core::option::Option::Some(__v) = #path(&*__d, __db).await? {
                                __d.set(Self::#column, __v);
                            }
                        }
                    })
                })
                .collect();
            (!blocks.is_empty()).then(|| {
                quote! {
                    const DEFAULTS: bool = true;
                    fn __defaults<E: #p::Executor>(
                        __d: &mut #p::Draft<'_, Self>,
                        __db: &E,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                }
            })
        };
        let validated = self.has_rules().then(|| {
            let ctx_enum = self.context_enum_name();
            let blocks_of = |query: bool| -> Vec<Tokens> {
                self.fields
                    .iter()
                    .chain(self.transients.iter())
                    .filter(|f| f.rules.iter().any(|r| r.query == query))
                    .map(|f| {
                        let ident = &f.ident;
                        let rules = f.rules.iter().filter(|r| r.query == query).map(|r| {
                            let stmt = &r.stmt;
                            if r.contexts.is_empty() {
                                stmt.clone()
                            } else {
                                let masks = r
                                    .contexts
                                    .iter()
                                    .map(|c| quote!(| #p::ValidationContext::mask(#ctx_enum::#c)));
                                quote! {
                                    if __d.__in_context(0u64 #(#masks)*) { #stmt }
                                }
                            }
                        });
                        // A query rule gates itself: `unique` also looks at its scope columns
                        // and at an unchanged NULL.
                        let applies = if query {
                            quote!(true)
                        } else {
                            quote!(__d.__applies(Self::#ident))
                        };
                        quote! {
                            if #applies {
                                let __value = __d.get(Self::#ident);
                                let __v = __value.as_ref();
                                let _ = __v;
                                #(#rules)*
                            }
                        }
                    })
                    .collect()
            };
            // Every rule of a field in declaration order, the sync ones gated by `__applies` and the query ones
            // gating themselves: the order Rails lists errors in (D1850).
            let ordered_field_blocks: Vec<Tokens> = self
                .fields
                .iter()
                .chain(self.transients.iter())
                .filter(|f| !f.rules.is_empty())
                .map(|f| {
                    let ident = &f.ident;
                    let rules = f.rules.iter().map(|r| {
                        let stmt = &r.stmt;
                        let body = if r.contexts.is_empty() {
                            stmt.clone()
                        } else {
                            let masks = r
                                .contexts
                                .iter()
                                .map(|c| quote!(| #p::ValidationContext::mask(#ctx_enum::#c)));
                            quote! { if __d.__in_context(0u64 #(#masks)*) { #stmt } }
                        };
                        if r.query {
                            body
                        } else {
                            quote! { if __d.__applies(Self::#ident) { #body } }
                        }
                    });
                    quote! {
                        {
                            let __value = __d.get(Self::#ident);
                            let __v = __value.as_ref();
                            let _ = __v;
                            #(#rules)*
                        }
                    }
                })
                .collect();
            let rule_infos: Vec<Tokens> = self
                .fields
                .iter()
                .flat_map(|f| f.rules.iter().map(move |r| (&f.column, &r.name)))
                .map(|(column, rule)| quote!(#krate::validate::RuleInfo { column: #column, rule: #rule }))
                .collect();
            let mut sync_blocks = blocks_of(false);
            let sync_field_blocks = sync_blocks.len();
            // Model-level validators (D221): after the field rules, in the order written.
            for (path, contexts) in &self.validators {
                let call_validator = quote_spanned! { path.span() =>
                    #p::ModelValidator::<Self>::run(&#path, &__v);
                };
                let call = quote! {
                    {
                        let __v = #p::Validator::new(__d);
                        #call_validator
                        __v.finish(__e);
                    }
                };
                sync_blocks.push(if contexts.is_empty() {
                    call
                } else {
                    let masks = contexts
                        .iter()
                        .map(|c| quote!(| #p::ValidationContext::mask(#ctx_enum::#c)));
                    quote! { if __d.__in_context(0u64 #(#masks)*) #call }
                });
            }
            let mut query_blocks = blocks_of(true);
            let query_field_blocks = query_blocks.len();
            // `belongs_to .. required` (D260): the parent exists, checked with the other query rules.
            for r in self.relations.iter().filter(|r| r.required.is_some()) {
                let always = r.required == Some(true);
                let target = &r.target;
                let name = r.name.to_string();
                // The implicit key of `belongs_to(org: Org)` is `org_id`, as everywhere else it is read.
                let mut columns: Vec<Ident> = vec![r
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", r.name.unraw()))];
                columns.extend(r.foreign_key_rest.iter().cloned());
                let scope = r.scope.as_ref().map_or_else(
                    || quote! { ::core::option::Option::None },
                    |scope| {
                        quote! { ::core::option::Option::Some({
                            let __s: fn(#p::Query<#target>) -> #p::Query<#target> = #scope;
                            __s
                        }) }
                    },
                );
                query_blocks.push(quote! {
                    if #p::parent_missing::<Self, #target, _>(
                        __d,
                        __db,
                        &[#(#krate::validate::column_name(Self::#columns)),*],
                        &[],
                        #always,
                        #scope,
                    )
                    .await?
                    {
                        __e.add_kind_named(#name, #krate::error::ErrorKind::Required);
                    }
                });
            }
            // `#[morph_to(.., required)]` (D260): the row the reference names exists.
            for field in self.fields.iter() {
                let FieldKind::Morph(morph) = &field.kind else {
                    continue;
                };
                let Some(always_flag) = morph.required else {
                    continue;
                };
                let (type_column, key_column) = morph.columns(&field.ident.unraw().to_string());
                let name = field.ident.unraw().to_string();
                let arms = morph.targets.iter().map(|target| {
                    let (ty, stored) = (&target.ty, &target.stored);
                    quote! {
                        #stored => #p::parent_missing::<Self, #ty, _>(
                            __d,
                            __db,
                            &[#key_column],
                            &[#type_column],
                            #always_flag,
                            ::core::option::Option::None,
                        )
                        .await?,
                    }
                });
                query_blocks.push(quote! {
                    let __missing = match __d.__effective(#type_column) {
                        ::core::option::Option::Some(#p::Bind::Text(__kind)) => match __kind.as_str() {
                            #(#arms)*
                            _ => true,
                        },
                        _ => true,
                    };
                    if __missing {
                        __e.add_kind_named(#name, #krate::error::ErrorKind::Required);
                    }
                });
            }
            // Field rules in declaration order, then the model-level validators, then the parent checks.
            let ordered_blocks: Vec<Tokens> = ordered_field_blocks
                .iter()
                .chain(sync_blocks[sync_field_blocks..].iter())
                .chain(query_blocks[query_field_blocks..].iter())
                .cloned()
                .collect();
            let queries = (!query_blocks.is_empty()).then(|| {
                quote! {
                    fn __validate_ordered<E: #p::Executor>(
                        __d: &#p::Draft<'_, Self>,
                        __db: &E,
                        __e: &mut #krate::error::ValidationErrors,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#ordered_blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                    const QUERY_RULES: bool = true;
                    fn __validate_queries<E: #p::Executor>(
                        __d: &#p::Draft<'_, Self>,
                        __db: &E,
                        __e: &mut #krate::error::ValidationErrors,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#query_blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                }
            });
            let present: Vec<String> = self
                .relations
                .iter()
                .filter(|r| r.presence)
                .map(|r| r.name.to_string())
                .collect();
            let required_one: Vec<String> = self
                .relations
                .iter()
                .filter(|r| r.required_one)
                .map(|r| r.name.to_string())
                .collect();
            quote! {
                const VALIDATED: bool = true;
                const PRESENT_RELATIONS: &'static [&'static str] = &[#(#present),*];
                const REQUIRED_RELATIONS: &'static [&'static str] = &[#(#required_one),*];
                const RULES: &'static [#krate::validate::RuleInfo] = &[#(#rule_infos),*];
                fn __validate(
                    __d: &#p::Draft<'_, Self>,
                    __e: &mut #krate::error::ValidationErrors,
                ) {
                    #(#sync_blocks)*
                }
                #queries
            }
        });
        let key_bind = self.key.map(|key| {
            let key_ident = &key.ident;
            let key_column = &key.column;
            quote! {
                fn __key_bind(&self) -> ::core::option::Option<(&'static [&'static str], #p::Bind)> {
                    ::core::option::Option::Some((&[#key_column], #p::SqlType::to_bind(&self.#key_ident)))
                }
            }
        }).or_else(|| (!self.composite.is_empty()).then(|| {
            let idents: Vec<&Ident> = self.composite.iter().map(|f| &f.ident).collect();
            quote! {
                fn __key_bind(&self) -> ::core::option::Option<(&'static [&'static str], #p::Bind)> {
                    ::core::option::Option::Some((
                        <Self as #p::Keyed>::KEY_COLUMNS,
                        #p::SqlType::to_bind(&#p::CompositeKey((#(::core::clone::Clone::clone(&self.#idents),)*))),
                    ))
                }
            }
        }));
        let address = (!self.constraints.is_empty()).then(|| {
            let columns: Vec<&String> = self.constraints.iter().map(|f| &f.column).collect();
            let binds: Vec<Tokens> = self
                .constraints
                .iter()
                .map(|f| {
                    let ident = &f.ident;
                    let ty = &f.ty;
                    if f.nullable {
                        quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                                ::core::option::Option::None => {
                                    #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)
                                }
                            }
                        }
                    } else {
                        quote! { #p::SqlType::to_bind(&self.#ident) }
                    }
                })
                .collect();
            quote! {
                const CONSTRAINTS: &'static [&'static str] = &[#(#columns),*];
                fn __address(&self) -> ::core::option::Option<::std::vec::Vec<(&'static str, #p::Bind)>> {
                    ::core::option::Option::Some(::std::vec![
                        #((#columns, #binds),)*
                    ])
                }
            }
        });
        let unfilled: Vec<&Ident> = self
            .fields
            .iter()
            .filter(|f| matches!(f.generate, Some(Generate::Callback)))
            .map(|f| &f.ident)
            .collect();
        // `#[column(generate)]`: still unset when the INSERT is about to be sent is `Blank`.
        let generated_check = (!unfilled.is_empty()).then(|| {
            quote! {
                const GENERATED: bool = true;
                fn __check_generated(__d: &#p::Draft<'_, Self>) -> #p::Result<()> {
                    let mut __e = #krate::error::ValidationErrors::new();
                    #(
                        if __d.get(Self::#unfilled).is_none() {
                            __e.add_kind(Self::#unfilled, #krate::error::ErrorKind::Blank);
                        }
                    )*
                    if __e.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(#p::Error::Validation(__e))
                    }
                }
            }
        });
        let normalizers: Vec<&FieldInfo> = self
            .fields
            .iter()
            .filter(|f| f.normalize.is_some())
            .collect();
        let normalized = (!normalizers.is_empty()).then(|| {
            let arms = normalizers.iter().map(|f| {
                let column = &f.column;
                let ty = &f.ty;
                let path = f.normalize.as_ref();
                let call = if f.normalize_nil {
                    quote!(#path(::core::option::Option::Some(__v)))
                } else {
                    quote!(#path(__v))
                };
                let rebind = if f.nullable {
                    quote! {
                        match #call {
                            ::core::option::Option::Some(__n) => #p::SqlType::to_bind(&__n),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        }
                    }
                } else {
                    quote! { #p::SqlType::to_bind(&#path(__v)) }
                };
                let on_null = if f.normalize_nil {
                    quote! {
                        match #path(::core::option::Option::None) {
                            ::core::option::Option::Some(__n) => #p::SqlType::to_bind(&__n),
                            ::core::option::Option::None => __bind,
                        }
                    }
                } else {
                    quote!(__bind)
                };
                quote! {
                    #column => match <#ty as #p::SqlType>::from_bind(&__bind) {
                        ::core::option::Option::Some(__v) => #rebind,
                        ::core::option::Option::None => #on_null,
                    },
                }
            });
            quote! {
                const NORMALIZES: bool = true;
                fn __normalize(__column: &str, __bind: #p::Bind) -> #p::Bind {
                    match __column {
                        #(#arms)*
                        _ => __bind,
                    }
                }
            }
        });
        let initial_values = {
            let pairs: Vec<Tokens> = self
                .fields
                .iter()
                .filter_map(|f| {
                    let column = &f.column;
                    let Some(path) = f.initial.as_ref() else {
                        // A new record starts at version 0; a draft that holds it has not changed it.
                        return f.lock_version.then(|| {
                            if f.ty.to_token_stream().to_string().contains("i64") {
                                quote! { (#column, #p::Bind::I64(0)) }
                            } else {
                                quote! { (#column, #p::Bind::I32(0)) }
                            }
                        });
                    };
                    Some(quote! { (#column, #p::SqlType::to_bind(&#path())) })
                })
                .collect();
            (!pairs.is_empty() && self.writable).then(|| {
                quote! {
                    fn __initial() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                        ::std::vec![#(#pairs),*]
                    }
                }
            })
        };
        let with_binds = {
            let arms = self.fields.iter().filter(|f| matches!(f.kind, FieldKind::Plain)).map(|f| {
                let ident = &f.ident;
                let column = &f.column;
                let ty = &f.ty;
                if f.nullable {
                    quote! { #column => { __row.#ident = <#ty as #p::SqlType>::from_bind(__bind); } }
                } else {
                    quote! {
                        #column => {
                            if let ::core::option::Option::Some(__v) = <#ty as #p::SqlType>::from_bind(__bind) {
                                __row.#ident = __v;
                            }
                        }
                    }
                }
            });
            quote! {
                fn __with_binds(&self, __sets: &[(&'static str, #p::Bind)]) -> Self {
                    let mut __row = ::core::clone::Clone::clone(self);
                    for (__name, __bind) in __sets {
                        match *__name {
                            #(#arms)*
                            _ => {}
                        }
                    }
                    __row
                }
            }
        };
        let model = self.model;
        let hooked = self.callbacks.then(|| {
            quote! {
                const HOOKED: bool = true;
                fn __chain() -> ::core::option::Option<&'static #p::Chain<Self>> {
                    static CHAIN: ::std::sync::OnceLock<#p::Chain<#model>> = ::std::sync::OnceLock::new();
                    ::core::option::Option::Some(CHAIN.get_or_init(|| {
                        let mut chain = #p::Chain::new();
                        <Self as #p::Callbacks>::callbacks(&mut chain);
                        chain
                    }))
                }
                fn __before_create(new: &mut #p::Draft<'_, Self>) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_create(new)
                }
                fn __before_update(changes: &mut #p::Draft<'_, Self>) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_update(changes)
                }
                fn __before_write_in<E: #p::Primary>(
                    draft: &mut #p::Draft<'_, Self>,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_write_in(draft, op, db)
                }
                fn __before_delete(&self) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_delete(self)
                }
                fn __before_delete_in<E: #p::Primary>(
                    &self,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_delete_in(self, db)
                }
                fn __after_write<E: #p::Executor>(
                    &self,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_write(self, op, db)
                }
                fn __after_write_in<E: #p::Primary + #p::Lockable>(
                    &self,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_write_in(self, op, db)
                }
                fn __before_commit_in(
                    &self,
                    op: #p::Op,
                    db: &#p::Transaction<'_>,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_commit_in(self, op, db)
                }
                fn __after_commit_in(
                    &self,
                    op: #p::Op,
                    db: &#p::Db,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_commit_in(self, op, db)
                }
                fn __before_commit(&self, op: #p::Op) -> #p::Result<()> {
                    if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__before_committed(self, op)?;
                    }
                    ::core::result::Result::Ok(())
                }
                fn __after_commit(&self, op: #p::Op, in_order: bool) -> #p::Result<()> {
                    if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__committed(self, op, in_order)?;
                    }
                    <Self as #p::Callbacks>::after_commit(self, op);
                    ::core::result::Result::Ok(())
                }
                fn __after_rollback(&self, op: #p::Op, in_order: bool) -> #p::Result<()> {
                    let chained = if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__rolled_back(self, op, in_order)
                    } else {
                        ::core::result::Result::Ok(())
                    };
                    <Self as #p::Callbacks>::after_rollback(self, op);
                    chained
                }
            }
        });
        let implicit_names = self
            .implicit
            .iter()
            .map(|id| {
                self.fields
                    .iter()
                    .find(|f| f.ident == *id)
                    .map(|f| f.column.to_string())
                    .ok_or_else(|| {
                        Error::new(id.span(), "`implicit_order` names a field of the model")
                    })
            })
            .collect::<std::result::Result<Vec<_>, _>>();
        let implicit_names = match implicit_names {
            Ok(names) => names,
            Err(e) => return e.to_compile_error(),
        };
        let implicit_only = self.implicit_only;
        let enumerate_columns = self.enumerate_columns;
        let select_star = self.select_star;
        // Rails defines `id_value` as an alias of `id` for a table with an `id` column and none named
        // `id_value` (`attribute_methods.rb` `alias_attribute :id_value, :id`).
        let id_value_alias = self.fields.iter().any(|f| f.column == "id")
            && !self.fields.iter().any(|f| f.column == "id_value")
            && !self.aliases.iter().any(|(a, _)| a == "id_value");
        let mut alias_names: Vec<&str> = self.aliases.iter().map(|(a, _)| a.as_str()).collect();
        let mut alias_targets: Vec<&str> = self.aliases.iter().map(|(_, t)| t.as_str()).collect();
        if id_value_alias {
            alias_names.push("id_value");
            alias_targets.push("id");
        }
        let attribute_names: Vec<&str> = self
            .fields
            .iter()
            .chain(self.transients.iter())
            .map(|f| f.column.as_str())
            .collect();
        let filters = self.filter.as_ref().map(|list| {
            // `..expr` splices an iterable of `AttrFilter`s (a parent trait's defaults, D1253).
            let pushes = list.iter().map(|item| match item {
                Expr::Range(range)
                    if range.start.is_none()
                        && range.end.is_some()
                        && matches!(range.limits, syn::RangeLimits::HalfOpen(_)) =>
                {
                    let end = range.end.as_ref();
                    quote!(__list.extend(#end);)
                }
                other => quote!(__list.push(#other);),
            });
            quote! {
                fn __filters() -> ::core::option::Option<&'static [#p::AttrFilter]> {
                    static __FILTERS: ::std::sync::OnceLock<::std::vec::Vec<#p::AttrFilter>> =
                        ::std::sync::OnceLock::new();
                    ::core::option::Option::Some(
                        __FILTERS
                            .get_or_init(|| {
                                let mut __list: ::std::vec::Vec<#p::AttrFilter> =
                                    ::std::vec::Vec::new();
                                #(#pushes)*
                                __list
                            })
                            .as_slice(),
                    )
                }
            }
        });
        let record_ts = !self.no_record_timestamps;
        let database = self.database.as_deref().map(|name| quote!(#p::Base(#name)));
        let database_const = database.map(|b| quote!(const DATABASE: #p::Base = #b;));
        // The `#[transient]` values, for `inspect` (Rails lists virtual attributes after the
        // columns). Only a model that has one gets the method.
        let transient_binds = (!self.transients.is_empty()).then(|| {
            let pairs = self.transients.iter().map(|f| {
                let ident = &f.ident;
                let ty = &f.ty;
                let name = f.column.as_str();
                if f.nullable {
                    quote! {
                        (#name, match &self.#ident {
                            ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        })
                    }
                } else {
                    quote! { (#name, #p::SqlType::to_bind(&self.#ident)) }
                }
            });
            quote! {
                fn __transient_binds(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    ::std::vec![#(#pairs,)*]
                }
            }
        });
        let inspect_hooks = self.inspect.then(|| {
            quote! {
                fn __inspect_attribute(
                    &self,
                    column: #p::ColumnRef<Self>,
                    shown: ::std::string::String,
                ) -> ::std::string::String {
                    <Self as #p::Inspect>::inspect_attribute(self, column, shown)
                }
                fn __inspect_override(&self) -> ::core::option::Option<::std::string::String> {
                    <Self as #p::Inspect>::inspect_override(self)
                }
            }
        });
        let integration = self.integration_items();
        let (default_loads_ty, default_loads_val) = {
            let module = &self.module;
            let mut ty = quote!(());
            // Empty list: an empty body already evaluates to `()`, and a literal
            // `()` tail expression trips `clippy::unused_unit` in every model.
            let mut val = quote!();
            for name in self.default_eager.iter().rev() {
                let rest = if val.is_empty() { quote!(()) } else { val };
                ty = quote!((#p::Include<#module::#name, ()>, #ty));
                val = quote!((#p::Include::<#module::#name, ()>::__eager(), #rest));
            }
            for name in self.default_load.iter().rev() {
                let rest = if val.is_empty() { quote!(()) } else { val };
                ty = quote!((#p::Include<#module::#name, ()>, #ty));
                val = quote!((#p::Include::<#module::#name, ()>::new(), #rest));
            }
            if self.strict_by_default {
                ty = quote!((#p::StrictMark, #ty));
                let rest = if val.is_empty() { quote!(()) } else { val };
                val = quote!((#p::StrictMark, #rest));
            }
            (ty, val)
        };
        // D1348: `query()` is over the tables the eager relations joined (up to three; more
        // keep the model's own scope).
        let query_scope_ty = if (1..=3).contains(&self.default_eager.len()) {
            let module = &self.module;
            let targets = self
                .default_eager
                .iter()
                .map(|name| quote!(<#module::#name as #p::Relation>::Target));
            quote!(#p::Eagered<#model, (#(#targets,)*)>)
        } else {
            quote!(#model)
        };
        let strict_default_const = self.strict_by_default;
        let (by_default_ty, by_default_val) = if self.strict_by_default {
            (quote!((#p::StrictMark, L)), quote!(((), __values)))
        } else {
            (quote!(L), quote!(__values))
        };
        let scoped = (!self.scopes.is_empty()).then(|| {
            let all = self
                .scopes
                .iter()
                .map(|(path, _)| quote!(let __q = #p::scoped(#path, __q);));
            let some = self
                .scopes
                .iter()
                .filter(|(_, all_queries)| *all_queries)
                .map(|(path, _)| quote!(let __q = #p::scoped(#path, __q);));
            let has_all = self.scopes.iter().any(|(_, all_queries)| *all_queries);
            quote! {
                const SCOPED: bool = true;
                const ALL_QUERIES: bool = #has_all;
                fn __default_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    #(#all)*
                    __q
                }
                fn __all_queries_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    #(#some)*
                    __q
                }
            }
        });
        let sti_items = self.sti.map(|(column, kinds)| {
            if kinds.is_empty() {
                // The base of the hierarchy: no condition, and `becomes_as` into it
                // clears the discriminator.
                let ty = self
                    .fields
                    .iter()
                    .find(|f| f.ident == *column)
                    .map(|f| f.ty.clone());
                let column_name = self
                    .fields
                    .iter()
                    .find(|f| f.ident == *column)
                    .map(|f| f.column.clone())
                    .unwrap_or_default();
                let create_default = self.sti_default.as_ref().map(|kind| {
                    quote! {
                        fn __sti_create_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                            ::core::option::Option::Some((
                                #column_name,
                                #p::SqlType::to_bind(&#kind),
                            ))
                        }
                    }
                });
                return quote! {
                    fn __sti_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                        ::core::option::Option::Some((
                            #column_name,
                            #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        ))
                    }
                    #create_default
                };
            }
            let own = &kinds[0];
            let base_name = match self.sti_within.first() {
                Some(base) => quote!(::core::option::Option::Some(
                    <#base as #p::Model>::NAME
                )),
                None => quote!(::core::option::Option::None),
            };
            let column_name = self
                .fields
                .iter()
                .find(|f| f.ident == *column)
                .map(|f| f.column.clone())
                .unwrap_or_default();
            // Rails writes one kind as `= ?` and several as `IN (?, ..)`.
            let condition = if kinds.len() == 1 {
                quote!(Self::#column.eq(#own))
            } else {
                quote!(Self::#column.in_list([#(#kinds),*]))
            };
            quote! {
                const STI: bool = true;
                fn __sti_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    __q.filter(#condition)
                }
                fn __sti_base_name() -> ::core::option::Option<&'static str> {
                    #base_name
                }
                fn __sti_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                    ::core::option::Option::Some((#column_name, #p::SqlType::to_bind(&#own)))
                }
            }
        });
        let state = self
            .required()
            .iter()
            .map(|_| quote!(#p::Unset))
            .collect::<Vec<_>>();
        let state = quote!((#(#state,)*));
        let remove = if self.has_key() {
            quote!(#p::remove_keyed_rows::<Self, E>(rows, columns, how, db))
        } else {
            if self.join_hooks {
                quote!(async move {
                    #p::remove_unkeyed_rows::<Self, E>(rows, columns, how, db).await?;
                    for row in rows {
                        <Self as #p::JoinHooks>::after_destroy(row)?;
                    }
                    ::core::result::Result::Ok(())
                })
            } else {
                quote!(#p::remove_unkeyed_rows::<Self, E>(rows, columns, how, db))
            }
        };
        let retarget = if self.has_key() {
            quote!(#p::retarget_keyed_row::<Self, E>(row, sets, db))
        } else {
            quote!(#p::retarget_unkeyed_row::<Self, E>(row, sets, db))
        };
        let soft_impl = (self.fields.iter().any(|f| f.soft_delete) && self.has_key())
            .then(|| quote!(impl #p::SoftDelete for #model {}));
        let writable = self.writable.then(|| {
            quote! {
                impl #p::Writable for #model {
                    type New = #new_shape<#state>;
                }

                impl #p::Joined for #model {
                    fn __remove<E: #p::Executor>(
                        rows: &[Self],
                        columns: &[&'static str],
                        how: ::core::option::Option<#p::Dependent>,
                        db: &E,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        #remove
                    }

                    fn __retarget<E: #p::Executor>(
                        row: &Self,
                        sets: ::std::vec::Vec<(&'static str, #p::Bind)>,
                        db: &E,
                    ) -> impl #p::Future<Output = #p::Result<Self>> + ::core::marker::Send {
                        #retarget
                    }
                }
            }
        });

        quote! {
            impl #p::FoundRow for #model {
                const MODEL: &'static str = #model_name;
            }

            impl<L: #p::LoadSet<#model>> #p::FoundRow for #loaded<L> {
                const MODEL: &'static str = #model_name;
            }

            impl<L: #p::LoadSet<#model>> #p::LoadedRow for #loaded<L> {
                type Model = #model;
                type Set = L;
                fn split(self) -> (#model, L::Values) {
                    (self.model, self.values)
                }
            }

            impl #p::Model for #model {
                const NAME: &'static str = #model_name;
                const TABLE: &'static str = #table;
                const COLUMNS: &'static [#p::ColumnInfo] = &[#(#infos,)*];
                const ATTRIBUTES: &'static [&'static str] = &[#(#attribute_names),*];
                const ALIASES: &'static [(&'static str, &'static str)] =
                    &[#((#alias_names, #alias_targets)),*];
                const CREATED_AT: &'static [&'static str] = #created_at;
                const UPDATED_AT: &'static [&'static str] = #updated_at;
                const LOCK_VERSION: ::core::option::Option<&'static str> = #lock_version;
                const SOFT_DELETE: ::core::option::Option<&'static str> = #soft_delete;
                const SINGLE_KEY: ::core::option::Option<&'static str> = #single_key;
                const IMPLICIT_ORDER: &'static [&'static str] = &[#(#implicit_names),*];
                const IMPLICIT_ORDER_ONLY: bool = #implicit_only;
                const ENUMERATE_COLUMNS: bool = #enumerate_columns;
                const SELECT_STAR: bool = #select_star;
                const COMPOSITE_ORDER: &'static [&'static str] = &[#(#composite_columns),*];
                const RECORD_TIMESTAMPS: bool = #record_ts;
                #database_const
                #initial_values
                #integration

                #filters
                #inspect_hooks

                type Write = #write_kind;
                #scoped
                #sti_items
                #hooked
                #validated
                #defaults
                #generated_check
                #normalized
                #with_binds
                #key_bind
                #address
                #touches
                #counts
                #counted_fn
                #kept_fn
                #depends
                const STRICT_BY_DEFAULT: bool = #strict_default_const;
                #depends_after
                type Loaded<L: #p::LoadSet<Self>> = #loaded<L>;
                type Changes<T> = #changes<T>;
                type DefaultLoads = #default_loads_ty;
                type QueryScope = #query_scope_ty;
                type ByDefault<L: #p::LoadSet<Self>> = #by_default_ty;

                fn __by_default<L: #p::LoadSet<Self>>(
                    __values: L::Values,
                ) -> <Self::ByDefault<L> as #p::LoadSet<Self>>::Values {
                    #by_default_val
                }

                #[allow(clippy::unused_unit)]
                fn __default_loads() -> Self::DefaultLoads {
                    #default_loads_val
                }

                fn __loaded<L: #p::LoadSet<Self>>(model: Self, values: L::Values) -> #loaded<L> {
                    #loaded { model, values }
                }

                fn __unloaded<L: #p::LoadSet<Self>>(loaded: #loaded<L>) -> (Self, L::Values) {
                    (loaded.model, loaded.values)
                }

                fn __from_row(row: &#p::Row, start: usize) -> #p::Result<Self> {
                    ::core::result::Result::Ok(Self { #(#decodes,)* #(#transient_defaults,)* })
                }

                #from_named

                fn __binds(&self) -> ::std::vec::Vec<#p::Bind> {
                    ::std::vec![#(#binds,)*]
                }

                #bind_at

                #static_sql

                #transient_binds
            }

            #keyed
            #composite_keyed
            #ordered

            #writable
            #soft_impl

            #( impl #p::StiWithin<#within> for #model {} )*
        }
    }

    // -- mod post: markers ------------------------------------------------

    fn module(&self) -> Result<Tokens> {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let mut items = Vec::new();
        let mut decoys = Vec::new();

        for field in self.transients {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = format!("~{}", field.ident.unraw());
            let null = if field.nullable {
                quote!(#p::Nullable)
            } else {
                quote!(#p::NotNull)
            };
            decoys.push(quote! { pub enum #ident {} });
            items.push(quote! {
                #[derive(Clone, Copy, Debug)]
                pub struct #ident;
                impl #p::Column for #ident {
                    type Model = #model;
                    type Type = #ty;
                    type Null = #null;
                    const NAME: &'static str = #column;
                }
            });
        }
        for field in self.fields {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            decoys.push(quote! { pub enum #ident {} });
            match &field.kind {
                FieldKind::Plain => {
                    let null = if field.nullable {
                        quote!(#p::Nullable)
                    } else {
                        quote!(#p::NotNull)
                    };
                    // A `#[column(decimal(p, s))]` column casts what a projection reads to its scale.
                    let post_read = field.decimal_pq.map(|(precision, scale)| {
                        quote! {
                            fn post(value: Self::Type) -> Self::Type {
                                #krate::types::cast_decimal::<#precision, #scale>(value)
                            }
                        }
                    });
                    items.push(quote! {
                        #[derive(Clone, Copy, Debug)]
                        pub struct #ident;
                        impl #p::Column for #ident {
                            type Model = #model;
                            type Type = #ty;
                            type Null = #null;
                            const NAME: &'static str = #column;
                            #post_read
                        }
                    });
                    {
                        let operand = format_ident!("__{}_operand", ident.unraw());
                        let message = format!(
                            "column `{}::{}` is `{}`; it cannot be compared with `{{Self}}`",
                            module,
                            ident.unraw(),
                            type_text(ty),
                        );
                        let label =
                            format!("expected `{}` or an expression of that type", type_text(ty));
                        let ordered = format_ident!("__{}_ordered", ident.unraw());
                        let methods = [
                            ("eq", "Eq", "=", true),
                            ("ne", "Ne", "<>", true),
                            ("gt", "Gt", ">", true),
                            ("ge", "Ge", ">=", true),
                            ("lt", "Lt", "<", true),
                            ("le", "Le", "<=", true),
                        ]
                        .map(|(name, op, sign, order)| {
                            let method = format_ident!("{}", name);
                            let op = format_ident!("{}", op);
                            let doc = format!("`self {sign} v`; see `Compare::{name}`.");
                            if field.normalize.is_some() {
                                // `#[column(normalize = ..)]`: `eq` / `ne` are generated with the
                                // normalizer (`normalize_cmp`).
                                quote! {}
                            } else if order {
                                quote! {
                                    #[doc = #doc]
                                    #[allow(clippy::should_implement_trait)]
                                    pub fn #method<V, O, W>(self, __rhs: V) -> #p::Cond<O>
                                    where
                                        V: #ordered<O, W>,
                                    {
                                        __rhs.__cond(#p::Cmp::#op)
                                    }
                                }
                            } else {
                                quote! {
                                    #[doc = #doc]
                                    #[allow(clippy::should_implement_trait)]
                                    pub fn #method<V, O>(self, __rhs: V) -> #p::Cond<O>
                                    where
                                        V: #operand<O>,
                                    {
                                        __rhs.__cond(#p::Cmp::#op)
                                    }
                                }
                            }
                        });
                        items.push(quote! {
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #operand<O>: ::core::marker::Sized {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<O>;
                            }
                            #[diagnostic::do_not_recommend]
                            impl<V: #p::Operand<#ident, #ty>> #operand<V::Out> for V {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<V::Out> {
                                    #p::compare(#ident, __op, self)
                                }
                            }
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #ordered<O, W>: ::core::marker::Sized {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<O>;
                            }
                            #[diagnostic::do_not_recommend]
                            impl<V: #p::Comparand<#ident, W>, W> #ordered<V::Out, W> for V {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<V::Out> {
                                    #p::compare_ordered(#ident, __op, self)
                                }
                            }
                            impl #ident {
                                #(#methods)*
                            }
                        });
                    }
                    if is_numeric(ty) {
                        for (op_trait, method, op) in [
                            (quote!(Add), quote!(add), quote!(Add)),
                            (quote!(Sub), quote!(sub), quote!(Sub)),
                            (quote!(Mul), quote!(mul), quote!(Mul)),
                            (quote!(Div), quote!(div), quote!(Div)),
                            (quote!(Rem), quote!(rem), quote!(Mod)),
                        ] {
                            items.push(quote! {
                                impl<R: #p::ArithRhs<#ident>> ::core::ops::#op_trait<R> for #ident {
                                    type Output = #p::Expr<
                                        R::Out,
                                        R::Ty,
                                        <#null as #p::Nullability>::Or<R::Null>,
                                    >;
                                    fn #method(self, __rhs: R) -> Self::Output {
                                        #p::arithmetic(self, #p::Arith::#op, __rhs)
                                    }
                                }
                            });
                        }
                    }
                    if field.required() {
                        let marker = format_ident!("__{}_is_set", ident.unraw());
                        let message = format!(
                            "cannot create `{model_name}`: required column `{module}::{}` (`{}`) is not set",
                            ident.unraw(),
                            type_text(ty),
                        );
                        let label = format!("call `.{}(..)` before `.create(..)`", ident.unraw());
                        items.push(quote! {
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #marker {}
                            impl #marker for #p::Set {}
                        });
                    }
                }
                FieldKind::Morph(morph) => {
                    items.push(self.morph_marker(field, morph));
                    // A polymorphic `belongs_to` declares no `inverse_of` (Rails' own
                    // `has_inverse?` is false for it): the marker answers the reflection.
                    items.push(quote! {
                        impl #p::Reflected for #ident {
                            fn __has_inverse(&self) -> bool {
                                false
                            }
                            fn __inverse_of(&self) -> Option<#p::RelationInfo> {
                                None
                            }
                            fn __klass(&self) -> #p::Result<&'static str> {
                                Err(#p::Error::Configuration(
                                    "Polymorphic associations do not support computing the class.".into(),
                                ))
                            }
                        }
                    });
                    let marker = format_ident!("__{}_is_set", ident.unraw());
                    let message = format!(
                        "cannot create `{model_name}`: required column `{module}::{}` (`{}`) is not set",
                        ident.unraw(),
                        type_text(ty),
                    );
                    let label = format!("call `.{}(..)` before `.create(..)`", ident.unraw());
                    items.push(quote! {
                        #[doc(hidden)]
                        #[diagnostic::on_unimplemented(message = #message, label = #label)]
                        pub trait #marker {}
                        impl #marker for #p::Set {}
                    });
                    items.push(self.has_trait(
                        ident,
                        &quote!(#ident),
                        &quote!(T: #p::LoadSet<#model>),
                        &quote!(),
                        &quote!(#p::One),
                        &{
                            let record = &morph.record_enum;
                            if field.nullable {
                                // An optional reference loads as `Option<Record>`: NULL, or a
                                // target that is gone, is `None` (D207).
                                quote!(::core::option::Option<#record>)
                            } else {
                                quote!(#record)
                            }
                        },
                    ));
                    {
                        // `.with(field.under::<Target, _>(..))` (D449): the same accessor over
                        // the loaded value that carries what was loaded below the targets.
                        let has = format_ident!("__has_{}", ident.unraw());
                        let record = &morph.record_enum;
                        let value = if field.nullable {
                            quote!(::core::option::Option<#record>)
                        } else {
                            quote!(#record)
                        };
                        items.push(quote! {
                            impl<N, T> #has<#p::Here> for (#p::MorphWith<#ident, N>, T)
                            where
                                N: #p::UnderSet<#value>,
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #p::MorphLoaded<#value, <N as #p::UnderSet<#value>>::Values>;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }

                            impl<N> __ser_head for #p::MorphWith<#ident, N>
                            where
                                N: #p::UnderSet<#value>,
                            {
                                fn __ser<S: #p::serde::ser::SerializeMap>(
                                    _value: &<Self as #p::Load<#model>>::Value,
                                    _map: &mut S,
                                ) -> ::core::result::Result<(), S::Error> {
                                    ::core::result::Result::Ok(())
                                }
                            }
                        });
                    }
                    {
                        // The inverse of an `as =` relation (D1913): the reference seeded from the owner reads
                        // through the same accessor as a loaded one.
                        let has = format_ident!("__has_{}", ident.unraw());
                        let record = &morph.record_enum;
                        let value = if field.nullable {
                            quote!(::core::option::Option<#record>)
                        } else {
                            quote!(#record)
                        };
                        items.push(quote! {
                            impl<__S, T> #has<#p::Here> for (#p::SeededMorph<#ident, __S>, T)
                            where
                                __S: #p::Model,
                                #ident: #p::MorphSeed<__S, Target = #model, Record = #value>,
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #value;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }

                            impl<__S> __ser_head for #p::SeededMorph<#ident, __S>
                            where
                                __S: #p::Model,
                                #ident: #p::MorphSeed<__S, Target = #model>,
                            {
                                fn __ser<S2: #p::serde::ser::SerializeMap>(
                                    _value: &<Self as #p::Load<#model>>::Value,
                                    _map: &mut S2,
                                ) -> ::core::result::Result<(), S2::Error> {
                                    ::core::result::Result::Ok(())
                                }
                            }
                        });
                    }
                    if !field.nullable {
                        let has = format_ident!("__has_{}", ident.unraw());
                        let optional_ident = format_ident!("{}_optional", ident.unraw());
                        let seeded_ident = format_ident!("{}_seeded", ident.unraw());
                        let record = &morph.record_enum;
                        items.push(quote! {
                            impl<T> #has<#p::Here> for (#seeded_ident, T)
                            where
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #record;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }
                        });
                        items.push(quote! {
                            impl<T> #has<#p::Here> for (#optional_ident, T)
                            where
                                T: #p::LoadSet<#model>,
                            {
                                type Item = ::core::option::Option<#record>;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }
                        });
                    }
                }
            }
        }

        let mut checks: Vec<Tokens> = Vec::new();
        for relation in self.relations {
            let name = &relation.name;
            let target = &relation.target;
            let relation_name = name.to_string();
            decoys.push(quote! { pub enum #name {} });
            {
                let hash = rel_hash(&name.unraw().to_string());
                items.push(quote! {
                    impl #p::RelOf<#hash> for #model {
                        type Rel = #name;
                    }
                });
            }
            let mut nested = quote!();
            let mut link_items = quote!();
            let mut chain_fn = quote!();
            // `association_primary_key` (HB, D218): the target's key unless a `belongs_to`
            // names `primary_key = ..`; a `through` asks its source link.
            let mut assoc_pk = quote! {{
                #[allow(unused_imports)]
                use #p::{KeyProbe, ViaKeyed, ViaNone};
                (&KeyProbe::<#target>::new()).key_column()
            }};
            if relation.kind == RelationKind::BelongsTo
                && relation.through.is_none()
                && let Some(pk) = &relation.primary_key
            {
                assoc_pk = quote!(::core::option::Option::Some(#p::RelColumn::new(<#target as #p::Model>::TABLE, #p::column_name(<#target>::#pk))));
            }
            let (card, key, hops, source_key) = if let Some(through) = &relation.through {
                let hop_card = if relation.kind == RelationKind::HasMany {
                    quote!(#p::Many)
                } else {
                    quote!(#p::OptionalOne)
                };
                let source_name = relation
                    .source
                    .clone()
                    .unwrap_or_else(|| match relation.kind {
                        RelationKind::HasMany => {
                            format_ident!("{}", singular(&name.unraw().to_string()))
                        }
                        _ => name.clone(),
                    });
                let through_ty = quote!(<#through as #p::Relation>);
                link_items = quote! {
                    const LINK_OWNER_SCOPED: bool = #through_ty::OWNER_SCOPED;
                    fn link_owner_scope_ast(
                        __owner: &#model,
                    ) -> #p::LinkScope {
                        if #through_ty::OWNER_SCOPED {
                            #p::link_scope_ast::<#through>(__owner)
                        } else {
                            ::core::option::Option::None
                        }
                    }
                };
                let via = quote!(<#through_ty::Target>::#source_name);
                let (last, check) = if let Some(source_type) = &relation.source_type {
                    // A `#[morph_to]` source reaches one row, so a `has_one` only needs
                    // its `through` to be single (T1).
                    let single = (relation.kind == RelationKind::HasOne)
                        .then(|| quote! { #p::check_single(#through); });
                    (
                        quote!(#p::morph_source_hop::<#source_type, _>(#via)),
                        quote!(#p::check_through_morph::<#target, _, _>(#through, #via); #single),
                    )
                } else {
                    let single = (relation.kind == RelationKind::HasOne).then(|| {
                        quote! { #p::check_single(#through); }
                    });
                    (
                        quote!(#p::hops_of(#via)),
                        quote!(#p::check_through::<#target, _, _>(#through, #via); #single),
                    )
                };
                nested = if relation.source_type.is_some() {
                    quote! {
                        fn nested_uses(
                            __outer: ::core::option::Option<#p::UseContext>,
                        ) -> ::std::vec::Vec<#p::AssociationUse> {
                            let __context = __outer.unwrap_or(#p::UseContext::Through {
                                association: #relation_name,
                                model: <#model as #p::Model>::NAME,
                            });
                            #p::uses_inside(#through, __context)
                        }
                    }
                } else {
                    quote! {
                        fn nested_uses(
                            __outer: ::core::option::Option<#p::UseContext>,
                        ) -> ::std::vec::Vec<#p::AssociationUse> {
                            let __context = __outer.unwrap_or(#p::UseContext::Through {
                                association: #relation_name,
                                model: <#model as #p::Model>::NAME,
                            });
                            let mut __uses = #p::uses_inside(#through, __context);
                            __uses.extend(#p::uses_inside(#via, __context));
                            __uses
                        }
                    }
                };
                if relation.source_type.is_none() {
                    assoc_pk = quote!(#p::association_primary_key_of(#via));
                }
                chain_fn = if relation.source_type.is_none() {
                    quote! {
                        fn chain() -> ::std::vec::Vec<#p::RelationInfo> {
                            let mut __chain = ::std::vec![#p::RelationInfo::of::<Self>()];
                            __chain.extend(#p::chain_of(#via).into_iter().skip(1));
                            __chain.extend(#p::chain_of(#through));
                            __chain
                        }
                    }
                } else {
                    quote! {
                        fn chain() -> ::std::vec::Vec<#p::RelationInfo> {
                            let mut __chain = ::std::vec![#p::RelationInfo::of::<Self>()];
                            __chain.extend(#p::chain_of(#through));
                            __chain
                        }
                    }
                };
                let last = if relation.source_type.is_some() {
                    // Rails writes the `source_type` test in the `ON` of the join to the through table
                    // (`LEFT JOIN taggings ON taggings.taggable_type = 'Video' AND taggings.tag_id = tags.id`),
                    // so a `LEFT JOIN` / `where.missing` over it does not see the other types' rows (D1929).
                    quote! {
                        let mut __source = #last;
                        if let ::core::option::Option::Some(__prev) = __hops.last_mut() {
                            if __prev.extra.is_none()
                                && __source.extra.is_some_and(|e| e.0 == __source.from_table && e.0 == __prev.to_table)
                            {
                                __prev.extra = __source.extra.take();
                            }
                        }
                        __hops.push(__source);
                    }
                } else {
                    quote!(__hops.extend(#last);)
                };
                checks.push(check);
                (
                    hop_card,
                    quote!(#through_ty::Key),
                    quote! {
                        let mut __hops = #through_ty::hops();
                        #last
                        __hops
                    },
                    quote!(#through_ty::source_key(__source)),
                )
            } else if !relation.foreign_key_rest.is_empty()
                && matches!(
                    relation.kind,
                    RelationKind::BelongsTo | RelationKind::HasMany | RelationKind::HasOne
                )
            {
                // A composite link (D206): `foreign_key = (a, b)` names the foreign-key fields in
                // the key order of the table they point at.
                if relation.morph_as.is_some() {
                    return Err(Error::new(
                        name.span(),
                        "`foreign_key = (..)` does not combine with `as`",
                    ));
                }
                // reason: `parse_relation` fills `foreign_key_rest` only after `foreign_key`.
                let mut fks = vec![relation
                    .foreign_key
                    .clone()
                    .expect("a composite link has a first field")];
                fks.extend(relation.foreign_key_rest.iter().cloned());
                let n = fks.len();
                let arity = |what: &str, columns: Tokens| {
                    let message = format!(
                        "`{relation_name}`: the foreign key names {n} fields, but {what} has a different number of key columns"
                    );
                    quote! {
                        const _: () = ::core::assert!(#columns.len() == #n, #message);
                    }
                };
                if relation.kind == RelationKind::BelongsTo {
                    let mut return_composite_belongs = None;
                    let mut columns = Vec::new();
                    let mut nullable = false;
                    for fk in &fks {
                        let Some(field) = self.fields.iter().find(|f| &f.ident == fk) else {
                            return Err(Error::new(
                                fk.span(),
                                format!("`belongs_to({relation_name}: ..)` needs a field `{fk}` on this struct: add `pub {fk}: Id<Parent>` (`Option<Id<Parent>>` when the link is optional)"),
                            ));
                        };
                        nullable |= field.nullable;
                        columns.push(field.column.clone());
                    }
                    if let Some(pk) = &relation.primary_key {
                        // The target side is named, not its key: `primary_key = (a, b)` are
                        // columns of the target, matched in order with the foreign-key fields.
                        let mut pks = vec![pk.clone()];
                        pks.extend(relation.primary_key_rest.iter().cloned());
                        if pks.len() != n {
                            return Err(Error::new(
                                pk.span(),
                                "`primary_key` and `foreign_key` name a different number of fields",
                            ));
                        }
                        let card = if nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let types: Vec<_> = fks
                            .iter()
                            .map(|fk| {
                                // reason: the loop above returned an error for any `fk` that is not a field.
                                let f = self
                                    .fields
                                    .iter()
                                    .find(|f| &f.ident == fk)
                                    .expect("checked above");
                                f.ty.clone()
                            })
                            .collect();
                        let first = &columns[0];
                        let to_first = pks[0].unraw().to_string();
                        let rest = columns[1..].iter().zip(&pks[1..]).map(|(c, t)| {
                            let t = t.unraw().to_string();
                            quote!((#c, #t))
                        });
                        let parts = fks
                            .iter()
                            .zip(&types)
                            .map(|(f, ty)| quote!(#p::KeyField::<#ty>::key_option(&__source.#f)?));
                        let key_ty = quote!(#p::CompositeKey<(#(#types,)*)>);
                        return_composite_belongs = Some((
                            card,
                            key_ty,
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #to_first,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: {
                                        const REST: &[(&str, &str)] = &[#(#rest),*];
                                        REST
                                    },
                                }]
                            },
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        ));
                    }
                    if let Some(done) = return_composite_belongs.take() {
                        done
                    } else {
                        checks.push(arity(
                            "the target",
                            quote!(<#target as #p::Keyed>::KEY_COLUMNS),
                        ));
                        let card = if nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let rest = columns[1..].iter().enumerate().map(|(i, c)| {
                            let i = i + 1;
                            quote!((#c, <#target as #p::Keyed>::KEY_COLUMNS[#i]))
                        });
                        let first = &columns[0];
                        // One typed read per foreign-key field: the target's key component is the
                        // type asked for, so a field that cannot hold it is named, with both types.
                        let parts = fks.iter().enumerate().map(|(i, fk)| {
                        let message = format!(
                            "`belongs_to({relation_name}: ..)`: foreign key column `{fk}` is `{{Self}}`, \
                             but component {i} of the key of the target is `{{__T}}`"
                        );
                        let label = format!("`{fk}` cannot hold `{{__T}}`");
                        let span = fk.span();
                        let read = quote_spanned! { span =>
                            __Component::<<<#target as #p::Keyed>::Key as #p::KeyComponent<#i>>::Part>::part(&__source.#fk)?
                        };
                        quote! {{
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            trait __Component<__T> {
                                fn part(&self) -> ::core::option::Option<__T>;
                            }
                            impl<__T, __F: #p::KeyField<__T>> __Component<__T> for __F {
                                fn part(&self) -> ::core::option::Option<__T> {
                                    #p::KeyField::<__T>::key_option(self)
                                }
                            }
                            #read
                        }}
                    });
                        (
                            card,
                            quote!(<#target as #p::Keyed>::Key),
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: <#target as #p::Keyed>::KEY_COLUMNS[0],
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: {
                                        const REST: &[(&str, &str)] = &[#(#rest),*];
                                        REST
                                    },
                                }]
                            },
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        )
                    }
                } else {
                    let card = if relation.kind == RelationKind::HasMany {
                        quote!(#p::Many)
                    } else {
                        quote!(#p::OptionalOne)
                    };
                    // The owner's side: its key, or the `primary_key = (..)` fields.
                    let (from_first, from_rest, key_ty, source_key) = if let Some(pk) =
                        &relation.primary_key
                    {
                        let mut pks = vec![pk.clone()];
                        pks.extend(relation.primary_key_rest.iter().cloned());
                        if pks.len() != n {
                            return Err(Error::new(
                                pk.span(),
                                "`primary_key` and `foreign_key` name a different number of fields",
                            ));
                        }
                        let mut columns = Vec::new();
                        let mut types = Vec::new();
                        for f in &pks {
                            let Some(field) = self.fields.iter().find(|x| &x.ident == f) else {
                                return Err(Error::new(
                                    f.span(),
                                    format!(
                                        "`primary_key = {f}` needs a field `{f}` on this model"
                                    ),
                                ));
                            };
                            columns.push(field.column.clone());
                            types.push(field.ty.clone());
                        }
                        let first = columns[0].clone();
                        let rest: Vec<Tokens> = columns[1..].iter().map(|c| quote!(#c)).collect();
                        let parts = pks
                            .iter()
                            .zip(&types)
                            .map(|(f, ty)| quote!(#p::KeyField::<#ty>::key_option(&__source.#f)?));
                        (
                            quote!(#first),
                            rest,
                            quote!(#p::CompositeKey<(#(#types,)*)>),
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        )
                    } else {
                        checks.push(arity(
                            "this model",
                            quote!(<#model as #p::Keyed>::KEY_COLUMNS),
                        ));
                        let rest: Vec<Tokens> = (1..n)
                            .map(|i| quote!(<#model as #p::Keyed>::KEY_COLUMNS[#i]))
                            .collect();
                        (
                            quote!(<#model as #p::Keyed>::KEY_COLUMNS[0]),
                            rest,
                            quote!(<#model as #p::Keyed>::Key),
                            quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                        )
                    };
                    let rest = fks[1..].iter().zip(&from_rest).map(|(fk, from)| {
                        let to = fk.unraw().to_string();
                        quote!((#from, #to))
                    });
                    let first_to = fks[0].unraw().to_string();
                    (
                        card,
                        key_ty,
                        quote! {
                            ::std::vec![#p::Hop {
                                from_table: <#model as #p::Model>::TABLE,
                                key: ::core::option::Option::None,
                                from_col: #from_first,
                                to_table: <#target as #p::Model>::TABLE,
                                to_col: #first_to,
                                extra: ::core::option::Option::None,
                                scope: #p::default_hop_scope::<#target>(),
                                rest: {
                                    const REST: &[(&str, &str)] = &[#(#rest),*];
                                    REST
                                },
                            }]
                        },
                        source_key,
                    )
                }
            } else {
                match relation.kind {
                    RelationKind::BelongsTo => {
                        let fk = relation
                            .foreign_key
                            .clone()
                            .unwrap_or_else(|| format_ident!("{}_id", name));
                        let Some(field) = self.fields.iter().find(|f| f.ident == fk) else {
                            return Err(Error::new(
                                name.span(),
                                format!("`belongs_to({relation_name}: ..)` needs a field `{fk}` on this struct: add `pub {fk}: Id<Parent>` (`Option<Id<Parent>>` when the link is optional)"),
                            ));
                        };
                        let column = &field.column;
                        let card = if field.nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let (key_ty, to_col) = match &relation.primary_key {
                            Some(pk) => {
                                let fty = &field.ty;
                                (quote!(#fty), quote!(#p::column_name(<#target>::#pk)))
                            }
                            None => (
                                quote!(<#target as #p::Keyed>::Key),
                                quote!(<#target as #p::Keyed>::KEY_COLUMN),
                            ),
                        };
                        (
                            card,
                            key_ty,
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #column,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #to_col,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: &[],
                                }]
                            },
                            quote!(#p::KeyField::<Self::Key>::key_option(&__source.#fk)),
                        )
                    }
                    RelationKind::Habtm => {
                        // `join_table = ".."` names the table; omitted, it is the name Rails derives
                        // from the two table names (`habtm_join_table`, HB D218), computed once.
                        let join = match &relation.join_table {
                            Some(join) => quote!(#join),
                            None => quote! {{
                                static __JOIN: ::std::sync::OnceLock<&'static str> =
                                    ::std::sync::OnceLock::new();
                                *__JOIN.get_or_init(|| {
                                    ::std::boxed::Box::leak(
                                        #p::habtm_join_table(
                                            <#model as #p::Model>::TABLE,
                                            <#target as #p::Model>::TABLE,
                                        )
                                        .into_boxed_str(),
                                    )
                                })
                            }},
                        };
                        let self_col = relation.habtm_self.as_ref().map_or_else(
                            || format!("{}_id", self.module.unraw()),
                            syn::LitStr::value,
                        );
                        let other_col = relation.habtm_other.as_ref().map_or_else(
                            || {
                                let last = match target {
                                    Type::Path(path) => {
                                        path.path.segments.last().map(|s| s.ident.to_string())
                                    }
                                    _ => None,
                                };
                                format!("{}_id", snake_case(&last.unwrap_or_default()))
                            },
                            syn::LitStr::value,
                        );
                        items.push(quote! {
                            impl #p::Habtm for #name {}
                        });
                        (
                            quote!(#p::Many),
                            quote!(<#model as #p::Keyed>::Key),
                            quote! {
                                ::std::vec![
                                    #p::Hop {
                                        from_table: <#model as #p::Model>::TABLE,
                                        key: ::core::option::Option::None,
                                        from_col: <#model as #p::Keyed>::KEY_COLUMN,
                                        to_table: #join,
                                        to_col: #self_col,
                                        extra: ::core::option::Option::None,
                                        scope: #p::HopScope::default(),
                                        rest: &[],
                                    },
                                    #p::Hop {
                                        from_table: #join,
                                        key: ::core::option::Option::None,
                                        from_col: #other_col,
                                        to_table: <#target as #p::Model>::TABLE,
                                        to_col: <#target as #p::Keyed>::KEY_COLUMN,
                                        extra: ::core::option::Option::None,
                                        scope: #p::default_hop_scope::<#target>(),
                                        rest: &[],
                                    },
                                ]
                            },
                            quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                        )
                    }
                    RelationKind::HasMany | RelationKind::HasOne => {
                        let card = if relation.kind == RelationKind::HasMany {
                            quote!(#p::Many)
                        } else {
                            quote!(#p::OptionalOne)
                        };
                        // A subtype's polymorphic name is its base's (Rails `polymorphic_name`).
                        let morph_owner = match &self.sti_base {
                            Some(base) => quote!(#base),
                            None => quote!(#model),
                        };
                        if let Some(field) = &relation.morph_as {
                            for (stated, getter, what) in [
                                (&relation.morph_type, quote!(morph_type_column), "kind"),
                                (&relation.morph_key, quote!(morph_id_column), "key"),
                            ] {
                                if let Some(column) = stated {
                                    let text = column.unraw().to_string();
                                    let message = format!(
                                        "`{}`: `{column}` is not the {what} column the `#[morph_to]` field `{field}` stores",
                                        relation.name,
                                    );
                                    checks.push(quote! {
                                        const _: () = ::core::assert!(
                                            #p::same_str(#p::#getter::<#morph_owner, _>(<#target>::#field), #text),
                                            #message
                                        );
                                    });
                                }
                            }
                        }
                        let hops = if let Some(field) = &relation.morph_as {
                            // `dependent = nullify` clears the reference: its field must be
                            // an optional `#[morph_to]` (D207).
                            let nullifies = relation
                                .dependent
                                .as_ref()
                                .is_some_and(|d| d == "nullify")
                                .then(|| quote!(#p::require_optional_morph(<#target>::#field);));
                            // An STI subtype reads the reference by the base class name, as Rails'
                            // `polymorphic_name` does (`Dog.toys` asks `owner_type = 'Animal'`).
                            // The reference may name the base or the subtype itself (its stored name is
                            // the base's either way), so the kind is left to inference.
                            let hop = match self.sti_within.first() {
                                Some(base) => quote!({
                                    use #p::MorphProbeSub as _;
                                    #p::MorphProbe::<#model, #base, _>::new(<#target>::#field).hop()
                                }),
                                None => quote!(#p::morph_hop::<#model, _>(<#target>::#field)),
                            };
                            quote! {
                                {
                                    #nullifies
                                    ::std::vec![#hop]
                                }
                            }
                        } else {
                            let fk = relation
                                .foreign_key
                                .clone()
                                .unwrap_or_else(|| format_ident!("{}_id", self.module));
                            // The target's column, by its typed constant: a name the target lacks is a
                            // compile error (Rails: `UnknownAttributeError` at the first write), and a
                            // renamed column (`#[column(name = ..)]`) is read by its database name.
                            let column = quote!(#p::foreign_key_column(<#target>::#fk));
                            // A `primary_key = field` link reads that column (a composite-key
                            // owner has no single key column).
                            let from_col = match relation
                                .primary_key
                                .as_ref()
                                .and_then(|pk| self.fields.iter().find(|f| &f.ident == pk))
                            {
                                Some(field) => {
                                    let column = &field.column;
                                    quote!(#column)
                                }
                                None => quote!(<#model as #p::Keyed>::KEY_COLUMN),
                            };
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #from_col,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #column,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: &[],
                                }]
                            }
                        };
                        if let Some(pk) = &relation.primary_key {
                            // `as` keeps its type test; the id side reads the `primary_key` field.
                            let Some(field) = self.fields.iter().find(|f| &f.ident == pk) else {
                                return Err(Error::new(
                                    pk.span(),
                                    format!(
                                        "`primary_key = {pk}` needs a field `{pk}` on this model"
                                    ),
                                ));
                            };
                            let (fty, col) = (&field.ty, &field.column);
                            let hops = quote! {{
                                let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                                __hops[0].from_col = #col;
                                __hops
                            }};
                            (
                                card,
                                quote!(#fty),
                                hops,
                                quote!(#p::KeyField::<Self::Key>::key_option(&__source.#pk)),
                            )
                        } else {
                            (
                                card,
                                quote!(<#model as #p::Keyed>::Key),
                                hops,
                                quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                            )
                        }
                    }
                }
            };
            let card = if relation.readonly {
                quote!(#p::Frozen<#card>)
            } else {
                card
            };
            let inverse_name = match &relation.inverse_of {
                Some(inverse) => {
                    let inverse = inverse.to_string();
                    quote!(::core::option::Option::Some(#inverse))
                }
                None => quote!(::core::option::Option::None),
            };
            let hops = match &relation.scope {
                Some(scope) => quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::scope_last::<#target, _, _>(&mut __hops, #scope, #inverse_name);
                        __hops
                    }
                },
                None => hops,
            };
            let hops = match &relation.scope_on {
                Some(scope) => quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::scope_link(&mut __hops, #scope);
                        __hops
                    }
                },
                None => hops,
            };
            let hops = if relation.kind == RelationKind::HasOne && relation.through.is_none() {
                quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::first_last(&mut __hops);
                        __hops
                    }
                }
            } else {
                hops
            };
            let hops = if relation.scope_with.is_some() {
                quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::owner_only_last(&mut __hops);
                        __hops
                    }
                }
            } else {
                hops
            };
            let through_merge = relation
                .through
                .as_ref()
                .filter(|_| !relation.disable_joins)
                .map(|through| {
                    quote! {
                        fn link_scope_merge(
                            __query: #p::Query<#target>,
                            __owner: &#model,
                        ) -> #p::Query<#target> {
                            #p::through_owner_scope::<#through, #target>(__query, __owner)
                        }
                    }
                });
            let owner_scope = relation.scope_with.as_ref().map(|scope| {
                quote! {
                    fn owner_scope(
                        __query: #p::Query<#target>,
                        __owner: &#model,
                    ) -> #p::Query<#target> {
                        let __scope: fn(#p::Query<#target>, &#model) -> #p::Query<#target, _> = #scope;
                        #p::requery(__scope(__query, __owner))
                    }
                }
            });
            let owner_scoped_const = relation
                .scope_with
                .as_ref()
                .map(|_| quote! { const OWNER_SCOPED: bool = true; });
            let through_flag = relation.through.is_some();
            let kind_name = match (relation.kind, relation.through.is_some()) {
                (RelationKind::BelongsTo, _) => "belongs_to",
                (RelationKind::HasOne, _) => "has_one",
                (RelationKind::HasMany, _) => "has_many",
                (RelationKind::Habtm, _) => "has_and_belongs_to_many",
            };
            // A subtype (`sti(.., within = [Base])`) is stored as its base, which is the morph
            // target: its rows carry no seed of their own type.
            let inv = if relation.morph_as.is_some()
                && relation.through.is_none()
                && !self.sti_within.is_empty()
            {
                quote!(#p::PolymorphicInverse)
            } else if relation.morph_as.is_some() && relation.through.is_none() {
                // An `as =` relation: Rails finds the inverse by itself (the target's polymorphic
                // `belongs_to`), and an `inverse_of` written on it names the same one (D264).
                match (module_of(target), &relation.morph_as) {
                    (Some(target_module), Some(field)) => {
                        quote!(#p::PolymorphicSeeded<#target_module::#field>)
                    }
                    _ => quote!(#p::PolymorphicInverse),
                }
            } else if let Some(inverse) = &relation.inverse_of {
                // `belongs_to :branch, inverse_of: :branch` on `Branch -> Branch`: the relation names itself as its inverse
                // (Rails `InverseOfAssociationRecursiveError`, raised when it is read; here it does not compile, D2808).
                if *inverse == relation.name
                    && quote!(#target).to_string() == quote!(#model).to_string()
                {
                    return Err(Error::new(
                        inverse.span(),
                        format!(
                            "Inverse association {} (:{} in {}) is recursive.",
                            inverse, inverse, model
                        ),
                    ));
                }
                let Some(target_module) = module_of(target) else {
                    return Err(Error::new(
                        inverse.span(),
                        "`inverse_of` needs the target written as a plain model path",
                    ));
                };
                checks.push(quote! {
                    #p::check_inverse::<#name, #target_module::#inverse>();
                });
                if relation.through.is_some() {
                    quote!(#p::InfoInverseOf<#target_module::#inverse>)
                } else {
                    quote!(#p::InverseOf<#target_module::#inverse>)
                }
            } else {
                quote!(#p::NoInverse)
            };
            // `strict_loading` on the declaration refuses a lazy `related(..)` (STRICT_LAZY below); the rows
            // a preload reads are not marked (Rails: the option guards the association, not its records); the
            // rows an `eager_load` joins are (`DeclaredStrict`, D2807).
            let inv = if relation.strict_loading {
                quote!(#p::DeclaredStrict<#p::Declared<#inv>>)
            } else {
                quote!(#p::Declared<#inv>)
            };
            let strict_lazy = relation.strict_loading;
            let strict_lazy_off = relation.strict_loading_off;
            let opt = |flag: Option<bool>| match flag {
                Some(flag) => quote!(::core::option::Option::Some(#flag)),
                None => quote!(::core::option::Option::None),
            };
            let callback_consts: Vec<Tokens> = relation
                .callbacks
                .iter()
                .map(|(which, f)| {
                    let which = Ident::new(which, f.span());
                    // `before_add = f` or `before_add = (f, g)`: run in this order.
                    let list: Vec<&Expr> = match f {
                        Expr::Tuple(tuple) => tuple.elems.iter().collect(),
                        single => vec![single],
                    };
                    quote! {
                        const #which: &'static [fn(
                            #p::Owner<'_, #model>,
                            #p::Member<'_, #target>,
                        ) -> #p::Result<()>] = &[#(#list),*];
                    }
                })
                .collect();
            let deprecated = relation.deprecated;
            let disable_joins = relation.disable_joins;
            let autosave_opt = opt(relation.autosave);
            let validate_opt = opt(relation.validate);
            let size_bound = |bound: &Option<Expr>| match bound {
                Some(expr) => quote!(::core::option::Option::Some((#expr) as usize)),
                None => quote!(::core::option::Option::None),
            };
            let presence_flag = relation.presence;
            let (size_min, size_max) = match &relation.size {
                Some((min, max)) => (size_bound(min), size_bound(max)),
                None if presence_flag => (
                    quote!(::core::option::Option::Some(1usize)),
                    size_bound(&None),
                ),
                None => (size_bound(&None), size_bound(&None)),
            };
            // D165: a `has_many`'s `counter_cache = col` names the owner's count column; only such
            // a relation is `Counted`, so `reset(relation)` of any other is a compile error.
            let active_flag = !relation.counter_inactive;
            let counter_fn = match (
                &relation.counter_cache,
                relation.kind == RelationKind::HasMany,
            ) {
                (Some(column), true) => quote! {
                    const COUNTER_ACTIVE: bool = #active_flag;
                    fn counter_cache() -> ::core::option::Option<#p::RelColumn> {
                        ::core::option::Option::Some(#p::RelColumn::new(
                            <#model as #p::Model>::TABLE,
                            #p::counter_column::<#model, _>(<#model>::#column),
                        ))
                    }
                },
                (Some(_), false) if relation.kind == RelationKind::BelongsTo && relation.touch => {
                    quote! {
                        const COUNTER_TOUCH: bool = true;
                    }
                }
                _ => quote! {},
            };
            // A `through` read joins the middle table, so a query of the target over it may merge a
            // query of that table (`mary.related_through(Author::comments).merge_joined(..)`, D547).
            let through_scope = match (&relation.through, relation.disable_joins) {
                (Some(through), false) => quote! {
                    impl #p::ThroughScope for #name {
                        type Scope = (#target, <#through as #p::Relation>::Target);
                    }
                },
                _ => quote! {},
            };
            let active = !relation.counter_inactive;
            let counted = match (
                &relation.counter_cache,
                relation.kind == RelationKind::HasMany,
            ) {
                (Some(column), true) => quote! {
                    impl #p::Counted for #name {
                        const ACTIVE: bool = #active;
                        fn counter() -> &'static str {
                            #p::counter_column::<#model, _>(<#model>::#column)
                        }
                    }
                },
                // `has_many :tags, through: :post_tags`, the through association counted: the reset
                // counts that association's rows and writes its counter column (Rails `reset_counters`).
                (None, true)
                    if relation.through.as_ref().is_some_and(|through| {
                        self.relations.iter().any(|r| {
                            &r.name == through
                                && r.counter_cache.is_some()
                                && r.kind == RelationKind::HasMany
                        })
                    }) =>
                {
                    let through = relation.through.as_ref();
                    quote! {
                        impl #p::Counted for #name {
                            const ACTIVE: bool = <#through as #p::Counted>::ACTIVE;
                            fn counter() -> &'static str {
                                <#through as #p::Counted>::counter()
                            }
                            fn live_count<E: #p::Executor>(
                                key: &Self::Key,
                                db: &E,
                            ) -> impl ::core::future::Future<Output = #p::Result<i64>> + ::core::marker::Send {
                                <#through as #p::Counted>::live_count(key, db)
                            }
                        }
                    }
                }
                _ => quote! {},
            };
            items.push(quote! {
                #[derive(Clone, Copy, Debug)]
                pub struct #name;
                impl #p::Relation for #name {
                    type Source = #model;
                    type Target = #target;
                    type Card = #card;
                    type Key = #key;
                    type Inv = #inv;
                    const NAME: &'static str = #relation_name;
                    const KIND: &'static str = #kind_name;
                    const DEPRECATED: bool = #deprecated;
                    const STRICT_LAZY: bool = #strict_lazy;
                    const STRICT_LAZY_OFF: bool = #strict_lazy_off;
                    const THROUGH: bool = #through_flag;
                    const DISABLE_JOINS: bool = #disable_joins;
                    #counter_fn
                    fn association_primary_key() -> ::core::option::Option<#p::RelColumn> {
                        #assoc_pk
                    }
                    fn source_primary_key() -> ::core::option::Option<#p::RelColumn> {
                        #[allow(unused_imports)]
                        use #p::{KeyProbe, ViaKeyed, ViaNone};
                        (&KeyProbe::<#model>::new()).key_column()
                    }
                    #chain_fn
                    const AUTOSAVE: ::core::option::Option<bool> = #autosave_opt;
                    const VALIDATE: ::core::option::Option<bool> = #validate_opt;
                    const SIZE_MIN: ::core::option::Option<usize> = #size_min;
                    const SIZE_MAX: ::core::option::Option<usize> = #size_max;
                    const PRESENCE: bool = #presence_flag;
                    #(#callback_consts)*
                    fn hops() -> ::std::vec::Vec<#p::Hop> {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        for __hop in &mut __hops {
                            if __hop.key.is_none() {
                                __hop.key = ::core::option::Option::Some(#p::decode_key::<Self::Key>);
                            }
                        }
                        __hops
                    }
                    fn source_key(__source: &#model) -> ::core::option::Option<Self::Key> {
                        #source_key
                    }
                    #owner_scoped_const
                    #owner_scope
                    #through_merge
                    #link_items
                    #nested
                }
                #counted
                #through_scope
            });
            if let Some(nested) = &relation.nested {
                let allow = nested.allow_destroy;
                let only = nested.update_only;
                let index = nested.index_errors;
                let limit = match &nested.limit {
                    Some(n) => quote!(::core::option::Option::Some((#n) as usize)),
                    None => quote!(::core::option::Option::None),
                };
                let params = quote!(<#target as #p::NestedModel>::Params);
                let reject = match &nested.reject {
                    None => quote!(::core::option::Option::None),
                    Some(NestedReject::AllBlank) => {
                        quote!(::core::option::Option::Some(<#params as #p::NestedParams>::__blank as fn(&#params) -> bool))
                    }
                    Some(NestedReject::Empty) => {
                        quote!(::core::option::Option::Some(<#params as #p::NestedParams>::__empty as fn(&#params) -> bool))
                    }
                    Some(NestedReject::With(f)) => {
                        quote!(::core::option::Option::Some(#f as fn(&#params) -> bool))
                    }
                };
                let owner_ty = quote!(<#name as #p::Relation>::Source);
                let limit_fn = match &nested.limit_fn {
                    Some(f) => {
                        quote!(const LIMIT_FN: ::core::option::Option<fn() -> usize> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                let limit_of = match &nested.limit_of {
                    Some(f) => {
                        quote!(const LIMIT_OF: ::core::option::Option<fn(&#owner_ty) -> usize> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                let reject_of = match &nested.reject_of {
                    Some(f) => {
                        quote!(const REJECT_OF: ::core::option::Option<fn(::core::option::Option<&#owner_ty>, &#params) -> bool> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                // A new `has_one` replaces the old: `restrict` cannot apply, the old one is set free.
                let replace = dependent_tokens(&p, relation.dependent.as_ref(), "Nullify");
                items.push(quote! {
                    impl #p::NestedRel for #name {
                        const REPLACE: ::core::option::Option<#p::Dependent> = #replace;
                        const ALLOW_DESTROY: bool = #allow;
                        const UPDATE_ONLY: bool = #only;
                        const INDEX_ERRORS: bool = #index;
                        const LIMIT: ::core::option::Option<usize> = #limit;
                        const REJECT: ::core::option::Option<fn(&#params) -> bool> = #reject;
                        #limit_fn
                        #limit_of
                        #reject_of
                    }
                });
            }
            {
                let dependent = dependent_tokens(&p, relation.dependent.as_ref(), "Restrict");
                let proxy = match (&relation.through, relation.kind) {
                    (Some(through), kind) if kind != RelationKind::Habtm => {
                        // `counter_cache = col` on a `through` names the owner's count column, which
                        // a `dependent` unlink moves (HT, D202).
                        let counter = match &relation.counter_cache {
                            Some(column) => quote! {
                                fn counter() -> ::core::option::Option<&'static str> {
                                    ::core::option::Option::Some(#p::counter_column::<#model, _>(<#model>::#column))
                                }
                            },
                            None => quote! {},
                        };
                        let source_const =
                            if relation.source_type.is_some() {
                                quote! {}
                            } else {
                                let source_name = relation.source.clone().unwrap_or_else(|| {
                                    match relation.kind {
                                        RelationKind::HasMany => {
                                            format_ident!("{}", singular(&name.unraw().to_string()))
                                        }
                                        _ => name.clone(),
                                    }
                                });
                                let text = source_name.unraw().to_string();
                                quote! { const SOURCE_NAME: &'static str = #text; }
                            };
                        let via = if relation.source_type.is_some() {
                            quote!(#p::MorphVia)
                        } else {
                            let source_name =
                                relation
                                    .source
                                    .clone()
                                    .unwrap_or_else(|| match relation.kind {
                                        RelationKind::HasMany => {
                                            format_ident!("{}", singular(&name.unraw().to_string()))
                                        }
                                        _ => name.clone(),
                                    });
                            let hash = rel_hash(&source_name.unraw().to_string());
                            quote!(<<#through as #p::Relation>::Target as #p::RelOf<#hash>>::Rel)
                        };
                        items.push(quote! {
                            // A `through` used as the `source` of another is nested: its writers
                            // compile and answer `Error::Unsupported` (Rails'
                            // `ThroughNestedAssociationsAreReadonly`).
                            impl #p::ThroughSource for #name {}
                            impl #p::ThroughJoin for #name {
                                type Via = #via;
                                type Join = <#through as #p::Relation>::Target;
                                type JoinRel = #through;
                                const JOIN_NAME: &'static str = <#through as #p::Relation>::NAME;
                                #source_const
                                const DEPENDENT: ::core::option::Option<#p::Dependent> = #dependent;
                                #counter
                            }
                        });
                        Some(if kind == RelationKind::HasMany {
                            quote!(#p::ThroughManyOf)
                        } else {
                            quote!(#p::ThroughOneOf)
                        })
                    }
                    (None, RelationKind::HasMany) | (None, RelationKind::HasOne) => {
                        items.push(quote! {
                            impl #p::Owns for #name {
                                const DEPENDENT: ::core::option::Option<#p::Dependent> = #dependent;
                            }
                        });
                        Some(if relation.kind == RelationKind::HasMany {
                            quote!(#p::HasManyOf)
                        } else {
                            quote!(#p::HasOneOf)
                        })
                    }
                    (None, RelationKind::BelongsTo) => {
                        items.push(quote! {
                            impl #p::Parent for #name {}
                            impl #p::ThroughSource for #name {}
                        });
                        Some(quote!(#p::BelongsToOf))
                    }
                    (None, RelationKind::Habtm) => Some(quote!(#p::HabtmOf)),
                    _ => None,
                };
                if let Some(proxy) = proxy {
                    items.push(quote! {
                        impl #p::Assoc for #name {
                            type Proxy<'__a> = #proxy<'__a, #name>;
                            fn __proxy(__owner: &#model) -> Self::Proxy<'_> {
                                #proxy::<'_, #name>::__new(__owner)
                            }
                        }
                    });
                }
            }
            items.push(self.has_trait(
                name,
                &quote!(#p::Include<#name, N>),
                &quote!(N: #p::LoadSet<#target>, T: #p::LoadSet<#model>),
                &quote!(N: #p::LoadSet<#target>),
                &card,
                &quote!(#p::Reached<#name, N>),
            ));
            if matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm) {
                items.push(self.count_trait(name));
            }
            if matches!(
                relation.kind,
                RelationKind::BelongsTo | RelationKind::HasOne
            ) && relation.through.is_none()
            {
                // The slot an `inverse_of` on the other side fills.
                items.push(self.seeded_trait(name, target, &card));
            }
        }

        Ok(quote! {
            #[allow(non_camel_case_types, non_snake_case, dead_code)]
            #vis mod #module {
                use super::*;

                /// The row type of a query with the relations `R` loaded, in the order of
                /// the `with` calls: `With<(author, comments)>`.
                pub type With<R> = #p::With<#model, R>;

                /// The columns `set_some` may write: the ones the typed setters write (not the
                /// key, not a lock version).
                #[doc(hidden)]
                #[diagnostic::on_unimplemented(
                    message = "`set_some` cannot write this column",
                    label = "the key and the lock version have no setter"
                )]
                pub trait __settable {}

                /// The columns `will_change` may mark: the settable ones and the `#[transient]`
                /// attributes (Rails `attribute_will_change!` of a virtual attribute).
                #[doc(hidden)]
                pub trait __willable {}

                /// A `#[transient]` attribute: `FORCED` is the name a new record's draft files its
                /// `will_change` under (`~~name`).
                #[doc(hidden)]
                pub trait __virtual {
                    const FORCED: &'static str;
                }

                /// One loaded thing as a field of the serialized record (a relation by its
                /// name); a value an `inverse_of` seeded is not written.
                #[doc(hidden)]
                pub trait __ser_head: #p::Load<#model> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        value: &<Self as #p::Load<#model>>::Value,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error>;
                }

                impl<I: #p::Relation<Source = #model>> __ser_head for #p::Seeded<I> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl __ser_head for #p::StrictMark {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl __ser_head for #p::LooseMark {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                /// Every loaded thing of a load list, as fields.
                #[doc(hidden)]
                pub trait __ser_set: #p::LoadSet<#model> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        values: &<Self as #p::LoadSet<#model>>::Values,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error>;
                }

                impl __ser_set for () {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _values: &(),
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl<H: __ser_head, T: __ser_set> __ser_set for (H, T) {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        values: &<Self as #p::LoadSet<#model>>::Values,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        <H as __ser_head>::__ser(&values.0, map)?;
                        <T as __ser_set>::__ser(&values.1, map)
                    }
                }

                // Same-named types elsewhere make the compiler print `post::title`
                // rather than a bare `title` in diagnostics.
                #[doc(hidden)]
                pub mod __names {
                    #(#decoys)*
                }

                #(#items)*

                // `through` and `source` must lead where the declaration says.
                #[allow(dead_code)]
                fn __check_relations() {
                    #(#checks)*
                }
            }
        })
    }

    /// The accessor trait of `Query::with_count(Model::name)`: implemented for load lists that
    /// hold the count of the relation, and the serialized `<name>_count` field.
    fn count_trait(&self, name: &Ident) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let has = format_ident!("__count_{}", name.unraw());
        let message = format!(
            "the count of `{module}::{}` is not loaded; add `.with_count({model_name}::{})` to the query",
            name.unraw(),
            name.unraw(),
        );
        let label = format!("`{}` was not counted with `.with_count(..)`", name.unraw());
        let key = format!("{}_count", name.unraw());
        // A model with a column of that name already serializes it (a counter cache).
        let taken = self.fields.iter().any(|f| f.ident.unraw() == key);
        let serialize = quote! {
            fn __ser<S: #p::serde::ser::SerializeMap>(
                __value: &<Self as #p::Load<#model>>::Value,
                map: &mut S,
            ) -> ::core::result::Result<(), S::Error> {
                // An alias (`with_count_as`, D1348) names its own key; the default is the
                // relation's `<name>_count`, unless a column of that name is there already.
                if !<A as #p::CountName>::ALIASED && #taken {
                    return ::core::result::Result::Ok(());
                }
                map.serialize_entry(<A as #p::CountName>::key(#key), __value)
            }
        };
        quote! {
            impl<A: #p::CountName> __ser_head for #p::WithCount<#name, A> {
                #serialize
            }

            #[doc(hidden)]
            #[diagnostic::on_unimplemented(message = #message, label = #label)]
            pub trait #has<I>: #p::LoadSet<#model> {
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64;
            }

            impl<T> #has<#p::Here> for (#p::WithCount<#name, ()>, T)
            where
                T: #p::LoadSet<#model>,
            {
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64 {
                    __values.0
                }
            }

            #[diagnostic::do_not_recommend]
            impl<I, H, T> #has<#p::There<I>> for (H, T)
            where
                H: #p::Load<#model>,
                T: #has<I>,
            {
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64 {
                    <T as #has<I>>::__count(&__values.1)
                }
            }
        }
    }

    /// The accessor for a relation that was filled from the other side (`inverse_of`).
    fn seeded_trait(&self, name: &Ident, target: &Type, card: &Tokens) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let has = format_ident!("__has_{}", name.unraw());
        let model = self.model;
        quote! {
            impl<T> #has<#p::Here> for (#p::Seeded<#name>, T)
            where
                T: #p::LoadSet<#model>,
            {
                type Item = #target;
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                    &__values.0
                }
            }
        }
    }

    /// The trait behind one loaded-relation accessor: implemented for load lists that
    /// contain the relation, wherever it sits in the list.
    fn has_trait(
        &self,
        name: &Ident,
        head: &Tokens,
        head_bounds: &Tokens,
        loader_bounds: &Tokens,
        card: &Tokens,
        item: &Tokens,
    ) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let has = format_ident!("__has_{}", name.unraw());
        let message = format!(
            "relation `{module}::{}` is not loaded; add `.with({model_name}::{})` to the query",
            name.unraw(),
            name.unraw(),
        );
        let label = format!("`{}` was not asked for with `.with(..)`", name.unraw());
        let is_include = head.to_string().contains("Include");
        let (generics, loader_generics) = if is_include {
            (quote!(<N, T>), quote!(<N>))
        } else {
            (quote!(<T>), quote!())
        };
        let relation_text = name.unraw().to_string();
        let loader_where = if loader_bounds.is_empty() {
            quote!()
        } else {
            quote!(#loader_bounds,)
        };
        // A relation is a field named after it. A polymorphic reference's record enum is
        // not written (its loader is not generic, so it has no bound to wait on).
        let ser_head = if is_include {
            quote! {
                impl #loader_generics __ser_head for #head
                where
                    #loader_where
                    #head: #p::Load<#model>,
                    <#head as #p::Load<#model>>::Value: #p::serde::Serialize,
                {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        __value: &<Self as #p::Load<#model>>::Value,
                        __map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        __map.serialize_entry(#relation_text, __value)
                    }
                }
            }
        } else {
            quote! {
                impl __ser_head for #head {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }
            }
        };
        // The same relation joined into a parent's `eager_load` (EP, D248) reads like an include.
        let nested_impls = if is_include {
            quote! {
                impl #loader_generics __ser_head for #p::JoinedNested<#head>
                where
                    #loader_where
                    #head: #p::Load<#model>,
                    <#head as #p::Load<#model>>::Value: #p::serde::Serialize,
                {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        __value: &<Self as #p::Load<#model>>::Value,
                        __map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        __map.serialize_entry(#relation_text, __value)
                    }
                }

                impl #generics #has<#p::Here> for (#p::JoinedNested<#head>, T)
                where
                    #head_bounds
                {
                    type Item = #item;
                    fn __get(
                        __values: &<Self as #p::LoadSet<#model>>::Values,
                    ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                        &__values.0
                    }
                }
            }
        } else {
            quote!()
        };
        quote! {
            #ser_head

            #nested_impls

            #[doc(hidden)]
            #[diagnostic::on_unimplemented(message = #message, label = #label)]
            pub trait #has<I>: #p::LoadSet<#model> {
                type Item: ::core::clone::Clone + ::core::fmt::Debug + ::core::marker::Send + ::core::marker::Sync + 'static;
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item>;
            }

            impl #generics #has<#p::Here> for (#head, T)
            where
                #head_bounds
            {
                type Item = #item;
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                    &__values.0
                }
            }

            #[diagnostic::do_not_recommend]
            impl<I, H, T> #has<#p::There<I>> for (H, T)
            where
                H: #p::Load<#model>,
                T: #has<I>,
            {
                type Item = <T as #has<I>>::Item;
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                    <T as #has<I>>::__get(&__values.1)
                }
            }
        }
    }

    /// The marker of a polymorphic reference: conditions and the loader.
    fn morph_marker(&self, field: &FieldInfo, morph: &MorphInfo) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let ident = &field.ident;
        let (type_column, id_column) = morph.columns(&field.column);
        let id_columns = morph.key_columns(&field.column);
        let key_enum = &morph.key_enum;
        let record_enum = &morph.record_enum;
        let target_trait = format_ident!("__{}_target", ident.unraw());

        let id_arity = id_columns.len();
        let arity_message = format!(
            "`{}`: `id = (..)` names {id_arity} columns, but a target has a different number of key columns",
            field.ident
        );
        let arity_checks = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            quote! {
                const _: () = ::core::assert!(
                    <#ty as #p::Keyed>::KEY_COLUMNS.len() == #id_arity,
                    #arity_message
                );
            }
        });
        let target_impls = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            let stored = &target.stored;
            quote! {
                impl #target_trait for #ty {
                    const STORED: &'static str = #stored;
                }
            }
        });
        let seed_value_nullable = field.nullable;
        let morph_to_impls = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            let variant = &target.variant;
            let value = if seed_value_nullable {
                quote!(::core::option::Option<#record_enum>)
            } else {
                quote!(#record_enum)
            };
            let seeded = if seed_value_nullable {
                quote!(::core::option::Option::Some(#record_enum::#variant(::core::clone::Clone::clone(__owner))))
            } else {
                quote!(#record_enum::#variant(::core::clone::Clone::clone(__owner)))
            };
            quote! {
                impl #p::MorphTo<#ty> for #ident {
                    const STORED: &'static str = <#ty as #target_trait>::STORED;
                }
                impl #p::MorphSeed<#ty> for #ident {
                    type Target = #model;
                    type Record = #value;
                    fn seed(__owner: &#ty) -> #value {
                        #seeded
                    }
                }
            }
        });
        let eq_arms = morph
            .targets
            .iter()
            .map(|target| {
                let variant = &target.variant;
                let stored = &target.stored;
                let bind = morph.bind_of(&p, &quote!(__id));
                quote! { #key_enum::#variant(__id) => (#stored, #bind) }
            })
            .collect::<Vec<_>>();
        let key_lists: Vec<Ident> = (0..morph.targets.len())
            .map(|i| format_ident!("__keys_{}", i))
            .collect();
        let maps: Vec<Ident> = (0..morph.targets.len())
            .map(|i| format_ident!("__rows_{}", i))
            .collect();
        let declare: Vec<Tokens> = morph
            .targets
            .iter()
            .zip(&key_lists)
            .map(|(target, list)| {
                let key_ty = morph.variant_ty(&p, target);
                quote! {
                    let mut #list: ::std::vec::Vec<#key_ty> = ::std::vec::Vec::new();
                }
            })
            .collect();
        let collect: Vec<Tokens> = morph.targets.iter().zip(&key_lists).map(|(target, list)| {
            let variant = &target.variant;
            quote! { #key_enum::#variant(__id) => #list.push(::core::clone::Clone::clone(__id)) }
        }).collect();
        let fetch: Vec<Tokens> = morph
            .targets
            .iter()
            .zip(key_lists.iter().zip(&maps))
            .map(|(target, (list, map))| {
                let ty = &target.ty;
                if let Some(column) = &target.primary_key {
                    let column_name = column.unraw().to_string();
                    // The reference holds the column's text, so the column is a `String`; the
                    // target's field type is invisible here, so a local trait says so by name.
                    let message = format!(
                        "`morph_to(.., primary_key = {column_name})`: column `{column_name}` is `{{Self}}`, \
                         but a reference holds the column's text, so it must be a `String`"
                    );
                    let label = format!("`{column_name}` is not a `String` column");
                    let column_span = column.span();
                    let read = quote_spanned! { column_span =>
                        <_ as __TextColumn>::text(&__row.#column)
                    };
                    return quote! {
                        let #map = #p::load_by_column::<#ty, E>(
                            <#ty as #p::Model>::TABLE,
                            #column_name,
                            |__row: &#ty| -> ::std::string::String {
                                #[diagnostic::on_unimplemented(message = #message, label = #label)]
                                trait __TextColumn {
                                    fn text(&self) -> ::std::string::String;
                                }
                                impl __TextColumn for ::std::string::String {
                                    fn text(&self) -> ::std::string::String {
                                        ::std::string::String::clone(self)
                                    }
                                }
                                #read
                            },
                            #list,
                            __db,
                        ).await?;
                    };
                }
                if let Some(scope) = &morph.scope {
                    return quote! {
                        let #map = #p::load_by_keys_scoped::<#ty, E>(
                            #list,
                            { let __s: fn(#p::Query<#ty>) -> #p::Query<#ty> = #scope; __s },
                            __db,
                        ).await?;
                    };
                }
                quote! {
                    let #map = match #p::database_of::<#ty, E>(__db) {
                        ::core::option::Option::Some(__routed) => {
                            #p::load_by_keys::<#ty, #p::Db>(#list, &__routed).await?
                        }
                        ::core::option::Option::None => #p::load_by_keys::<#ty, E>(#list, __db).await?,
                    };
                }
            })
            .collect();
        let attach = morph.targets.iter().zip(&maps).map(|(target, map)| {
            let variant = &target.variant;
            let ty = &target.ty;
            quote! {
                #key_enum::#variant(__id) => match #map.get(__id) {
                    ::core::option::Option::Some(__row) => {
                        #record_enum::#variant(::core::clone::Clone::clone(__row))
                    }
                    ::core::option::Option::None => {
                        return ::core::result::Result::Err(#p::Error::not_found(<#ty as #p::Model>::NAME));
                    }
                }
            }
        }).collect::<Vec<_>>();

        // One `MorphTarget` / `MorphVariant` per target model (D449); a model listed twice
        // answers once.
        let mut under_seen: ::std::vec::Vec<String> = ::std::vec::Vec::new();
        let mut under_items: ::std::vec::Vec<Tokens> = ::std::vec::Vec::new();
        for target in &morph.targets {
            let ty = &target.ty;
            let variant = &target.variant;
            let text = quote!(#ty).to_string();
            if under_seen.contains(&text) {
                continue;
            }
            under_seen.push(text);
            under_items.push(quote! {
                impl #p::MorphTarget<#ty> for #ident {}

                impl #p::MorphVariant<#ty> for #record_enum {
                    fn variant(&self) -> ::core::option::Option<&#ty> {
                        match self {
                            Self::#variant(__row) => ::core::option::Option::Some(__row),
                            #[allow(unreachable_patterns)]
                            _ => ::core::option::Option::None,
                        }
                    }
                }
            });
        }

        let optional_ident = format_ident!("{}_optional", ident.unraw());
        let attach_optional = morph
            .targets
            .iter()
            .zip(&maps)
            .map(|(target, map)| {
                let variant = &target.variant;
                quote! {
                    #key_enum::#variant(__id) => #map
                        .get(__id)
                        .map(|__row| #record_enum::#variant(::core::clone::Clone::clone(__row)))
                }
            })
            .collect::<Vec<_>>();

        let nullable = field.nullable;
        let value_ty = if nullable {
            quote!(::core::option::Option<#record_enum>)
        } else {
            quote!(#record_enum)
        };
        let collect_parent = if nullable {
            quote! {
                if let ::core::option::Option::Some(__morph) = &__parent.#ident {
                    match __morph { #(#collect,)* }
                }
            }
        } else {
            quote! { match &__parent.#ident { #(#collect,)* } }
        };
        let attach_parent = if nullable {
            quote! {
                match &__parent.#ident {
                    ::core::option::Option::Some(__morph) => match __morph { #(#attach_optional,)* },
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            }
        } else {
            quote! { match &__parent.#ident { #(#attach,)* } }
        };
        // The conditions on a NULL reference exist for an optional field only.
        let null_conds = nullable.then(|| {
            quote! {
                impl #p::OptionalMorph for #ident {}

                impl #ident {
                    /// Rows with no reference: kind and key are both NULL (Rails
                    /// `where(field: nil)`).
                    pub fn none(self) -> #p::Cond<#model> {
                        #p::morph_none::<Self>()
                    }

                    /// Rows that refer to a record: kind and key are both set.
                    pub fn some(self) -> #p::Cond<#model> {
                        #p::morph_some::<Self>()
                    }
                }
            }
        });
        let any_of = if nullable {
            quote! {
                /// Rows that refer to any of these records, or to none for a `None` (Rails
                /// `where(field: [a, nil])`).
                pub fn any_of<__I, __W, __V>(self, __values: __I) -> #p::Cond<#model>
                where
                    __I: ::core::iter::IntoIterator<Item = __V>,
                    __V: #p::MorphAssign<#key_enum, __W>,
                {
                    let __refs = __values
                        .into_iter()
                        .map(|__value| {
                            #p::MorphAssign::<#key_enum, __W>::into_morph(__value).map(|__key| match __key {
                                #(#eq_arms,)*
                            })
                        })
                        .collect();
                    #p::morph_any_opt::<Self>(__refs)
                }
            }
        } else {
            quote! {
                /// Rows that refer to any of these records (Rails `where(field: [a, b])`).
                pub fn any_of<__I>(self, __values: __I) -> #p::Cond<#model>
                where
                    __I: ::core::iter::IntoIterator,
                    __I::Item: ::core::convert::Into<#key_enum>,
                {
                    let __refs = __values
                        .into_iter()
                        .map(|__value| match ::core::convert::Into::<#key_enum>::into(__value) {
                            #(#eq_arms,)*
                        })
                        .collect();
                    #p::morph_any::<Self>(__refs)
                }
            }
        };
        let seeded_ident = format_ident!("{}_seeded", ident.unraw());
        let optional_items = if nullable {
            quote!()
        } else {
            quote! {
            /// The reference answered from a record in hand (Rails `inverse_of` on a polymorphic
            /// `has_many as:`): `Query::with_seeded(Comment::subject.seeded(record))` hands every
            /// row that record as its reference, with no statement (D1838).
            #[derive(Clone, Debug)]
            pub struct #seeded_ident(#record_enum);

            impl #ident {
                /// The reference of every row of a `related` read is `record`.
                #[must_use]
                pub const fn seeded(self, __record: #record_enum) -> #seeded_ident {
                    #seeded_ident(__record)
                }
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #seeded_ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #seeded_ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }

            impl #p::Load<#model> for #seeded_ident {
                type Value = #record_enum;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#record_enum>>> + ::core::marker::Send
                {
                    let __value = self.0.clone();
                    let __count = __parents.len();
                    async move { ::core::result::Result::Ok(::std::vec![__value; __count]) }
                }
            }

            /// The preload of the same reference that tolerates a target that is gone:
            /// the accessor answers `None` for it (D170).
            #[derive(Clone, Copy, Debug)]
            pub struct #optional_ident;

            impl #ident {
                /// Preload the reference, a missing target being `None` instead of
                /// `Error::NotFound`.
                #[must_use]
                pub const fn optional(self) -> #optional_ident {
                    #optional_ident
                }
            }

            impl #p::Preload<#model> for #optional_ident {
                type Spec = #optional_ident;
                fn into_load(self) -> #optional_ident {
                    self
                }
            }

            impl #p::EagerStep for #optional_ident {
                type Step<S: #p::ScopeOf> = S;
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #optional_ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #optional_ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }


            impl #p::Load<#model> for #optional_ident {
                type Value = ::core::option::Option<#record_enum>;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<::core::option::Option<#record_enum>>>> + ::core::marker::Send
                {
                    async move {
                        #(#declare)*
                        for __parent in __parents {
                            match &__parent.#ident {
                                #(#collect,)*
                            }
                        }
                        #(#fetch)*
                        let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                        for __parent in __parents {
                            __out.push(match &__parent.#ident {
                                #(#attach_optional,)*
                            });
                        }
                        ::core::result::Result::Ok(__out)
                    }
                }
            }


            }
        };

        let nested_items = {
            let n = morph.targets.len();
            let nested = format_ident!("{}Nested", key_enum);
            let loaded = format_ident!("{}Loaded", key_enum);
            let gens: Vec<Ident> = (0..n).map(|i| format_ident!("N{}", i)).collect();
            let tys: Vec<&Type> = morph.targets.iter().map(|t| &t.ty).collect();
            let variants: Vec<&Ident> = morph.targets.iter().map(|t| &t.variant).collect();
            let bounds: Vec<Tokens> = gens
                .iter()
                .zip(&tys)
                .map(|(g, ty)| quote!(#g: #p::LoadSet<#ty>))
                .collect();
            let outputs: Vec<Tokens> = gens
                .iter()
                .zip(&tys)
                .map(|(g, ty)| quote!(<#g as #p::LoadSet<#ty>>::Output))
                .collect();
            let loaded_variants = variants
                .iter()
                .zip(&outputs)
                .map(|(v, out)| quote!(#v(#out)));
            let units: Vec<Tokens> = (0..n).map(|_| quote!(())).collect();
            let unit_values: Vec<Tokens> = (0..n).map(|_| quote!(())).collect();
            let builders = (0..n).map(|i| {
                let ty = tys[i];
                let method = format_ident!(
                    "on_{}",
                    snake_case(&morph.targets[i].variant.to_string())
                );
                let ret_gens: Vec<Tokens> = (0..n)
                    .map(|j| {
                        let g = &gens[j];
                        if j == i {
                            quote!((<__P as #p::Preload<#ty>>::Spec, #g))
                        } else {
                            quote!(#g)
                        }
                    })
                    .collect();
                let fields: Vec<Tokens> = (0..n)
                    .map(|j| {
                        let idx = syn::Index::from(j);
                        if j == i {
                            quote!((#p::Preload::<#ty>::into_load(__spec), self.#idx))
                        } else {
                            quote!(self.#idx)
                        }
                    })
                    .collect();
                quote! {
                    /// Also load a relation of the rows that are this target (Rails
                    /// `preload(field: [{ rel: :nested }, ..])`).
                    #[must_use]
                    pub fn #method<__P: #p::Preload<#ty>>(self, __spec: __P) -> #nested<#(#ret_gens),*> {
                        #nested(#(#fields),*)
                    }
                }
            }).collect::<Vec<_>>();
            let marker_builders = (0..n).map(|i| {
                let ty = tys[i];
                let method = format_ident!(
                    "on_{}",
                    snake_case(&morph.targets[i].variant.to_string())
                );
                let ret_gens: Vec<Tokens> = (0..n)
                    .map(|j| {
                        if j == i {
                            quote!((<__P as #p::Preload<#ty>>::Spec, ()))
                        } else {
                            quote!(())
                        }
                    })
                    .collect();
                quote! {
                    /// Preload the reference and, under the rows that are this target, a
                    /// relation of theirs (Rails `preload(field: [{ rel: :nested }])`).
                    #[must_use]
                    pub fn #method<__P: #p::Preload<#ty>>(self, __spec: __P) -> #nested<#(#ret_gens),*> {
                        #nested::<#(#units),*>(#(#unit_values),*).#method(__spec)
                    }
                }
            }).collect::<Vec<_>>();
            let done_decls: Vec<Tokens> = (0..n).map(|i| {
                let ty = tys[i];
                let g = &gens[i];
                let map = &maps[i];
                let idx = syn::Index::from(i);
                let done = format_ident!("__done_{}", i);
                quote! {
                    let mut __ids = ::std::vec::Vec::new();
                    let mut __rows: ::std::vec::Vec<#ty> = ::std::vec::Vec::new();
                    for (__k, __v) in #map.iter() {
                        __ids.push(::core::clone::Clone::clone(__k));
                        __rows.push(::core::clone::Clone::clone(__v));
                    }
                    let __vals = <#g as #p::LoadSet<#ty>>::load(&self.#idx, &__rows, __db).await?;
                    let #done: ::std::collections::HashMap<_, _> = __ids
                        .into_iter()
                        .zip(__rows.into_iter().zip(__vals))
                        .map(|(__k, (__r, __v))| (__k, <#g as #p::LoadSet<#ty>>::wrap(__r, __v)))
                        .collect();
                }
            }).collect();
            let nested_attach = morph.targets.iter().enumerate().map(|(i, target)| {
                let variant = &target.variant;
                let done = format_ident!("__done_{}", i);
                let ty = &target.ty;
                (
                    quote! {
                        #key_enum::#variant(__id) => match #done.get(__id) {
                            ::core::option::Option::Some(__row) => {
                                #loaded::#variant(::core::clone::Clone::clone(__row))
                            }
                            ::core::option::Option::None => {
                                return ::core::result::Result::Err(#p::Error::not_found(<#ty as #p::Model>::NAME));
                            }
                        }
                    },
                    quote! {
                        #key_enum::#variant(__id) => #done
                            .get(__id)
                            .map(|__row| #loaded::#variant(::core::clone::Clone::clone(__row)))
                    },
                )
            }).collect::<Vec<_>>();
            let required_arms = nested_attach.iter().map(|(a, _)| a);
            let optional_arms = nested_attach.iter().map(|(_, b)| b);
            let nested_value = if nullable {
                quote!(::core::option::Option<#loaded<#(#gens),*>>)
            } else {
                quote!(#loaded<#(#gens),*>)
            };
            let nested_attach_parent = if nullable {
                quote! {
                    match &__parent.#ident {
                        ::core::option::Option::Some(__morph) => match __morph { #(#optional_arms,)* },
                        ::core::option::Option::None => ::core::option::Option::None,
                    }
                }
            } else {
                quote! { match &__parent.#ident { #(#required_arms,)* } }
            };
            let done_blocks: Vec<Tokens> = done_decls
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let _ = i;
                    quote! { #d }
                })
                .collect();
            // Each target's block shadows `__ids` / `__rows` / `__vals`; wrap in a scope that
            // yields only the map.
            let done_scoped: Vec<Tokens> = done_blocks
                .iter()
                .enumerate()
                .map(|(i, block)| {
                    let done = format_ident!("__done_{}", i);
                    quote! { let #done = { #block #done }; }
                })
                .collect();
            let ser_nested = quote! {
                impl<#(#gens),*> __ser_head for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }
            };
            let has = format_ident!("__has_{}", ident.unraw());
            let item = &nested_value;
            let nested_card = quote!(#p::One);
            quote! {
                /// The loaded form of the reference with relations of its targets loaded too.
                pub enum #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    #(#loaded_variants,)*
                }

                impl<#(#gens),*> ::core::clone::Clone for #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn clone(&self) -> Self {
                        match self {
                            #(Self::#variants(__v) => Self::#variants(::core::clone::Clone::clone(__v)),)*
                        }
                    }
                }

                impl<#(#gens),*> ::core::fmt::Debug for #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn fmt(&self, __f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        match self {
                            #(Self::#variants(__v) => __f.debug_tuple(stringify!(#variants)).field(__v).finish(),)*
                        }
                    }
                }

                /// The reference preloaded together with relations of its targets.
                #[derive(Clone)]
                pub struct #nested<#(#gens = ()),*>(#(pub #gens),*);

                impl<#(#gens),*> #nested<#(#gens),*> {
                    #(#builders)*
                }

                impl #ident {
                    #(#marker_builders)*
                }

                impl<#(#gens),*> #p::Preload<#model> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Spec = Self;
                    fn into_load(self) -> Self {
                        self
                    }
                }

                impl<#(#gens),*> #p::EagerStep for #nested<#(#gens),*> {
                    type Step<S: #p::ScopeOf> = S;
                }

                impl<__Mk, #(#gens),*> #p::MarkHead<#model, __Mk> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Out = Self;
                    fn mark_head(self, _mark: &__Mk) -> Self {
                        self
                    }
                }

                impl<__X: #p::Load<#model>, #(#gens),*> #p::AdoptHead<#model, __X> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Out = __X;
                    fn adopt(&self, added: __X) -> __X {
                        added
                    }
                }

                impl<#(#gens),*> #p::Load<#model> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Value = #nested_value;

                    fn load<E: #p::Executor>(
                        &self,
                        __parents: &[#model],
                        __db: &E,
                    ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#nested_value>>> + ::core::marker::Send
                    {
                        async move {
                            #(#declare)*
                            for __parent in __parents {
                                #collect_parent
                            }
                            #(#fetch)*
                            #(#done_scoped)*
                            let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                            for __parent in __parents {
                                __out.push(#nested_attach_parent);
                            }
                            ::core::result::Result::Ok(__out)
                        }
                    }
                }

                #ser_nested

                impl<#(#gens),*, T> #has<#p::Here> for (#nested<#(#gens),*>, T)
                where
                    #(#bounds,)*
                    T: #p::LoadSet<#model>,
                {
                    type Item = #item;
                    fn __get(
                        __values: &<Self as #p::LoadSet<#model>>::Values,
                    ) -> &<#nested_card as #p::Cardinality>::Wrap<Self::Item> {
                        &__values.0
                    }
                }
            }
        };

        quote! {
            #[derive(Clone, Copy, Debug)]
            pub struct #ident;

            #[doc(hidden)]
            pub trait #target_trait {
                const STORED: &'static str;
            }
            #(#target_impls)*
            #(#arity_checks)*

            #(#morph_to_impls)*

            #null_conds

            impl #p::Morph for #ident {
                type Model = #model;
                const TYPE_COLUMN: &'static str = #type_column;
                const ID_COLUMN: &'static str = #id_column;
                const ID_COLUMNS: &'static [&'static str] = &[#(#id_columns),*];
            }

            impl #ident {
                /// Rows that refer to exactly this record.
                pub fn eq(self, __value: impl ::core::convert::Into<#key_enum>) -> #p::Cond<#model> {
                    let (__stored, __id) = match ::core::convert::Into::<#key_enum>::into(__value) {
                        #(#eq_arms,)*
                    };
                    #p::morph_eq::<Self>(__stored, __id)
                }

                #any_of

                /// Rows that refer to a row of model `M` picked by a one-column select of its
                /// keys (Rails `where(field: Target.where(..))`).
                pub fn in_query<M, __Q, __I>(self, __query: __Q) -> #p::Cond<#model>
                where
                    M: #target_trait + #p::Keyed,
                    __Q: #p::ValuesOf<<M as #p::Keyed>::Key, __I>,
                {
                    #p::morph_in_query::<Self>(<M as #target_trait>::STORED, __query.into_values())
                }

                /// Rows that refer to a record of model `M`.
                pub fn is_a<M: #target_trait>(self) -> #p::Cond<#model> {
                    #p::morph_is::<Self>(<M as #target_trait>::STORED)
                }
            }

            impl #p::Preload<#model> for #ident {
                type Spec = #ident;
                fn into_load(self) -> #ident {
                    self
                }
            }

            #optional_items

            #nested_items

            impl #p::EagerStep for #ident {
                type Step<S: #p::ScopeOf> = S;
            }

            #(#under_items)*

            impl #ident {
                /// Also load a relation of the `T` records this reference points at
                /// (Rails `preload(field: [:a, :b])`): `under::<Target, _>(Target::relation)`,
                /// once per target model.
                #[must_use]
                pub fn under<__T, __P>(
                    self,
                    __preload: __P,
                ) -> #p::MorphWith<Self, (#p::Under<__T, __P::Spec>, ())>
                where
                    Self: #p::MorphTarget<__T>,
                    __T: #p::Model,
                    __P: #p::Preload<__T>,
                {
                    #p::MorphWith::__new(self).under(__preload)
                }
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }


            impl #p::Load<#model> for #ident {
                type Value = #value_ty;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#value_ty>>> + ::core::marker::Send
                {
                    async move {
                        #(#declare)*
                        for __parent in __parents {
                            #collect_parent
                        }
                        #(#fetch)*
                        let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                        for __parent in __parents {
                            __out.push(#attach_parent);
                        }
                        ::core::result::Result::Ok(__out)
                    }
                }
            }
        }
    }

    // -- delegated types (D235) ------------------------------------------------

    /// `#[delegated_type(role(A, B), over = field)]`: the class enum of a morph field and, per
    /// declaration, the types, class, name, scopes, predicates, accessors and builder.
    fn delegated_items(&self) -> Result<Tokens> {
        if self.delegated.is_empty() {
            return Ok(Tokens::new());
        }
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let mut enums = Vec::new();
        let mut methods = Vec::new();
        let mut infos = Vec::new();
        let mut done: Vec<&Ident> = Vec::new();
        for decl in self.delegated {
            let Some((field, morph)) = self.fields.iter().find_map(|f| match &f.kind {
                FieldKind::Morph(m) if f.ident == decl.over => Some((f, m)),
                _ => None,
            }) else {
                return Err(Error::new(
                    decl.over.span(),
                    format!(
                        "`#[delegated_type({})]` reads the `#[morph_to]` field `{}`, which this struct does not have",
                        decl.role, decl.over
                    ),
                ));
            };
            let key_enum = &morph.key_enum;
            let class = format_ident!("{}Class", key_enum);
            let built = format_ident!("{}Built", key_enum);
            let ident = &field.ident;
            let nullable = field.nullable;
            if !done.contains(&&decl.over) {
                done.push(&decl.over);
                let variants: Vec<&Ident> = morph.targets.iter().map(|t| &t.variant).collect();
                let stored: Vec<&String> = morph.targets.iter().map(|t| &t.stored).collect();
                let singular: Vec<String> = morph
                    .targets
                    .iter()
                    .map(|t| snake_case(&t.stored.replace("::", "")))
                    .collect();
                let predicates = variants.iter().zip(&singular).map(|(v, one)| {
                    let name = format_ident!("is_{}", one);
                    quote! {
                        /// Whether this is the class (Rails `entryable_name.message?`).
                        #[must_use]
                        pub const fn #name(self) -> bool {
                            matches!(self, #class::#v)
                        }
                    }
                });
                let built_variants = morph.targets.iter().map(|t| {
                    let v = &t.variant;
                    let ty = &t.ty;
                    quote! { #v(<#ty as #p::Blank>::Shape) }
                });
                let built_arms = variants
                    .iter()
                    .map(|v| quote! { #built::#v(_) => #class::#v });
                let blank_arms = morph.targets.iter().map(|t| {
                    let v = &t.variant;
                    let ty = &t.ty;
                    quote! { #class::#v => #built::#v(<#ty as #p::Blank>::blank()) }
                });
                enums.push(quote! {
                    /// The delegate classes of a polymorphic reference: Rails' `entryable_class`,
                    /// as a closed set (D235).
                    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
                    #vis enum #class {
                        #(#variants,)*
                    }

                    impl #class {
                        /// Every class, in declaration order.
                        pub const ALL: &'static [#class] = &[#(#class::#variants,)*];

                        /// The class name as the type column stores it (Rails `class.name`).
                        #[must_use]
                        pub const fn name(self) -> &'static str {
                            match self { #(#class::#variants => #stored,)* }
                        }

                        /// The singular model name (Rails `model_name.singular`).
                        #[must_use]
                        pub const fn singular(self) -> &'static str {
                            match self { #(#class::#variants => #singular,)* }
                        }

                        /// The class a type column holds, or `None` for a name outside the set.
                        #[must_use]
                        pub fn from_stored(stored: &str) -> ::core::option::Option<#class> {
                            match stored {
                                #(#stored => ::core::option::Option::Some(#class::#variants),)*
                                _ => ::core::option::Option::None,
                            }
                        }

                        #(#predicates)*

                        /// Build the delegate of this class: its create shape with nothing set.
                        #[must_use]
                        pub fn build(self) -> #built {
                            match self { #(#blank_arms,)* }
                        }
                    }

                    /// A delegate built for a class (Rails `build_entryable`): its empty create shape.
                    #vis enum #built {
                        #(#built_variants,)*
                    }

                    impl #built {
                        /// The class this delegate was built as.
                        #[must_use]
                        pub fn class(&self) -> #class {
                            match self { #(#built_arms,)* }
                        }
                    }
                });
            }
            let role = &decl.role;
            let types_fn = format_ident!("{}_types", role);
            let class_fn = format_ident!("{}_class", role);
            let name_fn = format_ident!("{}_name", role);
            let build_fn = format_ident!("build_{}", role);
            let mut type_variants = Vec::new();
            for path in &decl.types {
                let Some(last) = path.segments.last() else {
                    return Err(Error::new(path.span(), "expected a delegate model"));
                };
                let Some(target) = morph.targets.iter().find(|t| t.variant == last.ident) else {
                    return Err(Error::new(
                        path.span(),
                        format!(
                            "`{}` is not a target of `#[morph_to]` on `{}`: a delegated type reads a closed set the morph field declares",
                            last.ident, decl.over
                        ),
                    ));
                };
                type_variants.push(target);
            }
            let variants: Vec<&Ident> = type_variants.iter().map(|t| &t.variant).collect();
            let class_arms: Vec<Tokens> = morph
                .targets
                .iter()
                .map(|t| {
                    let v = &t.variant;
                    quote! { #key_enum::#v(_) => #class::#v }
                })
                .collect();
            let (class_body, class_ty) = if nullable {
                (
                    quote! {
                        match &self.#ident {
                            ::core::option::Option::Some(__key) => {
                                ::core::option::Option::Some(match __key { #(#class_arms,)* })
                            }
                            ::core::option::Option::None => ::core::option::Option::None,
                        }
                    },
                    quote!(::core::option::Option<#class>),
                )
            } else {
                (
                    quote! { match &self.#ident { #(#class_arms,)* } },
                    quote!(#class),
                )
            };
            let key_of = if nullable {
                quote!(self.#ident.as_ref())
            } else {
                quote!(::core::option::Option::Some(&self.#ident))
            };
            let mut per_type = Vec::new();
            for target in &type_variants {
                let v = &target.variant;
                let ty = &target.ty;
                let one = snake_case(&target.stored.replace("::", ""));
                let many = pluralize(&one);
                let scope = format_ident!("{}", many);
                let predicate = format_ident!("is_{}", one);
                let id_fn = format_ident!("{}_id", one);
                let load_fn = format_ident!("{}", one);
                per_type.push(quote! {
                    /// The rows whose delegate is of this class (Rails scope `Entry.messages`).
                    #[must_use]
                    pub fn #scope() -> #p::Query<#model> {
                        <#model as #p::Model>::filter(Self::#ident.is_a::<#ty>())
                    }

                    /// Whether the delegate is of this class (Rails `message?`).
                    #[must_use]
                    pub fn #predicate(&self) -> bool {
                        matches!(#key_of, ::core::option::Option::Some(#key_enum::#v(_)))
                    }

                    /// The delegate's key when it is of this class, else `None` (Rails `message_id`).
                    #[must_use]
                    pub fn #id_fn(&self) -> ::core::option::Option<<#ty as #p::Keyed>::Key> {
                        match #key_of {
                            ::core::option::Option::Some(#key_enum::#v(__id)) => {
                                ::core::option::Option::Some(::core::clone::Clone::clone(__id))
                            }
                            _ => ::core::option::Option::None,
                        }
                    }

                    /// Load the delegate when it is of this class, else `None` (Rails `message`).
                    /// Explicit: it sends one statement.
                    pub async fn #load_fn<__E: #p::Executor>(
                        &self,
                        __db: &__E,
                    ) -> #p::Result<::core::option::Option<#ty>> {
                        match #key_of {
                            ::core::option::Option::Some(#key_enum::#v(__id)) => {
                                <#ty as #p::Keyed>::find(::core::clone::Clone::clone(__id), __db)
                                    .await
                                    .map(::core::option::Option::Some)
                            }
                            _ => ::core::result::Result::Ok(::core::option::Option::None),
                        }
                    }
                });
            }
            let names: Vec<String> = type_variants.iter().map(|t| t.stored.clone()).collect();
            let role_text = role.to_string();
            methods.push(quote! {
                /// The typed set of delegate classes (Rails `entryable_types`).
                #[must_use]
                pub const fn #types_fn() -> &'static [#class] {
                    &[#(#class::#variants,)*]
                }

                /// The class of the delegate (Rails `entryable_class`): any class the
                /// column holds, not only this declaration's types.
                #[must_use]
                pub fn #class_fn(&self) -> #class_ty {
                    #class_body
                }

                /// The class as a name (Rails `entryable_name`): `singular()` is the name
                /// and `is_message()` the inquirer.
                #[must_use]
                pub fn #name_fn(&self) -> #class_ty {
                    self.#class_fn()
                }

                /// Build a delegate of a class (Rails `build_entryable`).
                #[must_use]
                pub fn #build_fn(class: #class) -> #built {
                    class.build()
                }

                #(#per_type)*
            });
            infos.push(quote! {
                #krate::DelegatedInfo {
                    role: #role_text,
                    types: &[#(#names),*],
                    foreign_type: <#module::#ident as #p::Morph>::TYPE_COLUMN,
                    foreign_key: <#module::#ident as #p::Morph>::ID_COLUMN,
                }
            });
        }
        Ok(quote! {
            #(#enums)*

            #[allow(non_upper_case_globals)]
            impl #model {
                /// The `#[delegated_type]` declarations of this model.
                pub const DELEGATED: &'static [#krate::DelegatedInfo] = &[#(#infos),*];

                #(#methods)*
            }
        })
    }

    // -- Post::title constants ---------------------------------------------

    fn consts(&self) -> Tokens {
        let model = self.model;
        let module = &self.module;
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let new_shape = &self.new_shape;
        let names = self
            .fields
            .iter()
            .map(|f| &f.ident)
            .chain(self.transients.iter().map(|f| &f.ident))
            .chain(self.relations.iter().map(|r| &r.name));
        let transient_names: Vec<String> = self
            .transients
            .iter()
            .map(|f| f.ident.unraw().to_string())
            .collect();
        let attribute_names = (!transient_names.is_empty()).then(|| {
            quote! {
                /// The column names, then the attributes no column backs (`#[transient]`): Rails
                /// `attribute_names`.
                #[must_use]
                pub fn attribute_names() -> ::std::vec::Vec<&'static str> {
                    let mut names: ::std::vec::Vec<&'static str> =
                        <#model as #p::Model>::COLUMNS.iter().map(|c| c.name).collect();
                    names.extend_from_slice(&[#(#transient_names),*]);
                    names
                }

                /// Rails `attribute_types`: every attribute (the columns, then the `#[transient]` ones) with its
                /// logical type; a transient is typed by its own declaration, text here.
                #[must_use]
                pub fn attribute_types() -> ::std::vec::Vec<(&'static str, #p::LogicalType)> {
                    let mut types: ::std::vec::Vec<(&'static str, #p::LogicalType)> =
                        <#model as #p::Model>::COLUMNS.iter().map(|c| (c.name, c.logical)).collect();
                    for name in [#(#transient_names),*] {
                        types.push((name, #p::LogicalType::Text));
                    }
                    types
                }

                /// Rails `attribute_defaults`: every attribute with the value a new record starts with (NULL for
                /// one nothing initializes).
                #[must_use]
                pub fn attribute_defaults() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::attribute_types()
                        .into_iter()
                        .map(|(name, logical)| {
                            let initial = Self::column_defaults()
                                .into_iter()
                                .find(|(n, _)| *n == name)
                                .map(|(_, bind)| bind);
                            (name, initial.unwrap_or(#p::Bind::Null(logical)))
                        })
                        .collect()
                }
            }
        });
        let mut taken: ::std::collections::HashSet<String> = self
            .fields
            .iter()
            .map(|f| &f.ident)
            .chain(self.transients.iter().map(|f| &f.ident))
            .chain(self.relations.iter().map(|r| &r.name))
            .map(|i| i.unraw().to_string())
            .collect();
        let mut consts: Vec<Tokens> = names
            .map(|name| quote! { pub const #name: #module::#name = #module::#name; })
            .collect();
        // `alias_attribute :heading, :title` (D1897): a second const of the same column, so a
        // condition, an order, a select or a group by the alias is the column.
        for (alias, target) in &self.aliases {
            let Some(field) = self.fields.iter().find(|f| f.column == *target) else {
                continue;
            };
            if taken.contains(alias) {
                continue;
            }
            taken.insert(alias.clone());
            let own = &field.ident;
            let alias = format_ident!("{}", alias);
            consts.push(quote! { pub const #alias: #module::#own = #module::#own; });
        }
        // A `has_many` on the parent that names no `foreign_key` looks for `<parent>_id` on this
        // model (Rails' `User.has_many :documents` reads `documents.user_id`). When this model's
        // own `belongs_to(owner: User)` keeps the key under another name (`owner_id`), that
        // conventional name is an alias of the same column, so the link resolves without a
        // `foreign_key = owner_id` on the parent. Never over a name this model already has.
        for relation in self
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::BelongsTo && r.foreign_key_rest.is_empty())
        {
            let Type::Path(target) = &relation.target else {
                continue;
            };
            let Some(last) = target.path.segments.last() else {
                continue;
            };
            let alias = format!("{}_id", snake_case(&last.ident.to_string()));
            // Two `belongs_to` of the same parent are ambiguous: the parent must name its key.
            let same = self
                .relations
                .iter()
                .filter(|r| r.kind == RelationKind::BelongsTo && r.target == relation.target)
                .count();
            if same > 1 {
                continue;
            }
            let own = relation
                .foreign_key
                .clone()
                .unwrap_or_else(|| format_ident!("{}_id", relation.name));
            if own.unraw() == alias
                || taken.contains(&alias)
                || !self.fields.iter().any(|f| f.ident == own)
            {
                continue;
            }
            taken.insert(alias.clone());
            let alias = format_ident!("{}", alias);
            consts.push(quote! { pub const #alias: #module::#own = #module::#own; });
        }
        let stored_attrs = self
            .fields
            .iter()
            .filter(|f| !f.stored.is_empty() || f.stored_from.is_some())
            .map(|f| {
                let name = f.ident.to_string();
                let keys = &f.stored;
                match &f.stored_from {
                    None => quote! { (#name, &[#(#keys),*] as &'static [&'static str]) },
                    // A model that extends another's store: the parent's keys first, then its own.
                    Some(parent) => quote! {{
                        static KEYS: ::std::sync::OnceLock<::std::vec::Vec<&'static str>> = ::std::sync::OnceLock::new();
                        let all = KEYS.get_or_init(|| {
                            let mut all: ::std::vec::Vec<&'static str> = <#parent>::stored_attributes()
                                .into_iter()
                                .find(|(column, _)| *column == #name)
                                .map(|(_, parent_keys)| parent_keys.to_vec())
                                .unwrap_or_default();
                            all.extend([#(#keys),*]);
                            all
                        });
                        (#name, all.as_slice())
                    }},
                }
            });
        let store_checks = self
            .fields
            .iter()
            .filter(|f| !f.stored.is_empty())
            .map(|f| {
                let ty = &f.ty;
                quote! { needs_store::<#ty>(); }
            })
            .collect::<Vec<_>>();
        let relation_infos = self.relations.iter().map(|r| {
            let name = &r.name;
            quote! { #krate::RelationInfo::describe(Self::#name) }
        });
        let state = self
            .required()
            .iter()
            .map(|_| quote!(#p::Unset))
            .collect::<Vec<_>>();
        let set_state = self
            .required()
            .iter()
            .map(|_| quote!(#p::Set))
            .collect::<Vec<_>>();
        let init = self.callbacks.then(|| {
            quote! {
                if let ::core::option::Option::Some(chain) = <#model as #p::Model>::__chain() {
                    chain.__initialized(::core::option::Option::None);
                }
            }
        });
        let initial_tokens: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let column = &f.column;
                if let Some(path) = &f.initial {
                    return Some(quote! { (#column, #p::SqlType::to_bind(&#path())) });
                }
                // A new record starts at version 0 (Rails `column_defaults["lock_version"]`).
                if f.lock_version {
                    let wide = f.ty.to_token_stream().to_string().contains("i64");
                    return Some(if wide {
                        quote! { (#column, #p::Bind::I64(0)) }
                    } else {
                        quote! { (#column, #p::Bind::I32(0)) }
                    });
                }
                if !f.secure_initialize {
                    return None;
                }
                let length = f.secure_token?;
                Some(quote! { (#column, #p::SqlType::to_bind(&#p::secure_token::<#length>())) })
            })
            .collect();
        let transient_initial: Vec<Tokens> = self
            .transients
            .iter()
            .filter_map(|f| {
                let path = f.initial.as_ref()?;
                let column = format!("~{}", f.ident.unraw());
                Some(quote! { (#column, #p::SqlType::to_bind(&#path())) })
            })
            .collect();
        let initial_tokens: Vec<Tokens> = initial_tokens
            .into_iter()
            .chain(transient_initial)
            .collect();
        let create = self.writable.then(|| {
            quote! {
                /// What `new()` holds already (`#[column(initial = f)]`): the attribute defaults, each
                /// function called again (Rails `column_defaults` with its procs).
                pub fn column_defaults() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    ::std::vec![#(#initial_tokens),*]
                }

                /// A new record that starts from another record's attributes (Rails `dup` /
                /// `clone` of a stored record): every column but the key, the managed
                /// timestamps and the lock version (D741: a copy starts at the default) is copied, so the draft holds what the record holds and is dirty
                /// in each column that differs from a fresh `new()`.
                #[must_use]
                pub fn new_from(record: &#model) -> #new_shape<(#(#set_state,)*)> {
                    #init
                    // Start from what `new()` holds, so a column the copy leaves out (the lock
                    // version) keeps its default instead of going missing.
                    let mut values: ::std::vec::Vec<(&'static str, #p::Bind)> = Self::column_defaults();
                    for (info, bind) in <#model as #p::Model>::COLUMNS
                        .iter()
                        .zip(<#model as #p::Model>::__binds(record))
                    {
                        if info.primary_key
                            || info.generated
                            || <#model as #p::Model>::CREATED_AT.contains(&info.name)
                            || <#model as #p::Model>::UPDATED_AT.contains(&info.name)
                            || <#model as #p::Model>::LOCK_VERSION == ::core::option::Option::Some(info.name)
                        {
                            continue;
                        }
                        match values.iter_mut().find(|(name, _)| *name == info.name) {
                            ::core::option::Option::Some(slot) => slot.1 = bind,
                            ::core::option::Option::None => values.push((info.name, bind)),
                        }
                    }
                    #new_shape { values, state: ::core::marker::PhantomData }
                }

                /// The create shape with nothing set.
                pub fn new() -> #new_shape<(#(#state,)*)> {
                    #init
                    #new_shape { values: ::std::vec![#(#initial_tokens),*], state: ::core::marker::PhantomData }
                }

                /// A bulk insert of finished create shapes: `.run(tx)` sends them in
                /// as few statements as possible and returns the number inserted.
                pub fn insert_many<R>(rows: R) -> #p::InsertMany<#model>
                where
                    R: ::core::iter::IntoIterator,
                    R::Item: #p::NewRow<#model>,
                {
                    #p::InsertMany::new(rows)
                }

                /// Insert one row, or on a unique-key conflict do something else:
                /// `.on_conflict(cols)` then `.update_all()`, `.update(cols)`, `.set(..)`
                /// or `.ignore()`, then `.run(db)` / `.returning(db)`.
                pub fn upsert<N>(row: N) -> #p::Upsert<#model, #p::Single>
                where
                    N: #p::NewRow<#model>,
                {
                    #p::Upsert::__new([row])
                }

                /// `upsert` for many rows, in a transaction.
                pub fn upsert_many<R>(rows: R) -> #p::Upsert<#model, #p::Bulk>
                where
                    R: ::core::iter::IntoIterator,
                    R::Item: #p::NewRow<#model>,
                {
                    #p::Upsert::__new(rows)
                }
            }
        });
        let module = &self.module;
        let normalize_fns: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let path = f.normalize.as_ref()?;
                let ident = f.ident.unraw();
                let name = format_ident!("normalize_{}", ident);
                let ty = &f.ty;
                let doc = format!(
                    "`{ident}` as `#[column(normalize = ..)]` writes it (Rails `normalizes`): the value a finder compares with."
                );
                let (out, body) = if f.nullable {
                    (quote!(::core::option::Option<#ty>), quote!(#path(value.into())))
                } else {
                    (quote!(#ty), quote!(#path(value.into())))
                };
                if f.normalize_nil {
                    return Some(quote! {
                        #[doc = #doc]
                        #[must_use]
                        pub fn #name(value: impl ::core::convert::Into<::core::option::Option<#ty>>) -> #out {
                            #body
                        }
                    });
                }
                Some(quote! {
                    #[doc = #doc]
                    #[must_use]
                    pub fn #name(value: impl ::core::convert::Into<#ty>) -> #out {
                        #body
                    }
                })
            })
            .collect();
        let mut tokens: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let length = f.secure_token?;
                let ident = &f.ident;
                Some(quote! {
                    impl #p::SecureToken for #module::#ident {
                        const LENGTH: usize = #length;
                    }
                })
            })
            .collect();
        tokens.extend(self.fields.iter().filter_map(|f| {
            let cost = f.secure_password?;
            let ident = &f.ident;
            let attribute = ident.unraw().to_string();
            let attribute = attribute.strip_suffix("_digest").unwrap_or(&attribute);
            let name = format!("{attribute}_reset");
            let reset = f.secure_reset_expires.map(|secs| {
                quote! {
                    impl #p::ResetsPassword for #module::#ident {
                        const RESET_NAME: &'static str = #name;
                        const RESET_EXPIRES_IN: u64 = #secs;
                    }
                }
            });
            Some(quote! {
                impl #p::SecurePassword for #module::#ident {
                    const COST: u32 = #cost;
                }
                #reset
            })
        }));
        let normalize_cmp: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let path = f.normalize.as_ref()?;
                let ident = &f.ident;
                let ty = &f.ty;
                let value_call = if f.normalize_nil {
                    quote!(#path(::core::option::Option::Some(value.into())))
                } else {
                    quote!(#path(value.into()))
                };
                let item_call = |arg: Tokens| {
                    if f.normalize_nil {
                        quote!(#path(::core::option::Option::Some(#arg)))
                    } else {
                        quote!(#path(#arg))
                    }
                };
                // `Some(v)` is a value to compare with; `None` (a blank value normalized away) is NULL.
                let (norm, one_eq, one_ne) = if f.nullable {
                    (
                        value_call.clone(),
                        quote! {
                            match __n {
                                ::core::option::Option::Some(__v) => #p::Compare::eq(self, __v),
                                ::core::option::Option::None => #p::Compare::is_null(self),
                            }
                        },
                        quote! {
                            match __n {
                                ::core::option::Option::Some(__v) => #p::Compare::ne(self, __v),
                                ::core::option::Option::None => #p::Compare::is_not_null(self),
                            }
                        },
                    )
                } else {
                    (
                        value_call.clone(),
                        quote!(#p::Compare::eq(self, __n)),
                        quote!(#p::Compare::ne(self, __n)),
                    )
                };
                let many_item = item_call(quote!(::core::convert::Into::<#ty>::into(__v)));
                let many = if f.nullable {
                    quote! {
                        let mut __list = ::std::vec::Vec::new();
                        let mut __blank = false;
                        for __v in values {
                            match #many_item {
                                ::core::option::Option::Some(__n) => __list.push(__n),
                                ::core::option::Option::None => __blank = true,
                            }
                        }
                    }
                } else {
                    quote! {
                        let __list: ::std::vec::Vec<#ty> = values
                            .into_iter()
                            .map(|__v| #many_item)
                            .collect();
                        let __blank = false;
                    }
                };
                let bound = if f.nullable {
                    quote! {
                        let ::core::option::Option::Some(__n) = #value_call else {
                            return #p::Cond::any_of(::core::iter::empty());
                        };
                    }
                } else {
                    quote! { let __n = #value_call; }
                };
                let like = if type_text(ty) == "String" {
                    quote! {
                        /// `self LIKE pattern` through the column's normalizer.
                        #[must_use]
                        pub fn like(self, pattern: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let value = pattern;
                            #bound
                            #p::Text::like(self, __n)
                        }

                        /// `self NOT LIKE pattern` through the column's normalizer.
                        #[must_use]
                        pub fn not_like(self, pattern: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let value = pattern;
                            #bound
                            #p::Text::not_like(self, __n)
                        }
                    }
                } else {
                    quote! {}
                };
                Some(quote! {
                    impl #module::#ident {
                        /// `where(col: value)` through `#[column(normalize = ..)]` (Rails normalizes
                        /// the value of a finder): a blank value that normalizes to nothing is `IS NULL`.
                        #[must_use]
                        pub fn eq(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __n = #norm;
                            #one_eq
                        }

                        /// `where.not(col: value)` through the column's normalizer.
                        #[must_use]
                        pub fn ne(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __n = #norm;
                            #one_ne
                        }

                        /// `not_in_list` through the column's normalizer.
                        #[must_use]
                        pub fn not_in_list<I, V>(self, values: I) -> #p::Cond<<Self as #p::IntoExpr>::Scope>
                        where
                            I: ::core::iter::IntoIterator<Item = V>,
                            V: ::core::convert::Into<#ty>,
                        {
                            #many
                            let __out = #p::Compare::not_in_list(self, __list);
                            if __blank {
                                #p::Cond::all_of([__out, #p::Compare::is_not_null(self)])
                            } else {
                                __out
                            }
                        }

                        /// `self > value` through the column's normalizer; a value that
                        /// normalizes to nothing compares with NULL, which matches no row.
                        #[must_use]
                        pub fn gt(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::gt(self, __n)
                        }

                        /// `self >= value` through the column's normalizer.
                        #[must_use]
                        pub fn ge(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::ge(self, __n)
                        }

                        /// `self < value` through the column's normalizer.
                        #[must_use]
                        pub fn lt(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::lt(self, __n)
                        }

                        /// `self <= value` through the column's normalizer.
                        #[must_use]
                        pub fn le(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::le(self, __n)
                        }

                        /// `low <= self <= high` through the column's normalizer.
                        #[must_use]
                        pub fn between(
                            self,
                            low: impl ::core::convert::Into<#ty>,
                            high: impl ::core::convert::Into<#ty>,
                        ) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __lo = {
                                let value = low;
                                #bound
                                __n
                            };
                            let __hi = {
                                let value = high;
                                #bound
                                __n
                            };
                            #p::Compare::between(self, __lo, __hi)
                        }
                        #like

                        /// `where(col: [values])` through the column's normalizer; a value that
                        /// normalizes to nothing adds `OR col IS NULL`.
                        #[must_use]
                        pub fn in_list<I, V>(self, values: I) -> #p::Cond<<Self as #p::IntoExpr>::Scope>
                        where
                            I: ::core::iter::IntoIterator<Item = V>,
                            V: ::core::convert::Into<#ty>,
                        {
                            #many
                            let __in = #p::Compare::in_list(self, __list);
                            if __blank {
                                #p::Cond::any_of([__in, #p::Compare::is_null(self)])
                            } else {
                                __in
                            }
                        }
                    }
                })
            })
            .collect();
        let blank = self.writable.then(|| {
            quote! {
                impl #p::Blank for #model {
                    type Shape = #new_shape<(#(#state,)*)>;
                    fn blank() -> Self::Shape {
                        #model::new()
                    }
                }
                impl #p::Instantiable for #model {
                    type Shape = #new_shape<(#(#state,)*)>;
                    fn instantiate() -> Self::Shape {
                        #model::new()
                    }
                }
            }
        });
        let normalize_impl = (!normalize_fns.is_empty())
            .then(|| quote! { impl #model { #(#normalize_fns)* } #(#normalize_cmp)* });
        // `strict_loading_by_default` with `strict_loading_mode = "n_plus_one_only"` (D2114): a plain
        // record lazy-loads, and the rows a `has_many` reads come back strict (`NPlusOneRecord`).
        // The inherent methods shadow `Record`'s, so the mode applies to `row.related(..)` of the model.
        let n_plus_one_impl = self.n_plus_one.then(|| {
            quote! {
                impl #model {
                    /// The mode's `related`: reads any association; a collection comes back strict.
                    pub fn related<R>(&self, relation: R) -> <R::Card as #krate::__private::Cardinality>::RowsInN<R>
                    where
                        R: #krate::__private::Relation<Source = #model>,
                    {
                        #krate::__private::NPlusOneRecord(self).related(relation)
                    }

                    /// Rails `strict_loading?`: a row of this model is strict-loading (`n_plus_one_only`).
                    #[must_use]
                    pub const fn is_strict_loading(&self) -> bool {
                        true
                    }

                    /// Rails `strict_loading_all?`: the mode of this model is `n_plus_one_only`.
                    #[must_use]
                    pub const fn is_strict_loading_all(&self) -> bool {
                        false
                    }

                    /// Rails `strict_loading_n_plus_one_only?`.
                    #[must_use]
                    pub const fn is_strict_loading_n_plus_one_only(&self) -> bool {
                        true
                    }
                }
            }
        });
        quote! {
            #normalize_impl
            #n_plus_one_impl
            #(#tokens)*

            #[allow(non_upper_case_globals, clippy::new_ret_no_self)]
            impl #model {
                #(#consts)*

                #attribute_names

                /// Every relation declared on this model, described (Rails'
                /// `reflect_on_all_associations`), in declaration order.
                pub fn relation_infos() -> ::std::vec::Vec<#krate::RelationInfo> {
                    ::std::vec![#(#relation_infos),*]
                }

                /// The keys of every store column, by column field in declaration order (Rails
                /// `stored_attributes`): the keys named in `#[column(stored(..))]`.
                pub fn stored_attributes() -> ::std::vec::Vec<(&'static str, &'static [&'static str])> {
                    // Rails raises `ConfigurationError` for `store_accessor` on a column that is neither
                    // serialized nor a structured type: here the column's type must be a store document.
                    fn needs_store<T: #krate::serialized::Stored>() {}
                    #(#store_checks)*
                    ::std::vec![#(#stored_attrs),*]
                }

                #create
            }

            #blank
        }
    }

    // -- NewPost<State> ------------------------------------------------------

    fn new_shape(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let new_shape = &self.new_shape;
        let required = self.required();
        let slots: Vec<Ident> = (0..required.len())
            .map(|i| format_ident!("S{}", i))
            .collect();
        let mut impls = Vec::new();

        for (position, field) in required.iter().enumerate() {
            let ident = &field.ident;
            let ty = &field.ty;
            let others: Vec<&Ident> = slots
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != position)
                .map(|(_, s)| s)
                .collect();
            let before = slots.iter().enumerate().map(|(i, slot)| {
                if i == position {
                    quote!(#p::Unset)
                } else {
                    quote!(#slot)
                }
            });
            let after: Vec<Tokens> = slots
                .iter()
                .enumerate()
                .map(|(i, slot)| {
                    if i == position {
                        quote!(#p::Set)
                    } else {
                        quote!(#slot)
                    }
                })
                .collect();
            let push = match &field.kind {
                FieldKind::Plain => {
                    let column = &field.column;
                    // `belongs_to(recipe: Recipe)` also reads as `.recipe(parent)` on the
                    // create shape, as the relation's name suggests (the setter is `recipe_id`).
                    let alias = self.relations.iter().find_map(|r| {
                        let own = r
                            .foreign_key
                            .clone()
                            .unwrap_or_else(|| format_ident!("{}_id", r.name));
                        let taken = self.fields.iter().any(|f| f.ident == r.name);
                        (r.kind == RelationKind::BelongsTo
                            && r.foreign_key_rest.is_empty()
                            && own == *ident
                            && !taken)
                            .then(|| r.name.clone())
                    });
                    let alias = alias.map(|name| {
                        quote! {
                            #[doc(hidden)]
                            pub fn #name(
                                mut self,
                                value: impl #p::Value<#module::#ident, #ty>,
                            ) -> #new_shape<(#(#after,)*)> {
                                self.values.push((
                                    #column,
                                    #p::Value::<#module::#ident, #ty>::into_bind(value),
                                ));
                                #new_shape { values: self.values, state: ::core::marker::PhantomData }
                            }
                        }
                    });
                    // `alias_attribute :heading, :title`: the same setter under the alias name.
                    let attr_aliases: Vec<Tokens> = self
                        .aliases
                        .iter()
                        .filter(|(_, target)| target == &field.column)
                        .map(|(name, _)| {
                            let name = format_ident!("{}", name);
                            quote! {
                                pub fn #name(
                                    mut self,
                                    value: impl #p::Value<#module::#ident, #ty>,
                                ) -> #new_shape<(#(#after,)*)> {
                                    self.values.push((
                                        #column,
                                        #p::Value::<#module::#ident, #ty>::into_bind(value),
                                    ));
                                    #new_shape { values: self.values, state: ::core::marker::PhantomData }
                                }
                            }
                        })
                        .collect();
                    quote! {
                        pub fn #ident(
                            mut self,
                            value: impl #p::Value<#module::#ident, #ty>,
                        ) -> #new_shape<(#(#after,)*)> {
                            self.values.push((
                                #column,
                                #p::Value::<#module::#ident, #ty>::into_bind(value),
                            ));
                            #new_shape { values: self.values, state: ::core::marker::PhantomData }
                        }
                        #alias
                        #(#attr_aliases)*
                    }
                }
                FieldKind::Morph(morph) => {
                    let key_enum = &morph.key_enum;
                    let id_columns = morph.key_columns(&field.column);
                    let mask = morph.shared_mask();
                    let split = morph_split(&p, &id_columns, &mask);
                    let type_column = morph.columns(&field.column).0;
                    let arms = morph.targets.iter().map(|target| {
                        let variant = &target.variant;
                        let stored = &target.stored;
                        let bind = morph.bind_of(&p, &quote!(id));
                        quote! { #key_enum::#variant(id) => (#stored, #bind) }
                    });
                    quote! {
                        pub fn #ident(
                            mut self,
                            value: impl ::core::convert::Into<#key_enum>,
                        ) -> #new_shape<(#(#after,)*)> {
                            let (stored, id) = match ::core::convert::Into::<#key_enum>::into(value) {
                                #(#arms,)*
                            };
                            self.values.push((
                                #type_column,
                                #p::Bind::Text(::std::string::String::from(stored)),
                            ));
                            self.values.extend(#split);
                            #new_shape { values: self.values, state: ::core::marker::PhantomData }
                        }
                    }
                }
            };
            impls.push(quote! {
                impl<#(#others,)*> #new_shape<(#(#before,)*)> {
                    #push
                }
            });
            // A required column that is already set (a `new_from` copy, or a second call) takes a
            // new value: Rails' `dup` then `title = ..`. The earlier value is replaced.
            if matches!(field.kind, FieldKind::Plain) {
                let column = &field.column;
                let already: Vec<Tokens> = slots
                    .iter()
                    .enumerate()
                    .map(|(i, slot)| {
                        if i == position {
                            quote!(#p::Set)
                        } else {
                            quote!(#slot)
                        }
                    })
                    .collect();
                impls.push(quote! {
                    impl<#(#others,)*> #new_shape<(#(#already,)*)> {
                        pub fn #ident(
                            mut self,
                            value: impl #p::Value<#module::#ident, #ty>,
                        ) -> #new_shape<(#(#already,)*)> {
                            self.values.retain(|(name, _)| *name != #column);
                            self.values.push((
                                #column,
                                #p::Value::<#module::#ident, #ty>::into_bind(value),
                            ));
                            #new_shape { values: self.values, state: ::core::marker::PhantomData }
                        }
                    }
                });
            }
        }

        let mut optional = Vec::new();
        for field in self.fields.iter().filter(|f| !f.required() && !f.generated) {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            if let FieldKind::Morph(morph) = &field.kind {
                // An optional `#[morph_to]`: the key enum, a model key, `Some(..)` or `None`.
                let key_enum = &morph.key_enum;
                let first = &morph.targets[0].ty;
                let null_logical = morph.logical(&p, first);
                let id_columns = morph.key_columns(&field.column);
                let mask = morph.shared_mask();
                let split = morph_split(&p, &id_columns, &mask);
                let own_columns: Vec<&String> = id_columns
                    .iter()
                    .zip(mask.iter().chain(std::iter::repeat(&false)))
                    .filter_map(|(name, shared)| (!shared).then_some(name))
                    .collect();
                let type_column = morph.columns(&field.column).0;
                let arms = morph.targets.iter().map(|target| {
                    let variant = &target.variant;
                    let stored = &target.stored;
                    let bind = morph.bind_of(&p, &quote!(id));
                    quote! { #key_enum::#variant(id) => (#stored, #bind) }
                });
                optional.push(quote! {
                    pub fn #ident<W, V: #p::MorphAssign<#key_enum, W>>(mut self, value: V) -> Self {
                        match #p::MorphAssign::<#key_enum, W>::into_morph(value) {
                            ::core::option::Option::Some(key) => {
                                let (stored, id) = match key {
                                    #(#arms,)*
                                };
                                self.values.push((
                                    #type_column,
                                    #p::Bind::Text(::std::string::String::from(stored)),
                                ));
                                self.values.extend(#split);
                            }
                            ::core::option::Option::None => {
                                self.values.push((
                                    #type_column,
                                    #p::Bind::Null(#p::LogicalType::Text),
                                ));
                                for __column in [#(#own_columns),*] {
                                    self.values.push((
                                        __column,
                                        #p::Bind::Null(
                                            #null_logical,
                                        ),
                                    ));
                                }
                            }
                        }
                        self
                    }
                });
                continue;
            }
            for (name, _) in self.aliases.iter().filter(|(_, t)| t == &field.column) {
                let name = format_ident!("{}", name);
                if field.nullable {
                    optional.push(quote! {
                        pub fn #name<W, V: #p::Assign<#module::#ident, W>>(mut self, value: V) -> Self {
                            self.values.push((
                                #column,
                                #p::Assign::<#module::#ident, W>::assign_bind(value),
                            ));
                            self
                        }
                    });
                } else {
                    optional.push(quote! {
                        pub fn #name(mut self, value: impl #p::Value<#module::#ident, #ty>) -> Self {
                            self.values.push((
                                #column,
                                #p::Value::<#module::#ident, #ty>::into_bind(value),
                            ));
                            self
                        }
                    });
                }
            }
            if field.nullable {
                optional.push(quote! {
                    pub fn #ident<W, V: #p::Assign<#module::#ident, W>>(mut self, value: V) -> Self {
                        self.values.push((
                            #column,
                            #p::Assign::<#module::#ident, W>::assign_bind(value),
                        ));
                        self
                    }
                });
            } else {
                optional.push(quote! {
                    pub fn #ident(mut self, value: impl #p::Value<#module::#ident, #ty>) -> Self {
                        self.values.push((
                            #column,
                            #p::Value::<#module::#ident, #ty>::into_bind(value),
                        ));
                        self
                    }
                });
            }
        }

        for field in self.transients {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = format!("~{}", field.ident.unraw());
            if let Some((precision, scale)) = field.decimal_cast {
                let (precision, scale) = (opt_u32(precision), opt_u32(scale));
                optional.push(quote! {
                    /// `#[transient(decimal(..))]`: cast as Rails' decimal attribute, read by the validations.
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#krate::validate::DecimalInput>) -> Self {
                        let bind = match #krate::validate::DecimalCast::new(#precision, #scale).cast(value) {
                            ::core::option::Option::Some(cast) => #p::SqlType::to_bind(&cast),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        };
                        self.values.push((#column, bind));
                        self
                    }
                });
                continue;
            }
            optional.push(quote! {
                /// `#[transient]`: read by the validations, never stored.
                pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                    self.values.push((#column, #p::SqlType::to_bind(&::core::convert::Into::<#ty>::into(value))));
                    self
                }
            });
        }

        let bounds = required
            .iter()
            .zip(&slots)
            .map(|(field, slot)| {
                let marker = format_ident!("__{}_is_set", field.ident.unraw());
                quote! { #slot: #module::#marker }
            })
            .collect::<Vec<_>>();

        let generated = self.fields.iter().filter_map(|f| {
            let Some(Generate::Path(path)) = &f.generate else {
                return None;
            };
            let column = &f.column;
            Some(quote! {
                if !values.iter().any(|(__n, _)| *__n == #column) {
                    values.push((#column, #p::SqlType::to_bind(&#path())));
                }
            })
        });
        let tokens = self.fields.iter().filter_map(|f| {
            let length = f.secure_token?;
            let column = &f.column;
            Some(quote! {
                match values.iter().rposition(|(__n, _)| *__n == #column) {
                    None => values.push((#column, #p::SqlType::to_bind(&#p::secure_token::<#length>()))),
                    // A blank value counts as none (Rails `!query_attribute`).
                    Some(__i) if #p::bind_is_blank(&values[__i].1) => {
                        values[__i].1 = #p::SqlType::to_bind(&#p::secure_token::<#length>());
                    }
                    Some(_) => {}
                }
            })
        });
        // Rails' partial inserts: a `#[column(default_function)]` column holds nil until it is given a
        // value, so assigning nil is no change and the column is left out of the `INSERT` (the
        // database's function or sequence fills it, `RETURNING` reads it back).
        let nil_left_out = self.fields.iter().filter_map(|f| {
            if !(f.default_function && f.nullable && matches!(f.kind, FieldKind::Plain)) {
                return None;
            }
            let column = &f.column;
            Some(quote! {
                values.retain(|(__n, __b)| !(*__n == #column && ::core::matches!(__b, #p::Bind::Null(_))));
            })
        });
        let generated: Vec<Tokens> = generated.chain(tokens).chain(nil_left_out).collect();
        let normalizes = self.fields.iter().any(|f| f.normalize.is_some());
        let normalized_values =
            normalizes.then(|| quote! { #p::normalize_binds::<#model>(&mut values); });
        let ctx_enum = self.context_enum_name();
        let context_new = self.has_rules().then(|| {
            quote! {
                /// Run the rules of this context as well (Rails `save(context: :name)`).
                #[must_use]
                pub fn context(mut self, context: #ctx_enum) -> Self {
                    self.values.push((
                        #p::CONTEXT,
                        #p::Bind::I64(#p::ValidationContext::mask(context) as i64),
                    ));
                    self
                }
            }
        });
        let (record_check_in, shape_check_in) = if self.has_rules() {
            (
                quote! {
                    let mask = context.map_or(0, #ctx_enum::__mask_of);
                    #p::valid_record_in(self, mask)
                },
                quote! {
                    let mut values = Self::__generated(self.values.clone());
                    if let ::core::option::Option::Some(name) = context {
                        values.push((#p::CONTEXT, #p::Bind::I64(#ctx_enum::__mask_of(name) as i64)));
                    }
                    #p::validate_new::<#model>(&values)
                },
            )
        } else {
            (
                quote! { let _ = context; #krate::Record::valid(self) },
                quote! { let _ = context; self.check() },
            )
        };
        let validate_children_in = self.has_rules().then(|| {
            quote! {
                /// [`validate_children`](Self::validate_children) in a named context (Rails
                /// `valid?(:name)` with `validates_associated`): the record's rules of the
                /// context, and the children checked in it too.
                pub fn validate_children_in(
                    &self,
                    context: #ctx_enum,
                    children: impl #p::ChildCheck,
                ) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    let name = #p::ValidationContext::context_name(context);
                    let context = ::core::option::Option::Some(name);
                    let mut errors = ::core::result::Result::err({ #shape_check_in })
                        .unwrap_or_default();
                    errors.children_in(children, ::core::option::Option::Some(name));
                    if errors.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(errors)
                    }
                }
            }
        });
        let record_valid = self.has_key().then(|| {
            quote! {
                impl #p::Valid for #model {
                    type Model = #model;
                    fn check(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #krate::Record::valid(self)
                    }
                    fn check_in(&self, context: ::core::option::Option<#p::ContextName>) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #record_check_in
                    }
                }
            }
        });
        let validate_with_new = (self.has_rules() || self.callbacks).then(|| {
            quote! {
                /// Like `validate`, and also the rules that query the database
                /// (`unique`), on `db`.
                pub async fn validate_with<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> #p::Result<()> {
                    #p::validate_new_with::<#model, E>(&Self::__generated(self.values.clone()), db).await
                }
            }
        });
        quote! {
            /// The create shape: one setter per column; `create` exists once every
            /// required column is set.
            #[must_use = "a create shape does nothing until `.create(db)` is awaited"]
            #vis struct #new_shape<State> {
                values: ::std::vec::Vec<(&'static str, #p::Bind)>,
                state: ::core::marker::PhantomData<fn() -> State>,
            }

            #(#impls)*

            impl<State> ::core::clone::Clone for #new_shape<State> {
                fn clone(&self) -> Self {
                    Self { values: self.values.clone(), state: ::core::marker::PhantomData }
                }
            }

            impl<State> #new_shape<State> {
                #(#optional)*

                #context_new

                /// `#[column(generate = path)]`: the columns the caller left unset get their
                /// generated value before anything validates or writes.
                #[allow(unused_mut)]
                fn __generated(
                    mut values: ::std::vec::Vec<(&'static str, #p::Bind)>,
                ) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    #(#generated)*
                    #normalized_values
                    values
                }

                /// Rails `attribute_present?` of an unsaved record (D254).
                #[must_use]
                pub fn present<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    #krate::Attribute::present(&self.attribute(column))
                }

                /// Rails `title?` of an unsaved record (D254).
                #[must_use]
                pub fn predicate<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    #krate::Attribute::predicate(&self.attribute(column))
                }

                /// Every column's value as the draft holds it, in column order (Rails `attributes_for_database` of an
                /// unsaved record): the one set, else the default `new()` holds, else NULL.
                #[must_use]
                pub fn attribute_binds(&self) -> ::std::vec::Vec<#p::Bind> {
                    <#model as #p::Model>::COLUMNS
                        .iter()
                        .map(|__c| {
                            self.values
                                .iter()
                                .rev()
                                .find(|(__n, _)| *__n == __c.name)
                                .map_or(#p::Bind::Null(__c.logical), |(_, __b)| __b.clone())
                        })
                        .collect()
                }

                /// The value the draft holds for a column, as a Rails reader on an unsaved
                /// record answers it; `None` when the column is unset or set to NULL.
                #[must_use]
                pub fn attribute<C: #p::Column<Model = #model>>(
                    &self,
                    _column: C,
                ) -> ::core::option::Option<C::Type> {
                    self.values
                        .iter()
                        .rev()
                        .find(|(__n, _)| *__n == C::NAME)
                        .and_then(|(_, __b)| {
                            // The value as the write will store it (`normalize`, `precision`).
                            let __b = <#model as #p::Model>::__normalize(C::NAME, __b.clone());
                            <C::Type as #p::SqlType>::from_bind(&__b)
                        })
                }

                /// Every column the draft sets, with the value before (NULL: a new record's
                /// was) and the one to write (`topic.changes` of `Topic.new(title: ..)`).
                #[must_use]
                pub fn changes(&self) -> ::std::vec::Vec<#krate::AttributeChange<#model>> {
                    #p::new_record_changes::<#model>(&self.values)
                }

                /// Mark a `#[transient]` attribute changed whatever its value (Rails
                /// `attribute_will_change!` of a virtual attribute of a new record): it is in
                /// `changes`, and nothing of it is written.
                #[must_use]
                pub fn will_change<C: #p::Column<Model = #model> + #module::__virtual>(mut self, _column: C) -> Self {
                    self.values.push((
                        <C as #module::__virtual>::FORCED,
                        #p::Bind::Null(<C::Type as #p::SqlType>::LOGICAL),
                    ));
                    self
                }

                /// Whether the draft sets the column (`will_save_change_to_attribute?` of a
                /// new record).
                #[must_use]
                pub fn will_save_change_to<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    self.attribute_change(column).is_some()
                }

                /// The value before (NULL) and the one the draft writes, for a column it sets.
                #[must_use]
                pub fn attribute_change<C: #p::Column<Model = #model>>(
                    &self,
                    _column: C,
                ) -> ::core::option::Option<(
                    ::core::option::Option<C::Type>,
                    ::core::option::Option<C::Type>,
                )> {
                    #p::new_record_change_to::<#model, C>(&self.values)
                }

                /// Whether the draft changes the key of a document column (Rails `color_changed?`).
                #[must_use]
                pub fn will_save_change_to_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> bool {
                    self.attribute_change_key(key).is_some()
                }

                /// The key's value before (the default document's) and after (Rails `color_change`).
                #[must_use]
                pub fn attribute_change_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> ::core::option::Option<(V, V)> {
                    key.__of_changes(&self.changes())
                }

                /// The key's value of a new record before it is set (Rails `color_was`): `None` until the
                /// column is set.
                #[must_use]
                pub fn attribute_was_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> ::core::option::Option<V> {
                    key.__was_of_changes(&self.changes())
                }

                /// Create without running the model's `#[validate]` rules
                /// (Rails `save(validate: false)`).
                pub fn skip_validation(mut self) -> Self {
                    self.values.push((#p::SKIP_VALIDATION, #p::Bind::Bool(true)));
                    self
                }
            }

            impl<#(#slots,)*> #new_shape<(#(#slots,)*)> {
                /// Insert the row and return it as the database stored it.
                pub async fn create<E>(self, db: &E) -> #p::Result<#model>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert::<#model, E>(Self::__generated(self.values), db).await
                }

                /// Like `create`, and the result also holds what the insert changed
                /// (`saved_changes` after `create`).
                pub async fn create_saved<E>(self, db: &E) -> #p::Result<#krate::Saved<#model>>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert_saved::<#model, E>(Self::__generated(self.values), db).await
                }

                /// Whether the row passes the model's `#[validate]` rules, without
                /// writing (Rails `valid?` on a new record).
                pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&Self::__generated(self.values.clone()))
                }

                #validate_with_new

                #validate_children_in

                /// `validate` and the children this record would be saved with, checked against
                /// their relations' `validate` and `size(..)` (`valid?` with
                /// `validates_associated` / `validates_size_of`).
                pub fn validate_children(
                    &self,
                    children: impl #p::ChildCheck,
                ) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    let mut errors = self.validate().err().unwrap_or_default();
                    errors.children(children);
                    if errors.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(errors)
                    }
                }

                /// Insert the row without reading it back: the number of rows
                /// inserted, which is 1.
                pub async fn insert<E>(self, db: &E) -> #p::Result<u64>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert_only::<#model, E>(Self::__generated(self.values), db).await
                }
            }

            impl<#(#slots,)*> #p::NewRow<#model> for #new_shape<(#(#slots,)*)>
            where
                #(#bounds,)*
            {
                fn __values(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::__generated(self.values)
                }
            }

            impl<#(#slots,)*> #p::Valid for #new_shape<(#(#slots,)*)>
            where
                #(#bounds,)*
            {
                type Model = #model;
                fn check(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&Self::__generated(self.values.clone()))
                }
                fn check_in(&self, context: ::core::option::Option<#p::ContextName>) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #shape_check_in
                }
            }

            #record_valid

            impl<State> #p::PartialRow<#model> for #new_shape<State> {
                fn __partial(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::__generated(self.values)
                }
            }
        }
    }

    // -- PostParams ------------------------------------------------------------

    /// `<Model>Params`: the serde shape one nested record arrives in (D124).
    fn params_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let root_text = krate.to_string().replace(' ', "");
        let serde_crate = format!("{root_text}::__private::serde");
        let nested_nullable = format!("{root_text}::__private::nested_nullable");
        let nested_key = format!("{root_text}::__private::nested_key");
        let nested_flag = format!("{root_text}::__private::nested_flag");
        let vis = self.vis;
        let model = self.model;
        let name = format_ident!("{}Params", self.model_name);
        let key_ty = quote!(<#model as #p::Keyed>::Key);
        let mut fields = Vec::new();
        let mut setters = Vec::new();
        let mut values = Vec::new();
        // The `id` the params carries is the whole key, so a composite key's own `id` column
        // (`key = (author_id, id)`) is that field, not a second one.
        let key_id =
            |f: &FieldInfo| f.ident == "id" && self.composite.iter().any(|k| k.ident == f.ident);
        // `#[transient]` attributes ride along in the params (Rails `attr_accessor` assigned from the
        // hash) and are handed to the record, never written.
        let mut assigns = Vec::new();
        for (field, transient) in self
            .fields
            .iter()
            .filter(|f| {
                !f.key
                    && !key_id(f)
                    && !f.managed
                    && !f.generated
                    && !f.lock_version
                    && matches!(f.kind, FieldKind::Plain)
            })
            .map(|f| (f, false))
            .chain(self.transients.iter().map(|f| (f, true)))
        {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            if field.nullable {
                fields.push(quote! {
                    #[serde(default, deserialize_with = #nested_nullable)]
                    pub #ident: ::core::option::Option<::core::option::Option<#ty>>,
                });
                setters.push(quote! {
                    #[must_use]
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(::core::option::Option::Some(value.into()));
                        self
                    }
                });
                if transient {
                    assigns.push(quote! {
                        if let ::core::option::Option::Some(v) = &params.#ident {
                            record.#ident = v.clone();
                        }
                    });
                } else {
                    values.push(quote! {
                        match &self.#ident {
                            ::core::option::Option::Some(::core::option::Option::Some(v)) => {
                                out.push((#column, #p::SqlType::to_bind(v)));
                            }
                            ::core::option::Option::Some(::core::option::Option::None) => {
                                out.push((#column, #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)));
                            }
                            ::core::option::Option::None => {}
                        }
                    });
                }
            } else {
                fields.push(quote! {
                    #[serde(default)]
                    pub #ident: ::core::option::Option<#ty>,
                });
                setters.push(quote! {
                    #[must_use]
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(value.into());
                        self
                    }
                });
                if transient {
                    assigns.push(quote! {
                        if let ::core::option::Option::Some(v) = &params.#ident {
                            record.#ident = v.clone();
                        }
                    });
                } else {
                    values.push(quote! {
                        if let ::core::option::Option::Some(v) = &self.#ident {
                            out.push((#column, #p::SqlType::to_bind(v)));
                        }
                    });
                }
            }
        }
        // The record's own nested relations: `<relation>_attributes`, saved right after the record
        // (`accepts_nested_attributes_for` inside `accepts_nested_attributes_for`).
        let mut child_fields = Vec::new();
        let mut child_setters = Vec::new();
        let mut child_saves = Vec::new();
        let mut child_checks = Vec::new();
        for relation in self.relations.iter().filter(|r| {
            r.nested.is_some() && matches!(r.kind, RelationKind::HasMany | RelationKind::HasOne)
        }) {
            let rel = &relation.name;
            let target = &relation.target;
            let field = format_ident!("{}_attributes", rel);
            let many = quote!(#p::NestedMany<<#target as #p::NestedModel>::Params>);
            let key = format!("{}_attributes", rel.unraw());
            child_fields.push(quote! {
                #[serde(default, rename = #key)]
                pub #field: ::core::option::Option<#many>,
            });
            child_setters.push(quote! {
                /// Nested attributes of this relation, inside this record's attributes.
                #[must_use]
                pub fn #field(mut self, entries: impl ::core::convert::Into<#many>) -> Self {
                    self.#field = ::core::option::Option::Some(entries.into());
                    self
                }
            });
            child_checks.push(quote! {
                if let ::core::option::Option::Some(entries) = &params.#field {
                    #p::__validate_entries(<#model>::#rel, &entries.0, errors);
                }
            });
            child_saves.push(quote! {
                if let ::core::option::Option::Some(entries) = &params.#field {
                    #p::Graph::of(saved)
                        .nested(<#model>::#rel, entries.clone())
                        .__save_in(db)
                        .await?;
                }
            });
        }
        let children_fn = if child_saves.is_empty() {
            quote! {}
        } else {
            quote! {
                fn __validate_children(
                    params: &Self::Params,
                    errors: &mut #p::ValidationErrors,
                ) {
                    #(#child_checks)*
                }

                fn __children<E: #p::Executor>(
                    params: &Self::Params,
                    saved: &Self,
                    db: &E,
                ) -> impl ::core::future::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#child_saves)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        };
        quote! {
            /// One nested record as it arrives from a form or JSON: its `id` (an existing
            /// record), `_destroy`, and the columns to set. Unknown keys are an error.
            #[derive(::core::clone::Clone, ::core::fmt::Debug, ::core::default::Default, ::core::cmp::PartialEq, #p::serde::Deserialize)]
            #[serde(crate = #serde_crate, deny_unknown_fields)]
            #vis struct #name {
                #[serde(default, deserialize_with = #nested_key)]
                pub id: ::core::option::Option<#key_ty>,
                #[serde(default, rename = "_destroy", deserialize_with = #nested_flag)]
                pub destroy: ::core::option::Option<bool>,
                #(#fields)*
                #(#child_fields)*
            }

            impl #name {
                /// An empty record: `new()` adds a record, `.id(..)` names an existing one.
                #[must_use]
                pub fn new() -> Self {
                    ::core::default::Default::default()
                }

                /// The existing record these attributes are for.
                #[must_use]
                pub fn id(mut self, id: impl ::core::convert::Into<#key_ty>) -> Self {
                    self.id = ::core::option::Option::Some(id.into());
                    self
                }

                /// Mark the record for destruction (`_destroy`).
                #[must_use]
                pub fn destroy(mut self) -> Self {
                    self.destroy = ::core::option::Option::Some(true);
                    self
                }

                #(#setters)*
                #(#child_setters)*
            }

            impl #p::NestedParams for #name {
                fn __id(&self) -> ::core::option::Option<#p::Bind> {
                    self.id.as_ref().map(#p::SqlType::to_bind)
                }

                fn __destroy(&self) -> bool {
                    self.destroy.unwrap_or(false)
                }

                fn __values(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut out = ::std::vec::Vec::new();
                    #(#values)*
                    out
                }
            }

            impl #p::NestedModel for #model {
                type Params = #name;
                #children_fn

                fn __assign_transients(params: &Self::Params, record: &mut Self) {
                    let _ = (&params, &record);
                    #(#assigns)*
                }
            }
        }
    }

    // -- PostChanges -----------------------------------------------------------

    fn changes(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let changes = &self.changes_trait;
        let mut setters = Vec::new();
        // A view's changeset has no setters: it cannot be written (SPEC §2.2).
        let settable = self
            .fields
            .iter()
            .filter(|f| self.writable && !f.key && !f.lock_version && !f.readonly);
        for field in settable {
            let ident = &field.ident;
            let ty = &field.ty;
            let doc = format!("Set `{}`.", ident.unraw());
            match &field.kind {
                FieldKind::Plain if field.nullable => {
                    setters.push(quote! {
                        #[doc = #doc]
                        pub fn #ident<V, W, I>(self, value: V) -> Self
                        where
                            V: #p::AssignExpr<#module::#ident, W>,
                            <V as #p::AssignExpr<#module::#ident, W>>::Out: #p::Within<#model, I>,
                        {
                            Self(self.0.__assign::<#module::#ident, V, W, I>(value))
                        }
                    });
                }
                FieldKind::Plain => {
                    setters.push(quote! {
                        #[doc = #doc]
                        pub fn #ident<V, I>(self, value: V) -> Self
                        where
                            V: #p::Present<#module::#ident, #ty>
                                + #p::Operand<#module::#ident, #ty, Null = #p::NotNull>,
                            <V as #p::Operand<#module::#ident, #ty>>::Out: #p::Within<#model, I>,
                        {
                            Self(self.0.__put::<#module::#ident, V, I>(value))
                        }
                    });
                }
                FieldKind::Morph(morph) => {
                    let key_enum = &morph.key_enum;
                    let arms = morph.targets.iter().map(|target| {
                        let variant = &target.variant;
                        let stored = &target.stored;
                        let bind = morph.bind_of(&p, &quote!(id));
                        quote! { #key_enum::#variant(id) => (#stored, #bind) }
                    });
                    if field.nullable {
                        let first = &morph.targets[0].ty;
                        let null_logical = morph.logical(&p, first);
                        setters.push(quote! {
                            #[doc = #doc]
                            pub fn #ident<W, V: #p::MorphAssign<#key_enum, W>>(self, value: V) -> Self {
                                match #p::MorphAssign::<#key_enum, W>::into_morph(value) {
                                    ::core::option::Option::Some(key) => {
                                        let (stored, id) = match key {
                                            #(#arms,)*
                                        };
                                        Self(self.0.__morph::<#module::#ident>(stored, id))
                                    }
                                    ::core::option::Option::None => Self(
                                        self.0.__morph_none::<#module::#ident>(#null_logical),
                                    ),
                                }
                            }
                        });
                    } else {
                        setters.push(quote! {
                            #[doc = #doc]
                            pub fn #ident(self, value: impl ::core::convert::Into<#key_enum>) -> Self {
                                let (stored, id) = match ::core::convert::Into::<#key_enum>::into(value) {
                                    #(#arms,)*
                                };
                                Self(self.0.__morph::<#module::#ident>(stored, id))
                            }
                        });
                    }
                }
            }
        }
        // `alias_attribute :heading, :title`: the changeset setter under the alias name.
        for (name, target) in &self.aliases {
            let Some(field) = self
                .fields
                .iter()
                .find(|f| f.column == *target && matches!(f.kind, FieldKind::Plain))
            else {
                continue;
            };
            if !(self.writable && !field.key && !field.lock_version && !field.readonly) {
                continue;
            }
            let ident = &field.ident;
            let ty = &field.ty;
            let name = format_ident!("{}", name);
            let doc = format!("Set `{}` (alias of `{}`).", name, ident.unraw());
            if field.nullable {
                setters.push(quote! {
                    #[doc = #doc]
                    pub fn #name<V, W, I>(self, value: V) -> Self
                    where
                        V: #p::AssignExpr<#module::#ident, W>,
                        <V as #p::AssignExpr<#module::#ident, W>>::Out: #p::Within<#model, I>,
                    {
                        Self(self.0.__assign::<#module::#ident, V, W, I>(value))
                    }
                });
            } else {
                setters.push(quote! {
                    #[doc = #doc]
                    pub fn #name<V, I>(self, value: V) -> Self
                    where
                        V: #p::Present<#module::#ident, #ty>
                            + #p::Operand<#module::#ident, #ty, Null = #p::NotNull>,
                        <V as #p::Operand<#module::#ident, #ty>>::Out: #p::Within<#model, I>,
                    {
                        Self(self.0.__put::<#module::#ident, V, I>(value))
                    }
                });
            }
        }
        if self.writable {
            for field in self.transients {
                let ident = &field.ident;
                let ty = &field.ty;
                if let Some((precision, scale)) = field.decimal_cast {
                    let (precision, scale) = (opt_u32(precision), opt_u32(scale));
                    setters.push(quote! {
                        /// `#[transient(decimal(..))]`: cast as Rails' decimal attribute, read by the validations.
                        pub fn #ident(self, value: impl ::core::convert::Into<#krate::validate::DecimalInput>) -> Self {
                            let bind = match #krate::validate::DecimalCast::new(#precision, #scale).cast(value) {
                                ::core::option::Option::Some(cast) => #p::SqlType::to_bind(&cast),
                                ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                            };
                            Self(self.0.__set_bind::<#module::#ident>(bind))
                        }
                    });
                    continue;
                }
                setters.push(quote! {
                    /// `#[transient]`: read by the validations, never stored.
                    pub fn #ident(self, value: impl ::core::convert::Into<#ty>) -> Self {
                        Self(self.0.__set_bind::<#module::#ident>(
                            #p::SqlType::to_bind(&::core::convert::Into::<#ty>::into(value)),
                        ))
                    }
                });
            }
            setters.push(quote! {
                /// Assign a value object to every column it maps (Rails `customer.address = value`).
                #[must_use]
                pub fn compose<V: #krate::ComposedWrite<#model>>(self, value: &V) -> Self {
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(value)))
                }

                /// Assign nil to an `allow_nil` aggregate: every column it maps becomes NULL
                /// (Rails `customer.address = nil`). No converter runs.
                #[must_use]
                pub fn compose_none<V: #krate::ComposedNil<#model>>(self) -> Self {
                    Self(self.0.__parts(<V as #krate::ComposedNil<#model>>::nil()))
                }

                /// Assign what the aggregate's converter makes of `input` (Rails `converter:` on
                /// a value that is not the value object).
                #[must_use]
                pub fn compose_from<V: #krate::Convert<#model, In>, In>(self, input: In) -> Self {
                    let value = <V as #krate::Convert<#model, In>>::convert(input);
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(&value)))
                }

                /// [`compose_from`](Self::compose_from) for an `allow_nil` aggregate whose
                /// converter may answer nil: nil writes every mapped column NULL.
                #[must_use]
                pub fn compose_from_nil<V: #krate::ConvertNil<#model, In>, In>(self, input: In) -> Self {
                    match <V as #krate::ConvertNil<#model, In>>::convert(input) {
                        ::core::option::Option::Some(value) => {
                            Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(&value)))
                        }
                        ::core::option::Option::None => {
                            Self(self.0.__parts(<V as #krate::ComposedNil<#model>>::nil()))
                        }
                    }
                }
            });
            setters.push(quote! {
                /// Set the column when the value is `Some`; `None` leaves it untouched (the
                /// PATCH setter: `changes.set_some(Post::title, params.title)`).
                #[must_use]
                pub fn set_some<C, V>(self, _column: C, value: ::core::option::Option<V>) -> Self
                where
                    C: #p::Column<Model = #model> + #module::__settable,
                    V: ::core::convert::Into<<C as #p::Column>::Type>,
                {
                    match value {
                        ::core::option::Option::None => self,
                        ::core::option::Option::Some(value) => Self(self.0.__set_bind::<C>(
                            #p::SqlType::to_bind(&::core::convert::Into::<<C as #p::Column>::Type>::into(value)),
                        )),
                    }
                }
            });
        }
        let settable_impls: Vec<Tokens> = self
            .fields
            .iter()
            .filter(|f| {
                self.writable
                    && !f.key
                    && !f.lock_version
                    && !f.readonly
                    && matches!(f.kind, FieldKind::Plain)
            })
            .map(|f| {
                let ident = &f.ident;
                quote! {
                    impl #module::__settable for #module::#ident {}
                    impl #module::__willable for #module::#ident {}
                    impl #p::Assignable for #module::#ident {}
                }
            })
            .chain(self.transients.iter().map(|f| {
                let ident = &f.ident;
                let forced = format!("~~{}", f.ident.unraw());
                quote! {
                    impl #module::__willable for #module::#ident {}
                    impl #module::__virtual for #module::#ident {
                        const FORCED: &'static str = #forced;
                    }
                }
            }))
            .collect();
        let update_all = self.writable.then(|| {
            quote! {
                impl ::core::convert::From<#changes<#p::ManyRows>> for #p::Changes<#model, #p::ManyRows> {
                    fn from(changes: #changes<#p::ManyRows>) -> Self {
                        changes.0
                    }
                }

                impl #changes<#p::ManyRows> {
                    /// One `UPDATE … WHERE`; returns the number of rows written.
                    /// `SET key = <expr>` on every row of the query (Rails
                    /// `update_all("id = id + 1")`): a single-column key.
                    #[must_use]
                    pub fn rekey_with<X: #p::IntoExpr>(self, expr: X) -> Self {
                        Self(self.0.rekey_with(expr))
                    }

                    pub async fn update_all<E>(self, db: &E) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_all(db).await
                    }

                    /// `touch_all`: the managed `updated_at` columns to `time` or the clock,
                    /// in one `UPDATE … WHERE`.
                    pub async fn touch_all<E>(
                        self,
                        time: ::core::option::Option<#p::Timestamp>,
                        db: &E,
                    ) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.touch_all(time, db).await
                    }

                    /// `touch_all(:created_at, time:)`: the named timestamp columns too.
                    pub async fn touch_all_columns<E, C>(
                        self,
                        columns: C,
                        time: ::core::option::Option<#p::Timestamp>,
                        db: &E,
                    ) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                        C: #p::StampColumns<#model>,
                    {
                        self.0.touch_all_columns(columns, time, db).await
                    }

                }
            }
        });
        let bump = (self.writable && self.fields.iter().any(|f| f.lock_version)).then(|| {
            quote! {
                impl #changes<#p::ManyRows> {
                    /// Also move the lock version up by one, as Rails' counter updates
                    /// (`update_counters`, `increment_counter`) do; `update_all` leaves it
                    /// alone otherwise.
                    #[must_use]
                    pub fn bump_lock_version(self) -> Self {
                        Self(self.0.__bump_lock())
                    }

                    /// Leave the lock version where it is in this `update_all`: Rails' string
                    /// form (`update_all("hits = hits + 1")`) does not move it, its hash form does.
                    #[must_use]
                    pub fn keep_version(self) -> Self {
                        Self(self.0.keep_version())
                    }
                }
            }
        });
        let expect_lock = self
            .fields
            .iter()
            .find(|f| f.lock_version)
            .filter(|_| self.writable)
            .map(|_| {
                quote! {
                    impl #changes<#p::OneRow> {
                        /// Expect the row to hold this lock version, not the one the record was
                        /// read with (Rails `record.lock_version = n; record.save`): the write is
                        /// `Error::Stale` unless the row holds `n`.
                        #[must_use]
                        pub fn expect_lock_version(self, version: i64) -> Self {
                            Self(self.0.__expect_lock(version))
                        }
                    }
                }
            });
        let ctx_enum = self.context_enum_name();
        let context_fn = self.has_rules().then(|| {
            quote! {
                /// Run the rules of this context as well (Rails `save(context: :name)`).
                #[must_use]
                pub fn context(self, context: #ctx_enum) -> Self {
                    Self(self.0.__context(#p::ValidationContext::mask(context)))
                }
            }
        });
        let update_extra = (self.has_rules() || self.callbacks).then(|| {
            quote! {
                #context_fn

                /// Like `validate`, and also the rules that query the database
                /// (`unique`), on `db`.
                pub async fn validate_with<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> #p::Result<()> {
                    self.0.validate_with(db).await
                }
            }
        });
        let no_touch = self.writable.then(|| {
            quote! {
                impl<T> #changes<T> {
                    /// Do not move `updated_at` (nor touch the parents) with this write
                    /// (Rails `save(touch: false)`).
                    #[must_use]
                    pub fn no_touch(self) -> Self {
                        Self(self.0.__no_touch())
                    }
                }

                impl #changes<#p::ManyRows> {
                    /// Also stamp every `#[timestamp(updated)]` column in this `update_all`
                    /// (Rails `update_columns(.., touch: true)`); `update_all` alone is a bare UPDATE.
                    #[must_use]
                    pub fn touch(self) -> Self {
                        Self(self.0.touch())
                    }
                }
            }
        });
        let update = (self.writable && self.has_key()).then(|| {
            quote! {
                impl ::core::convert::From<#changes<#p::OneRow>> for #p::Changes<#model, #p::OneRow> {
                    fn from(changes: #changes<#p::OneRow>) -> Self {
                        changes.0
                    }
                }

                #expect_lock

                impl #changes<#p::OneRow> {
                    /// Write the columns whose value differs and return the stored row.
                    pub async fn update<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update(db).await
                    }

                    /// `update` from inside a callback hook (`Callbacks::after_write`), on the
                    /// hook's own executor (the transaction the write runs in). It skips the
                    /// `Suits<M::Write>` check, so call it only from a hook.
                    pub async fn update_in_hook<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + ::core::marker::Sync,
                    {
                        self.0.update_in_hook(db).await
                    }

                    /// Like `update`, and the result also holds what the write changed
                    /// (`saved_changes`).
                    pub async fn update_saved<E>(self, db: &E) -> #p::Result<#krate::Saved<#model>>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_saved(db).await
                    }

                    /// Rails `update_columns` / `update_column`: write exactly the assigned columns
                    /// with one `UPDATE`; no validation, callbacks, `updated_at` or lock bump.
                    pub async fn update_columns<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_columns(db).await
                    }

                    /// The columns this changeset would change (`changed`).
                    pub fn changed(&self) -> ::std::vec::Vec<#krate::ColumnRef<#model>> {
                        self.0.changed()
                    }

                    /// Whether it would change anything (`changed?`).
                    pub fn is_changed(&self) -> bool {
                        self.0.is_changed()
                    }

                    /// Every change with the stored value and the one to write (`changes`).
                    pub fn changes(&self) -> ::std::vec::Vec<#krate::AttributeChange<#model>> {
                        self.0.changes()
                    }

                    /// Whether it changes the column (`will_save_change_to_attribute?`).
                    pub fn will_save_change_to<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                        self.0.will_save_change_to(column)
                    }

                    /// The stored value and the one to write for a changed column.
                    pub fn attribute_change<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<(
                        ::core::option::Option<C::Type>,
                        ::core::option::Option<C::Type>,
                    )> {
                        self.0.attribute_change(column)
                    }

                    /// Whether it changes the key of a document column (`color_changed?`).
                    pub fn will_save_change_to_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> bool {
                        self.0.will_save_change_to_key(key)
                    }

                    /// The key's value before and after (`color_change`).
                    pub fn attribute_change_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> ::core::option::Option<(V, V)> {
                        self.0.attribute_change_key(key)
                    }

                    /// The key's value in the stored document (`color_was`); `None` when the column is unchanged.
                    pub fn attribute_was_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> ::core::option::Option<V> {
                        self.0.attribute_was_key(key)
                    }

                    /// The value the record holds now (`attribute_was`).
                    pub fn attribute_was<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<C::Type> {
                        self.0.attribute_was(column)
                    }

                    /// The aggregate as the record holds it once written (Rails `customer.address`
                    /// after assigning it).
                    pub fn composed<V: #krate::Composed<#model>>(&self) -> ::core::option::Option<V> {
                        self.0.__composed::<V>()
                    }

                    /// The value the column holds once written (the one set, else stored).
                    pub fn attribute<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<C::Type> {
                        self.0.attribute(column)
                    }

                    /// Drop the pending change of a column (`restore_attribute!`).
                    #[must_use]
                    pub fn restore<C: #p::Column<Model = #model>>(self, column: C) -> Self {
                        Self(self.0.restore(column))
                    }

                    /// Mark the column changed whatever its value (`attribute_will_change!`).
                    #[must_use]
                    pub fn will_change<C: #p::Column<Model = #model> + #module::__willable>(self, column: C) -> Self {
                        Self(self.0.will_change(column))
                    }

                    /// Keep the column's value in memory and drop its pending write
                    /// (`clear_attribute_change`).
                    #[must_use]
                    pub fn clear_change<C: #p::Column<Model = #model>>(self, column: C) -> Self {
                        Self(self.0.clear_change(column))
                    }

                    /// Keep every value in memory and drop all pending writes
                    /// (`clear_changes_information`).
                    #[must_use]
                    pub fn clear_changes(self) -> Self {
                        Self(self.0.clear_changes())
                    }

                    /// Drop every pending change (`restore_attributes`).
                    #[must_use]
                    pub fn restore_all(self) -> Self {
                        Self(self.0.restore_all())
                    }

                    /// `touch` of the record: the stamps are written, this changeset's pending
                    /// changes are not and stay pending.
                    pub async fn touch_saved<E>(&self, db: &E) -> #p::Result<#krate::Saved<#model>>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.touch_saved(db).await
                    }

                    /// Assign the record's key (`person.id = 42`): the statement is
                    /// `UPDATE .. SET key = <new> WHERE key = <stored>`.
                    #[must_use]
                    pub fn rekey(self, key: impl ::core::convert::Into<<#model as #p::Keyed>::Key>) -> Self {
                        Self(self.0.rekey(key))
                    }

                    /// Carry a key change into the rows of a `has_one` / `has_many` in the same
                    /// save: `UPDATE child SET fk = <new> WHERE fk = <old>` after the owner's.
                    #[must_use]
                    pub fn cascade<R: #p::Relation<Source = #model> + #p::Owns>(self, relation: R) -> Self {
                        Self(self.0.cascade(relation))
                    }

                    /// Whether it changes the relation's link (`parent_changed?`).
                    pub fn association_changed<R: #p::Relation<Source = #model>>(&self, relation: R) -> bool {
                        self.0.association_changed(relation)
                    }

                    /// [`association_changed`](Self::association_changed) as Rails' method call: a
                    /// deprecated association reports `parent_changed?` to `db`.
                    pub fn association_changed_on<R: #p::Relation<Source = #model>, E: #p::Executor>(
                        &self,
                        relation: R,
                        db: &E,
                    ) -> #p::Result<bool> {
                        self.0.association_changed_on(relation, db)
                    }

                    /// Whether it changes the polymorphic reference `field` (`author_changed?`).
                    pub fn morph_changed<P: #p::Morph<Model = #model>>(&self, field: P) -> bool {
                        self.0.morph_changed(field)
                    }

                    /// Skip the `#[validate]` rules for this update (`save(validate: false)`).
                    #[must_use]
                    pub fn skip_validation(self) -> Self {
                        Self(self.0.skip_validation())
                    }

                    /// Add the scope of a `Scoped` made with `scoping_all_queries` to this update's `WHERE`
                    /// (Rails `scoping(all_queries: true)` reaches the record's own `UPDATE`).
                    #[must_use]
                    pub fn within<S, L: ::core::clone::Clone>(self, scoped: &#krate::Scoped<#model, S, L>) -> Self {
                        Self(self.0.within(scoped))
                    }

                    /// Check the `#[validate]` rules on the columns set (`valid?`), sending
                    /// nothing.
                    pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        self.0.validate()
                    }

                    #update_extra
                }
            }
        });
        quote! {
            /// The changeset of this model: one setter per column.
            #vis struct #changes<T>(#p::Changes<#model, T>);

            impl<T> ::core::clone::Clone for #changes<T> {
                fn clone(&self) -> Self {
                    Self(::core::clone::Clone::clone(&self.0))
                }
            }

            impl<T> ::core::convert::From<#p::Changes<#model, T>> for #changes<T> {
                fn from(changes: #p::Changes<#model, T>) -> Self {
                    Self(changes)
                }
            }

            impl<T> #changes<T> {
                #(#setters)*
            }

            #(#settable_impls)*

            #update
            #no_touch

            #update_all

            #bump
        }
    }

    // -- LoadedPost<L> ---------------------------------------------------------

    fn loaded(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let serde_crate = format!("{}::__private::serde", krate.to_string().replace(' ', ""));
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let loaded = &self.loaded;
        let loaded_name = loaded.to_string();
        let mut accessors = Vec::new();

        for relation in self.relations {
            let name = &relation.name;
            let has = format_ident!("__has_{}", name.unraw());
            let item = if relation.readonly {
                quote!(#p::Readonly<<W as #module::#has<I>>::Item>)
            } else {
                quote!(<W as #module::#has<I>>::Item)
            };
            let get = quote!(<W as #module::#has<I>>::__get(<L as #p::SameSet<#model>>::same(&self.values)));
            let nullable_key = relation.kind == RelationKind::BelongsTo && {
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", name));
                self.fields.iter().any(|f| {
                    (f.ident == fk || relation.foreign_key_rest.contains(&f.ident)) && f.nullable
                })
            };
            if matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm) {
                let count_name = format_ident!("{}_count", name.unraw());
                let count_has = format_ident!("__count_{}", name.unraw());
                accessors.push(quote! {
                    pub fn #count_name<I, W>(&self) -> i64
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#count_has<I>,
                    {
                        <W as #module::#count_has<I>>::__count(<L as #p::SameSet<#model>>::same(&self.values))
                    }
                });
            }
            let accessor = match relation.kind {
                RelationKind::HasMany | RelationKind::Habtm => quote! {
                    pub fn #name<I, W>(&self) -> &[#item]
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get.as_slice()
                    }
                },
                RelationKind::BelongsTo if !nullable_key => quote! {
                    pub fn #name<I, W>(&self) -> &#item
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get
                    }
                },
                _ => quote! {
                    pub fn #name<I, W>(&self) -> ::core::option::Option<&#item>
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get.as_ref()
                    }
                },
            };
            accessors.push(accessor);
        }
        for field in self.fields {
            if let FieldKind::Morph(_) = &field.kind {
                let name = &field.ident;
                let has = format_ident!("__has_{}", name.unraw());
                accessors.push(quote! {
                    pub fn #name<I, W>(&self) -> <<W as #module::#has<I>>::Item as #p::MorphView>::View<'_>
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                        <W as #module::#has<I>>::Item: #p::MorphView,
                    {
                        #p::MorphView::view(<W as #module::#has<I>>::__get(<L as #p::SameSet<#model>>::same(&self.values)))
                    }
                });
            }
        }

        accessors.push(quote! {
            /// The count a `with_count_as::<A, _, _>(..)` loaded under the marker `A` (D1348).
            pub fn count_as<A, I, W>(&self) -> i64
            where
                L: #p::SameSet<#model, Me = W>,
                W: #p::CountedAs<#model, A, I>,
            {
                <W as #p::CountedAs<#model, A, I>>::__counted(<L as #p::SameSet<#model>>::same(&self.values))
            }
        });

        // Rails `reload` on a strict row: only for a model with a key (a keyless one has no row to read again).
        let reload_impl = self.has_key().then(|| {
            quote! {
            impl<L2: #p::LoadSet<#model>> #loaded<(#p::StrictMark, L2)> {
                    /// Rails `reload`: the row read again. The strict-loading mark stays and what was
                    /// preloaded goes (Rails clears the association cache), so the record comes back
                    /// strict with nothing loaded.
                    pub async fn reload<E: #p::Executor>(
                        &self,
                        db: &E,
                    ) -> #p::Result<#loaded<(#p::StrictMark, ())>> {
                        let fresh = <#model as #p::Record>::reload(&self.model, db).await?;
                        ::core::result::Result::Ok(#loaded { model: fresh, values: ((), ()) })
                    }
                }
            }
        });
        quote! {
            /// A record together with the relations the query loaded. It dereferences
            /// to the record; each loaded relation has an accessor. Name it through
            /// the model's module: `post::With<(post::author,)>`.
            #[doc(hidden)]
            #vis struct #loaded<L: #p::LoadSet<#model>> {
                model: #model,
                values: <L as #p::LoadSet<#model>>::Values,
            }

            impl<L: #p::LoadSet<#model>> ::core::clone::Clone for #loaded<L> {
                fn clone(&self) -> Self {
                    Self {
                        model: ::core::clone::Clone::clone(&self.model),
                        values: ::core::clone::Clone::clone(&self.values),
                    }
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::fmt::Debug for #loaded<L> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.debug_struct(#loaded_name)
                        .field("model", &self.model)
                        .field("loaded", &self.values)
                        .finish()
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::ops::Deref for #loaded<L> {
                type Target = #model;
                fn deref(&self) -> &#model {
                    &self.model
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::borrow::Borrow<#model> for #loaded<L> {
                fn borrow(&self) -> &#model {
                    &self.model
                }
            }

            impl<L: #p::LoadSet<#model>> #p::LazyReads for #loaded<L> {
                type Model = #model;
                fn __model(&self) -> &#model {
                    &self.model
                }
                fn __strict(&self) -> bool {
                    <L as #p::LoadSet<#model>>::strict_in(&self.values)
                }
            }

            const _: () = {
                use #p::serde::ser::SerializeMap as _;

                struct __Relations<'a, L: #module::__ser_set>(&'a <L as #p::LoadSet<#model>>::Values);

                impl<L: #module::__ser_set> #p::serde::Serialize for __Relations<'_, L> {
                    fn serialize<S: #p::serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> ::core::result::Result<S::Ok, S::Error> {
                        let mut map = serializer.serialize_map(::core::option::Option::None)?;
                        <L as #module::__ser_set>::__ser(self.0, &mut map)?;
                        map.end()
                    }
                }

                #[derive(#p::serde::Serialize)]
                #[serde(crate = #serde_crate)]
                struct __Flat<'a, M, R> {
                    #[serde(flatten)]
                    model: &'a M,
                    #[serde(flatten)]
                    relations: R,
                }

                /// The record's fields, then one field per loaded relation by its name.
                impl<L> #p::serde::Serialize for #loaded<L>
                where
                    L: #p::LoadSet<#model> + #module::__ser_set,
                    for<'__a> __Flat<'__a, #model, __Relations<'__a, L>>: #p::serde::Serialize,
                {
                    fn serialize<S: #p::serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> ::core::result::Result<S::Ok, S::Error> {
                        #p::serde::Serialize::serialize(
                            &__Flat { model: &self.model, relations: __Relations::<L>(&self.values) },
                            serializer,
                        )
                    }
                }
            };

            impl<L: #p::LoadSet<#model>> #loaded<L> {
                /// The record without its loaded relations.
                pub fn into_model(self) -> #model {
                    self.model
                }

                /// The record and what was loaded with it: one value per `with(..)`, nested as
                /// `(first, (second, ()))` in the order loaded (a row, an `Option` or a `Vec`, as
                /// the accessor returns it).
                pub fn into_parts(self) -> (#model, <L as #p::LoadSet<#model>>::Values) {
                    (self.model, self.values)
                }

                /// Whether the record is strict-loading (Rails `strict_loading?`, D1326): it
                /// came from a query marked `strict_loading()` or was marked itself.
                pub fn is_strict_loading(&self) -> bool {
                    <L as #p::LoadSet<#model>>::strict_in(&self.values)
                }

                /// This record marked `strict_loading` (Rails `strict_loading!`, D1326).
                #[must_use]
                pub fn strict_loading(self) -> #loaded<(#p::StrictMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record with strict loading switched off (Rails `strict_loading!(false)`, D2114).
                #[must_use]
                pub fn strict_loading_off(self) -> #loaded<(#p::LooseMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record in `strict_loading!(mode: :n_plus_one_only)` (D1907).
                #[must_use]
                pub fn strict_loading_n_plus_one(self) -> #p::NPlusOneRecord<Self> {
                    #p::NPlusOneRecord(self)
                }

                /// A query over the rows a relation reaches from this record (`Record::related`);
                /// a strict-loading record's query fails with `Error::StrictLoading` and sends
                /// nothing.
                pub fn related<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsIn<R>
                where
                    R: #p::Relation<Source = #model>,
                {
                    #p::related_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                /// [`Self::related`] without the target's default scope.
                pub fn related_unscoped<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsIn<R>
                where
                    R: #p::Relation<Source = #model>,
                {
                    #p::related_unscoped_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                /// [`Self::related`] of a `through` relation.
                pub fn related_through<R>(
                    &self,
                    relation: R,
                ) -> #p::Query<R::Target, R::Scope, #p::LazyLoads<R>>
                where
                    R: #p::ThroughScope<Source = #model, Card = #p::Many>,
                {
                    #p::related_through_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                #(#accessors)*
            }

            #reload_impl
        }
    }

    // -- polymorphic key and record enums --------------------------------------

    fn morph_enums(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let mut out = Vec::new();
        for field in self.fields {
            let FieldKind::Morph(morph) = &field.kind else {
                continue;
            };
            let key_enum = &morph.key_enum;
            let record_enum = &morph.record_enum;
            let module = &self.module;
            let nested_name = format_ident!("{}Nested", key_enum);
            let loaded_name = format_ident!("{}Loaded", key_enum);
            let key_variants = morph.targets.iter().map(|target| {
                let variant = &target.variant;
                let key_ty = morph.variant_ty(&p, target);
                quote! { #variant(#key_ty) }
            });
            let record_variants = morph.targets.iter().map(|target| {
                let variant = &target.variant;
                let ty = &target.ty;
                quote! { #variant(#ty) }
            });
            let conversions = morph
                .targets
                .iter()
                .filter(|_| !morph.no_from)
                .map(|target| {
                    let variant = &target.variant;
                    let ty = &target.ty;
                    quote! {
                        impl ::core::convert::From<<#ty as #p::Keyed>::Key> for #key_enum {
                            fn from(id: <#ty as #p::Keyed>::Key) -> Self {
                                #key_enum::#variant(id)
                            }
                        }
                    }
                });
            out.push(quote! {
                /// The record a polymorphic reference points at: the model and its key.
                #[derive(Clone, Debug, PartialEq, Eq, Hash)]
                #vis enum #key_enum {
                    #(#key_variants,)*
                }

                /// The loaded form of the reference: one variant per target model.
                #[derive(Clone, Debug, PartialEq)]
                #vis enum #record_enum {
                    #(#record_variants,)*
                }

                #[allow(unused_imports, reason = "a re-export for the caller: a binary that never names the nested or loaded form leaves it unused")]
                #vis use #module::{#nested_name, #loaded_name};

                #(#conversions)*

                impl #p::MorphView for #record_enum {
                    type View<'a> = &'a #record_enum;
                    fn view(&self) -> &#record_enum {
                        self
                    }
                }
            });
        }
        quote! { #(#out)* }
    }
}

// ---------------------------------------------------------------------------
// #[db_enum]

fn derive_row_impl(input: Tokens) -> Result<Tokens> {
    let item: syn::DeriveInput = syn::parse2(input)?;
    let syn::Data::Struct(data) = &item.data else {
        return Err(Error::new(
            item.ident.span(),
            "`#[derive(Row)]` reads a struct of named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(
            item.ident.span(),
            "`#[derive(Row)]` reads a struct of named fields; use a tuple type for positional rows",
        ));
    };
    let krate = quote!(::loco_orm);
    let name = &item.ident;
    let name_text = name.to_string();
    let mut reads = Vec::new();
    for field in &fields.named {
        // reason: `fields` is `Fields::Named`, whose fields all have an ident.
        let ident = field.ident.as_ref().expect("named field");
        let mut column = ident.unraw().to_string();
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("row")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    let lit: syn::LitStr = meta.value()?.parse()?;
                    column = lit.value();
                    Ok(())
                } else {
                    Err(meta.error("only `#[row(rename = \"column\")]` is supported"))
                }
            })?;
        }
        let ty = &field.ty;
        reads.push(quote_spanned! {ty.span()=>
            #ident: #krate::raw::read_named::<#ty>(row, #name_text, #column)?
        });
    }
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #krate::raw::FromRow for #name #ty_generics #where_clause {
            const NAME: &'static str = #name_text;
            fn __from_raw(row: &#krate::__private::Row) -> #krate::Result<Self> {
                ::core::result::Result::Ok(Self { #(#reads,)* })
            }
        }
    })
}

fn projection_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let mut krate = None;
    let mut model: Option<syn::Path> = None;
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    for meta in &metas {
        match meta {
            Meta::Path(path) if model.is_none() => model = Some(path.clone()),
            Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                krate = Some(crate_path(&pair.value)?);
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "`#[projection(Model)]` takes the model the columns belong to (and `crate = path`)",
                ));
            }
        }
    }
    let model = model.ok_or_else(|| {
        Error::new(
            Span::call_site(),
            "`#[projection(Model)]` needs the model the columns belong to",
        )
    })?;
    let mut item: ItemStruct = syn::parse2(input)?;
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new(
            item.ident.span(),
            "`#[projection(Model)]` is for a struct of named fields",
        ));
    };
    let krate = crate_tokens(krate.as_ref());
    let q = quote!(#krate::query);
    let mut nodes = Vec::new();
    let mut reads = Vec::new();
    let mut names = Vec::new();
    for field in &mut fields.named {
        // reason: `fields` is `Fields::Named`, whose fields all have an ident.
        let ident = field.ident.clone().expect("named field");
        names.push(ident.to_string());
        let mut expr: Option<Expr> = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut field.attrs) {
            if attr.path().is_ident("select") {
                expr = Some(attr.parse_args::<Expr>()?);
            } else {
                kept.push(attr);
            }
        }
        field.attrs = kept;
        let named = expr.is_some();
        let expr = expr.map_or_else(|| quote!(#model::#ident), |e| quote!(#e));
        let span = field.ty.span();
        if named {
            let label = ident.to_string();
            nodes.push(quote_spanned! {span=>
                #q::__projection_node_named::<#model, _, _>(#expr, #label, out);
            });
        } else {
            nodes.push(quote_spanned! {span=>
                #q::__projection_node::<#model, _, _>(#expr, out);
            });
        }
        reads.push(quote_spanned! {span=>
            #ident: #q::__projection_read::<#model, _, _>(#expr, row, index)?
        });
    }
    let name = &item.ident;
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();
    Ok(quote! {
        #item

        impl #impl_generics #name #ty_generics #where_clause {
            /// The attributes a row of this select carries, in select order (Rails
            /// `record.attributes.keys` of a custom select).
            pub const ATTRIBUTE_NAMES: &'static [&'static str] = &[#(#names),*];
        }

        impl #impl_generics #q::ProjectionOf<#model> for #name #ty_generics #where_clause {
            fn __nodes(out: &mut #q::ProjectionNodes) {
                #(#nodes)*
            }
            fn __decode(row: &#krate::__private::Row, index: &mut usize) -> #krate::Result<Self> {
                ::core::result::Result::Ok(Self { #(#reads,)* })
            }
        }
    })
}

/// One `on(Model::column, ..)` binding of a `#[db_enum]`: Rails' `enum :column, [..], prefix:, suffix:, scopes:,
/// instance_methods:` on the model that owns the column.
struct EnumBinding {
    model: syn::Path,
    column: syn::Ident,
    prefix: Option<String>,
    suffix: Option<String>,
    scopes: bool,
    instance_methods: bool,
}

/// `prefix = true` (the column's name), `prefix = "in"` (that text).
fn enum_affix(value: &Expr, column: &str) -> Result<Option<String>> {
    match value {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Bool(b) if b.value => Ok(Some(column.to_owned())),
            syn::Lit::Bool(_) => Ok(None),
            syn::Lit::Str(text) => Ok(Some(text.value())),
            _ => Err(Error::new(
                value.span(),
                "expected `true`, `false` or a string",
            )),
        },
        _ => Err(Error::new(
            value.span(),
            "expected `true`, `false` or a string",
        )),
    }
}

fn enum_binding(list: &syn::MetaList) -> Result<EnumBinding> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut iter = metas.iter();
    let Some(Meta::Path(target)) = iter.next() else {
        return Err(Error::new(
            list.span(),
            "`on(Model::column, ..)` starts with the column: `on(Book::status)`",
        ));
    };
    let mut segments: Vec<_> = target.segments.iter().cloned().collect();
    let Some(last) = segments.pop() else {
        return Err(Error::new(
            target.span(),
            "`on(Model::column)` names a column",
        ));
    };
    if segments.is_empty() {
        return Err(Error::new(
            target.span(),
            "`on(Model::column)` names a model and a column",
        ));
    }
    let model = syn::Path {
        leading_colon: target.leading_colon,
        segments: segments.into_iter().collect(),
    };
    let column = last.ident;
    let column_text = column.unraw().to_string();
    let mut out = EnumBinding {
        model,
        column,
        prefix: None,
        suffix: None,
        scopes: true,
        instance_methods: true,
    };
    for meta in iter {
        match meta {
            Meta::NameValue(pair) if pair.path.is_ident("prefix") => {
                out.prefix = enum_affix(&pair.value, &column_text)?;
            }
            Meta::NameValue(pair) if pair.path.is_ident("suffix") => {
                out.suffix = enum_affix(&pair.value, &column_text)?;
            }
            Meta::NameValue(pair) if pair.path.is_ident("scopes") => {
                out.scopes = !matches!(&pair.value, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Bool(b) if !b.value));
            }
            Meta::NameValue(pair) if pair.path.is_ident("instance_methods") => {
                out.instance_methods = !matches!(&pair.value, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Bool(b) if !b.value));
            }
            other => {
                return Err(Error::new(
                    other.span(),
                    "`on(..)` takes `prefix = true | \"text\"`, `suffix = true | \"text\"`, `scopes = false` and `instance_methods = false`",
                ));
            }
        }
    }
    Ok(out)
}

/// Rails' `detect_enum_conflict!`: the value names that would shadow what a model or its queries already answer to.
const RESERVED_CLASS_METHODS: &[(&str, &str)] = &[
    ("new", "Loco"),
    ("public", "Loco"),
    ("private", "Loco"),
    ("protected", "Loco"),
    ("name", "Loco"),
    ("superclass", "Loco"),
    ("query", "Loco"),
    ("find", "Loco"),
    ("filter", "Loco"),
    ("records", "Query"),
    ("to_ary", "Query"),
    ("scope_for_create", "Query"),
];
const RESERVED_INSTANCE_METHODS: &[&str] = &["id", "valid", "save", "change", "reload", "delete"];
/// Enum (column) names Rails refuses: `columns`, `logger` and `attributes` are methods of every model.
const RESERVED_ENUM_NAMES: &[(&str, bool)] =
    &[("column", true), ("logger", false), ("attributes", false)];

/// The scopes, predicates and bang setters Rails' `enum` generates for one bound column.
fn enum_methods(
    binding: &EnumBinding,
    enum_name: &syn::Ident,
    variants: &[syn::Ident],
    method_names: &[Option<String>],
    krate: &Tokens,
) -> Result<Tokens> {
    let model = &binding.model;
    let column = &binding.column;
    let model_text = model
        .segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default();
    let column_text = column.unraw().to_string();
    let conflict = |what: &str, kind: &str, method: &str, source: &str, span: proc_macro2::Span| {
        Error::new(
            span,
            format!(
                "You tried to define an enum named \"{what}\" on the model \"{model_text}\", but this will generate {kind} method \"{method}\", which is already defined by {source}."
            ),
        )
    };
    for (reserved, class) in RESERVED_ENUM_NAMES {
        if column_text == *reserved {
            let (kind, method) = if *class {
                ("a class", format!("{reserved}s"))
            } else {
                ("an instance", (*reserved).to_owned())
            };
            return Err(conflict(&column_text, kind, &method, "Loco", column.span()));
        }
    }
    for (variant, given) in variants.iter().zip(method_names) {
        let value = given
            .clone()
            .unwrap_or_else(|| snake_case(&variant.unraw().to_string()));
        if binding.scopes
            && binding.prefix.is_none()
            && binding.suffix.is_none()
            && let Some((_, source)) = RESERVED_CLASS_METHODS.iter().find(|(m, _)| *m == value)
        {
            return Err(conflict(
                &column_text,
                "a class",
                &value,
                source,
                variant.span(),
            ));
        }
        if binding.instance_methods
            && binding.prefix.is_none()
            && binding.suffix.is_none()
            && RESERVED_INSTANCE_METHODS.contains(&value.as_str())
        {
            return Err(conflict(
                &column_text,
                "an instance",
                &value,
                "Loco",
                variant.span(),
            ));
        }
    }
    let names: Vec<String> = variants
        .iter()
        .zip(method_names)
        .map(|(v, given)| {
            format!(
                "{}{}{}",
                binding
                    .prefix
                    .as_ref()
                    .map_or(String::new(), |p| format!("{p}_")),
                given
                    .clone()
                    .unwrap_or_else(|| snake_case(&v.unraw().to_string())),
                binding
                    .suffix
                    .as_ref()
                    .map_or(String::new(), |s| format!("_{s}")),
            )
        })
        .collect();
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for (variant, name) in variants.iter().zip(&names) {
        if binding.scopes {
            let positive = syn::Ident::new(name, variant.span());
            items.push(quote! {
                /// The rows whose column holds this value (Rails' generated scope).
                #[allow(non_snake_case)]
                pub fn #positive() -> #krate::Query<#model> {
                    <#model as #krate::Model>::query()
                        .filter(#model::#column.eq(#enum_name::#variant))
                }
            });
            let negative_name = format!("not_{name}");
            if names.contains(&negative_name) {
                // Rails logs the clash and keeps the declared value's scope.
                warnings.push(format!(
                    "Enum element '{negative_name}' in {model_text} uses the prefix 'not_'. This has caused a conflict with auto generated negative scopes. Avoid using enum elements starting with 'not' where the positive form is also an element."
                ));
            } else {
                let negative = syn::Ident::new(&negative_name, variant.span());
                items.push(quote! {
                    /// The rows whose column holds anything else (Rails' generated `not_` scope).
                    #[allow(non_snake_case)]
                    pub fn #negative() -> #krate::Query<#model> {
                        <#model as #krate::Model>::query()
                            .filter(#model::#column.ne(#enum_name::#variant))
                    }
                });
            }
        }
        if binding.instance_methods {
            let predicate = syn::Ident::new(&format!("is_{name}"), variant.span());
            let setter = syn::Ident::new(&format!("set_{name}"), variant.span());
            items.push(quote! {
                /// Whether the column holds this value (Rails' generated predicate).
                #[allow(non_snake_case)]
                pub fn #predicate(&self) -> bool {
                    #krate::__private::EnumHolds::holds(&self.#column, &#enum_name::#variant)
                }
                /// Store this value and return the saved row (Rails' generated bang setter).
                #[allow(non_snake_case)]
                pub async fn #setter<X>(&self, db: &X) -> #krate::Result<#model>
                where
                    X: #krate::Executor + #krate::__private::Suits<<#model as #krate::Model>::Write>,
                {
                    <#model as #krate::__private::Record>::change(self)
                        .#column(#enum_name::#variant)
                        .update(db)
                        .await
                }
            });
        }
    }
    let warnings_fn = syn::Ident::new(&format!("{}_enum_warnings", column.unraw()), column.span());
    Ok(quote! {
        impl #model {
            #(#items)*
            /// What Rails logs when the enum's values clash with the generated negative scopes.
            pub fn #warnings_fn() -> ::std::vec::Vec<&'static str> {
                ::std::vec![#(#warnings),*]
            }
        }
    })
}

fn db_enum_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    // The Rails keys of the enum (`EnumLabels`): the stored text for a text or native enum, the
    // `snake_case` variant name for an integer or float one.
    let item: ItemEnum = syn::parse2(input)?;
    let mut by_name = false;
    let mut krate_path = None;
    let mut bindings = Vec::new();
    let mut kept = Vec::new();
    if !args.is_empty() {
        for meta in
            syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?
        {
            match &meta {
                Meta::List(list) if list.path.is_ident("on") => {
                    bindings.push(enum_binding(list)?);
                    continue;
                }
                Meta::Path(path) if path.is_ident("int") || path.is_ident("float") => {
                    by_name = true
                }
                Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                    krate_path = Some(crate_path(&pair.value)?);
                }
                _ => {}
            }
            kept.push(meta);
        }
    }
    let args = quote!(#(#kept),*);
    // `#[method_name("American_Bobtail")]`: the name Rails' enum methods carry for a value whose key is not an identifier.
    let mut stripped = item.clone();
    let mut method_names: Vec<Option<String>> = Vec::new();
    for variant in &mut stripped.variants {
        let mut given = None;
        for attr in &variant.attrs {
            if attr.path().is_ident("method_name") {
                let lit: syn::LitStr = attr.parse_args()?;
                given = Some(lit.value());
            }
        }
        variant.attrs.retain(|a| !a.path().is_ident("method_name"));
        method_names.push(given);
    }
    let core = db_enum_core(args, stripped.to_token_stream())?;
    let krate = crate_tokens(krate_path.as_ref());
    let name = &item.ident;
    let mut idents = Vec::new();
    let mut labels = Vec::new();
    for variant in &item.variants {
        let mut text = None;
        let mut renamed = None;
        for attr in &variant.attrs {
            if !by_name && attr.path().is_ident("stored") {
                let lit: syn::LitStr = attr.parse_args()?;
                text = Some(lit.value());
            }
            if !by_name && attr.path().is_ident("label") {
                let lit: syn::LitStr = attr.parse_args()?;
                renamed = Some(lit.value());
            }
        }
        let text = renamed.or(text);
        idents.push(variant.ident.clone());
        labels.push(text.unwrap_or_else(|| snake_case(&variant.ident.to_string())));
    }
    let methods: Vec<Tokens> = bindings
        .iter()
        .map(|binding| enum_methods(binding, name, &idents, &method_names, &krate))
        .collect::<Result<_>>()?;
    Ok(quote! {
        #core
        #(#methods)*
        impl #krate::__private::EnumLabels for #name {
            const LABELS: &'static [&'static str] = &[#(#labels),*];
            fn label(&self) -> &'static str {
                match self { #(#name::#idents => #labels,)* }
            }
            fn from_label(label: &str) -> ::core::option::Option<Self> {
                match label {
                    #(#labels => ::core::option::Option::Some(#name::#idents),)*
                    _ => ::core::option::Option::None,
                }
            }
        }
    })
}

fn db_enum_core(args: Tokens, input: Tokens) -> Result<Tokens> {
    let mut krate = None;
    let mut int = false;
    let mut float = false;
    let mut native: Option<syn::LitStr> = None;
    if !args.is_empty() {
        let metas =
            syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
        for meta in &metas {
            match meta {
                Meta::Path(path) if path.is_ident("text") => {}
                Meta::Path(path) if path.is_ident("int") => int = true,
                Meta::Path(path) if path.is_ident("float") => float = true,
                Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                    krate = Some(crate_path(&pair.value)?);
                }
                // `native = "mood"`: a PostgreSQL `CREATE TYPE mood AS ENUM` column (D782).
                Meta::NameValue(pair) if pair.path.is_ident("native") => {
                    native = Some(syn::parse2(pair.value.to_token_stream())?);
                }
                _ => {
                    return Err(Error::new(
                        meta.span(),
                        "only `#[db_enum(text)]`, `#[db_enum(int)]`, `#[db_enum(float)]`, `#[db_enum(native = \"type_name\")]` (and `crate = path`) are supported",
                    ));
                }
            }
        }
    }
    let mut item: ItemEnum = syn::parse2(input)?;
    let krate = crate_tokens(krate.as_ref());
    let p = quote!(#krate::__private);
    let name = item.ident.clone();
    let name = &name;
    let name_text = name.to_string();
    if int {
        return db_enum_int(&item, &p);
    }
    if float {
        return db_enum_float(item, &p);
    }
    let mut variants = Vec::new();
    let mut stored = Vec::new();
    // `#[also("Legacy")]`: another text that reads as this variant (Rails' `find_sti_class` override mapping a stored name to a
    // class); it is never written (D1872).
    let mut also_text: Vec<String> = Vec::new();
    let mut also_variant: Vec<syn::Ident> = Vec::new();
    for variant in &mut item.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum]` variants cannot hold data",
            ));
        }
        // `#[stored("Firm")]` names the text of a variant that is not its `snake_case`
        // name: a Rails STI class name, say (D116).
        let mut text = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut variant.attrs) {
            if attr.path().is_ident("stored") {
                let lit: syn::LitStr = attr.parse_args()?;
                text = Some(lit.value());
            } else if attr.path().is_ident("label") {
                // `#[label("red")]`: the Rails key of the variant (read by `EnumLabels`), not the stored text.
                let _: syn::LitStr = attr.parse_args()?;
            } else if attr.path().is_ident("also") {
                let lit: syn::LitStr = attr.parse_args()?;
                also_text.push(lit.value());
                also_variant.push(variant.ident.clone());
            } else {
                kept.push(attr);
            }
        }
        variant.attrs = kept;
        variants.push(variant.ident.clone());
        stored.push(text.unwrap_or_else(|| snake_case(&variant.ident.to_string())));
    }
    let (logical, to_bind, from_text, label) = match &native {
        Some(ty) => (
            quote!(#p::LogicalType::Enum(#ty)),
            quote!(#p::Bind::Enum(#ty, ::std::string::String::from(#p::DbEnum::as_db(self)))),
            quote!(#p::Bind::Text(text) | #p::Bind::Enum(_, text)),
            quote!(row.get_enum_label(index)?),
        ),
        None => (
            quote!(#p::LogicalType::Text),
            quote!(#p::Bind::Text(::std::string::String::from(#p::DbEnum::as_db(self)))),
            quote!(#p::Bind::Text(text)),
            quote!(row.get_string(index)?),
        ),
    };
    // A native enum is also an array element: `Vec<Mood>` is `mood[]` (D783).
    let array_item = native.as_ref().map(|ty| {
        quote! {
            impl #p::ArrayItem for #name {
                const ELEMENT: #p::Element = #p::Element::Enum(#ty, ::core::concat!(#ty, "[]"));
                fn decode_array(
                    row: &#p::Row,
                    index: usize,
                ) -> #p::Result<::core::option::Option<::std::vec::Vec<Self>>> {
                    let Some(items) = row.get_array_nullable(index, <Self as #p::ArrayItem>::ELEMENT)? else {
                        return ::core::result::Result::Ok(::core::option::Option::None);
                    };
                    let mut out = ::std::vec::Vec::with_capacity(items.len());
                    for item in items {
                        match item.as_ref().and_then(<Self as #p::SqlType>::from_bind) {
                            ::core::option::Option::Some(value) => out.push(value),
                            ::core::option::Option::None => {
                                return ::core::result::Result::Err(#p::Error::Decode {
                                    model: "",
                                    column: ::std::format!("#{}", index),
                                    message: ::std::format!("not a value of `{}`", #name_text),
                                })
                            }
                        }
                    }
                    ::core::result::Result::Ok(::core::option::Option::Some(out))
                }
            }
        }
    });
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        #array_item

        impl #p::DbEnum for #name {
            const VALUES: &'static [&'static str] = &[#(#stored,)*];
            fn as_db(&self) -> &'static str {
                match self {
                    #(#name::#variants => #stored,)*
                }
            }
            fn from_db(value: &str) -> ::core::option::Option<Self> {
                match value {
                    #(#stored => ::core::option::Option::Some(#name::#variants),)*
                    #(#also_text => ::core::option::Option::Some(#name::#also_variant),)*
                    _ => ::core::option::Option::None,
                }
            }
        }

        impl #p::SqlType for #name {
            fn decode_optional(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                #p::unknown_enum_is_null(<Self as #p::SqlType>::decode(row, index))
            }
            const LOGICAL: #p::LogicalType = #logical;
            fn to_bind(&self) -> #p::Bind {
                #to_bind
            }
            fn from_bind(bind: &#p::Bind) -> ::core::option::Option<Self> {
                match bind {
                    #from_text => <#name as #p::DbEnum>::from_db(text),
                    _ => ::core::option::Option::None,
                }
            }
            fn decode(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                match #label {
                    ::core::option::Option::None => {
                        ::core::result::Result::Ok(::core::option::Option::None)
                    }
                    ::core::option::Option::Some(text) => {
                        match <#name as #p::DbEnum>::from_db(&text) {
                            ::core::option::Option::Some(value) => {
                                ::core::result::Result::Ok(::core::option::Option::Some(value))
                            }
                            ::core::option::Option::None => {
                                ::core::result::Result::Err(#p::Error::Decode {
                                    model: "",
                                    column: ::std::format!("#{}", index),
                                    message: ::std::format!(
                                        "`{}` is not a value of `{}`", text, #name_text
                                    ),
                                })
                            }
                        }
                    }
                }
            }
        }

        impl<X, T> #p::Present<X, T> for #name {}
        impl<X: #p::IntoExpr<Type = #name>> #p::Operand<X, #name> for #name {
            type Out = X::Scope;
            type Null = #p::NotNull;
            fn operand_node(self) -> #p::Fragment {
                #p::Fragment::from(#p::SqlType::to_bind(&self))
            }
        }

        impl<X> #p::Value<X, #name> for #name {
            fn into_bind(self) -> #p::Bind {
                #p::SqlType::to_bind(&self)
            }
        }
    })
}

/// `#[db_enum(int)]`: a unit-variant enum stored in an integer column. Every variant names
/// its stored integer as its discriminant (`Reading = 2`), like Rails' `enum :x, { reading: 2 }`.
fn db_enum_int(item: &ItemEnum, p: &Tokens) -> Result<Tokens> {
    let name = &item.ident;
    let name_text = name.to_string();
    let mut variants = Vec::new();
    let mut values: Vec<i32> = Vec::new();
    for variant in &item.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(int)]` variants cannot hold data",
            ));
        }
        let Some((_, expr)) = &variant.discriminant else {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(int)]` needs an explicit discriminant on every variant: `Reading = 2`",
            ));
        };
        let value = int_discriminant(expr)?;
        if values.contains(&value) {
            return Err(Error::new(
                expr.span(),
                format!("the stored integer {value} is used by two variants"),
            ));
        }
        values.push(value);
        variants.push(variant.ident.clone());
    }
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        impl #p::DbIntEnum for #name {
            const VALUES: &'static [i32] = &[#(#values,)*];
            fn as_int(&self) -> i32 {
                match self {
                    #(#name::#variants => #values,)*
                }
            }
            fn from_int(value: i32) -> ::core::option::Option<Self> {
                match value {
                    #(#values => ::core::option::Option::Some(#name::#variants),)*
                    _ => ::core::option::Option::None,
                }
            }
        }

        impl #p::SqlType for #name {
            fn decode_optional(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                #p::unknown_enum_is_null(<Self as #p::SqlType>::decode(row, index))
            }
            const LOGICAL: #p::LogicalType = #p::LogicalType::Integer;
            fn to_bind(&self) -> #p::Bind {
                #p::Bind::I32(#p::DbIntEnum::as_int(self))
            }
            fn from_bind(bind: &#p::Bind) -> ::core::option::Option<Self> {
                match bind {
                    #p::Bind::I32(value) => <#name as #p::DbIntEnum>::from_int(*value),
                    _ => ::core::option::Option::None,
                }
            }
            fn decode(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                match row.get_i32(index)? {
                    ::core::option::Option::None => {
                        ::core::result::Result::Ok(::core::option::Option::None)
                    }
                    ::core::option::Option::Some(stored) => {
                        match <#name as #p::DbIntEnum>::from_int(stored) {
                            ::core::option::Option::Some(value) => {
                                ::core::result::Result::Ok(::core::option::Option::Some(value))
                            }
                            ::core::option::Option::None => {
                                ::core::result::Result::Err(#p::Error::Decode {
                                    model: "",
                                    column: ::std::format!("#{}", index),
                                    message: ::std::format!(
                                        "`{}` is not a value of `{}`", stored, #name_text
                                    ),
                                })
                            }
                        }
                    }
                }
            }
        }

        impl<X, T> #p::Present<X, T> for #name {}
        impl<X: #p::IntoExpr<Type = #name>> #p::Operand<X, #name> for #name {
            type Out = X::Scope;
            type Null = #p::NotNull;
            fn operand_node(self) -> #p::Fragment {
                #p::Fragment::from(#p::SqlType::to_bind(&self))
            }
        }

        impl<X> #p::Value<X, #name> for #name {
            fn into_bind(self) -> #p::Bind {
                #p::SqlType::to_bind(&self)
            }
        }
    })
}

/// `#[db_enum(float)]`: a unit-variant enum stored in a float column. Every variant names its
/// stored value with `#[stored(0.5)]`, like Rails' `enum :rating, { medium: 0.5 }`.
fn db_enum_float(mut item: ItemEnum, p: &Tokens) -> Result<Tokens> {
    let name = item.ident.clone();
    let name = &name;
    let name_text = name.to_string();
    let mut variants = Vec::new();
    let mut values: Vec<f64> = Vec::new();
    for variant in &mut item.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(float)]` variants cannot hold data",
            ));
        }
        let mut value = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut variant.attrs) {
            if attr.path().is_ident("stored") {
                let expr: Expr = attr.parse_args()?;
                value = Some(float_literal(&expr)?);
            } else {
                kept.push(attr);
            }
        }
        variant.attrs = kept;
        let Some(value) = value else {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(float)]` needs `#[stored(0.5)]` on every variant",
            ));
        };
        if values.contains(&value) {
            return Err(Error::new(
                variant.span(),
                format!("the stored float {value} is used by two variants"),
            ));
        }
        values.push(value);
        variants.push(variant.ident.clone());
    }
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        impl #p::DbFloatEnum for #name {
            const VALUES: &'static [f64] = &[#(#values,)*];
            fn as_float(&self) -> f64 {
                match self {
                    #(#name::#variants => #values,)*
                }
            }
            fn from_float(value: f64) -> ::core::option::Option<Self> {
                #(if value == #values { return ::core::option::Option::Some(#name::#variants); })*
                ::core::option::Option::None
            }
        }

        impl #p::SqlType for #name {
            fn decode_optional(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                #p::unknown_enum_is_null(<Self as #p::SqlType>::decode(row, index))
            }
            const LOGICAL: #p::LogicalType = #p::LogicalType::Double;
            fn to_bind(&self) -> #p::Bind {
                #p::Bind::F64(#p::DbFloatEnum::as_float(self))
            }
            fn from_bind(bind: &#p::Bind) -> ::core::option::Option<Self> {
                match bind {
                    #p::Bind::F64(value) => <#name as #p::DbFloatEnum>::from_float(*value),
                    _ => ::core::option::Option::None,
                }
            }
            fn decode(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                match row.get_f64(index)? {
                    ::core::option::Option::None => {
                        ::core::result::Result::Ok(::core::option::Option::None)
                    }
                    ::core::option::Option::Some(stored) => {
                        match <#name as #p::DbFloatEnum>::from_float(stored) {
                            ::core::option::Option::Some(value) => {
                                ::core::result::Result::Ok(::core::option::Option::Some(value))
                            }
                            ::core::option::Option::None => {
                                ::core::result::Result::Err(#p::Error::Decode {
                                    model: "",
                                    column: ::std::format!("#{}", index),
                                    message: ::std::format!(
                                        "`{}` is not a value of `{}`", stored, #name_text
                                    ),
                                })
                            }
                        }
                    }
                }
            }
        }

        impl<X, T> #p::Present<X, T> for #name {}
        impl<X: #p::IntoExpr<Type = #name>> #p::Operand<X, #name> for #name {
            type Out = X::Scope;
            type Null = #p::NotNull;
            fn operand_node(self) -> #p::Fragment {
                #p::Fragment::from(#p::SqlType::to_bind(&self))
            }
        }

        impl<X> #p::Value<X, #name> for #name {
            fn into_bind(self) -> #p::Bind {
                #p::SqlType::to_bind(&self)
            }
        }
    })
}

/// The `f64` of a float literal, optionally negative (`#[stored(-0.5)]`).
fn float_literal(expr: &Expr) -> Result<f64> {
    let bad = || {
        Error::new(
            expr.span(),
            "a `#[db_enum(float)]` stored value is a float literal: `#[stored(0.5)]`",
        )
    };
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Float(float) => float.base10_parse::<f64>().map_err(|_| bad()),
            _ => Err(bad()),
        },
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
            float_literal(&unary.expr).map(|v| -v)
        }
        _ => Err(bad()),
    }
}

/// The `i32` of an integer literal discriminant, optionally negative.
fn int_discriminant(expr: &Expr) -> Result<i32> {
    let bad = || {
        Error::new(
            expr.span(),
            "a `#[db_enum(int)]` discriminant is an integer literal that fits `i32`: `Reading = 2`",
        )
    };
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(int) => int.base10_parse::<i32>().map_err(|_| bad()),
            _ => Err(bad()),
        },
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => match &*unary.expr {
            Expr::Lit(lit) => match &lit.lit {
                syn::Lit::Int(int) => int
                    .base10_parse::<i64>()
                    .ok()
                    .and_then(|v| i32::try_from(-v).ok())
                    .ok_or_else(bad),
                _ => Err(bad()),
            },
            _ => Err(bad()),
        },
        _ => Err(bad()),
    }
}

fn sti_enum_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    let (mut base, mut kind, mut column, mut krate) = (None, None, None, None);
    for meta in &metas {
        if let Meta::NameValue(pair) = meta
            && let Expr::Path(path) = &pair.value
        {
            if pair.path.is_ident("crate") {
                krate = Some(path.path.clone());
                continue;
            } else if pair.path.is_ident("base") {
                base = Some(path.path.clone());
                continue;
            } else if pair.path.is_ident("kind") {
                kind = Some(path.path.clone());
                continue;
            } else if pair.path.is_ident("column") {
                column = path.path.get_ident().cloned();
                continue;
            }
        }
        return Err(Error::new(
            meta.span(),
            "expected `base = Model`, `kind = KindEnum`, `column = field`",
        ));
    }
    let (Some(base), Some(kind), Some(column)) = (base, kind, column) else {
        return Err(Error::new(
            Span::call_site(),
            "`#[sti_enum(base = Model, kind = KindEnum, column = field)]`",
        ));
    };
    let mut item: ItemEnum = syn::parse2(input)?;
    let krate = crate_tokens(krate.as_ref());
    let p = quote!(#krate::__private);
    let name = item.ident.clone();
    let name_text = name.to_string();
    let mut arms = Vec::new();
    let mut kinds = Vec::new();
    let mut base_arm = None;
    let mut vs = Vec::new();
    for variant in &mut item.variants {
        let Fields::Unnamed(fields) = &variant.fields else {
            return Err(Error::new(
                variant.span(),
                "each variant holds one model: `Firm(Firm)`",
            ));
        };
        if fields.unnamed.len() != 1 {
            return Err(Error::new(
                variant.span(),
                "each variant holds one model: `Firm(Firm)`",
            ));
        }
        let model = fields.unnamed[0].ty.clone();
        let v = variant.ident.clone();
        vs.push(v.clone());
        let is_base = variant.attrs.iter().any(|a| a.path().is_ident("base"));
        variant.attrs.retain(|a| !a.path().is_ident("base"));
        if is_base {
            base_arm = Some(quote! {
                ::core::option::Option::None => ::core::result::Result::Ok(#name::#v(__row)),
            });
            kinds.push(quote! { #name::#v(_) => ::core::option::Option::None });
        } else {
            arms.push(quote! {
                ::core::option::Option::Some(#kind::#v) => {
                    ::core::result::Result::Ok(#name::#v(#p::Model::becomes::<#model>(&__row)?))
                }
            });
            kinds.push(quote! { #name::#v(_) => ::core::option::Option::Some(#kind::#v) });
        }
    }
    let base_arm = base_arm.unwrap_or_else(|| {
        quote! {
            ::core::option::Option::None => ::core::result::Result::Err(#p::Error::Decode {
                model: <#base as #p::Model>::NAME,
                column: ::std::string::String::from(::core::stringify!(#column)),
                message: ::std::string::String::from(
                    "NULL where a subtype of the family is required",
                ),
            }),
        }
    });
    Ok(quote! {
        #[derive(Clone, Debug)]
        #item

        impl #name {
            /// The family member a base row is: its subtype's model, by the discriminator.
            pub fn from_base(__row: #base) -> #p::Result<Self> {
                match __row.#column {
                    #base_arm
                    #(#arms)*
                    #[allow(unreachable_patterns)]
                    ::core::option::Option::Some(__other) => ::core::result::Result::Err(#p::Error::Decode {
                        model: #name_text,
                        column: ::std::string::String::from(::core::stringify!(#column)),
                        message: ::std::format!(
                            "`{:?}` has no variant in `{}`",
                            __other,
                            #name_text
                        ),
                    }),
                }
            }

            /// The discriminator value of this member (`None` for the base variant).
            pub const fn kind(&self) -> ::core::option::Option<#kind> {
                match self {
                    #(#kinds,)*
                }
            }

            /// Every row of the query, each as its subtype. An unknown discriminator is
            /// `Error::Decode`.
            pub async fn all<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::vec::Vec<Self>> {
                let mut __out = ::std::vec::Vec::new();
                for __row in __query.all(__db).await? {
                    __out.push(Self::from_base(__row)?);
                }
                ::core::result::Result::Ok(__out)
            }

            /// Rails' `inspect` of the record: its own subtype's text (`#<SpecialPost id: 2, ..>`).
            #[must_use]
            pub fn inspect(&self) -> ::std::string::String {
                match self {
                    #(#name::#vs(__r) => #p::Model::inspect(__r),)*
                }
            }

            /// Ruby's `PP.pp` of the record, as its own subtype.
            #[must_use]
            pub fn pretty_print(&self) -> ::std::string::String {
                match self {
                    #(#name::#vs(__r) => #p::Model::pretty_print(__r),)*
                }
            }

            /// Rails' `Relation#inspect` of the query, each row as its subtype
            /// (`Query::inspect`).
            pub async fn inspect_query<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::string::String> {
                let __rows = Self::all(__query.for_inspect("loading for inspect"), __db).await?;
                ::core::result::Result::Ok(#p::relation_text(
                    __rows.iter().map(Self::inspect).collect(),
                ))
            }

            /// Ruby's `PP.pp` of the query, each row as its subtype (`Query::pretty_print`).
            pub async fn pretty_print_query<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::string::String> {
                let __rows = Self::all(__query.for_inspect("loading for pp"), __db).await?;
                ::core::result::Result::Ok(#p::relation_pretty(
                    __rows
                        .iter()
                        .map(|__r| #p::InspectEntry::Record(match __r {
                            #(#name::#vs(__m) => #p::Model::__pretty_at(__m, 1),)*
                        }))
                        .collect(),
                ))
            }

            /// The row with this key, as its subtype.
            pub async fn find<E: #p::Executor>(
                __key: impl ::core::convert::Into<<#base as #p::Keyed>::Key>,
                __db: &E,
            ) -> #p::Result<Self> {
                Self::from_base(#p::Query::<#base>::new().find(__key, __db).await?)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(args: &str, item: &str) -> String {
        let args: Tokens = args.parse().unwrap();
        let item: Tokens = item.parse().unwrap();
        model_impl(args, item).unwrap().to_string()
    }

    const POST: &str = "pub struct Post { pub id: Id<Post>, \
        #[column(generate = Uuid::new_v4)] pub pid: Uuid, \
        #[validate(email, length(min = 1, message = \"x\"))] pub title: String }";

    /// `#[model(crate = ..)]`: the generated code names the ORM only through the given path.
    #[test]
    fn crate_path_replaces_every_loco_orm() {
        let out = expand("crate = my_reexport::orm", POST);
        assert!(!out.contains("loco_orm"), "{out}");
        assert!(out.contains("my_reexport :: orm"));
        let default = expand("", POST);
        assert!(default.contains(":: loco_orm"));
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
