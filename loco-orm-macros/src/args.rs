//! `#[model(..)]` arguments: `ModelArgs` and its parsers.

use crate::{
    context_variants, quote, Error, Expr, ExprLit, Ident, Lit, Meta, Punctuated, Result, Span,
    Spanned, Token, Tokens,
};

#[derive(Default)]
pub struct ModelArgs {
    pub(crate) table: Option<String>,
    /// `#[model(view)]`: read-only; keyed only by an explicit `#[primary_key]`.
    pub(crate) view: bool,
    /// `#[model(primary_key = none)]`: a writable table without a key.
    pub(crate) keyless: bool,
    /// `primary_key = (a, b)`: the fields of a composite primary key, in key order.
    pub(crate) composite: Vec<Ident>,
    /// `query_constraints = (a, b)`: the fields a row is addressed by for `update`, `reload`,
    /// `delete` and `destroy` when that is not its key.
    pub(crate) constraints: Vec<Ident>,
    /// `#[model(callbacks)]`: the application provides `impl Callbacks for Model`.
    pub(crate) callbacks: bool,
    /// `#[model(inspect)]`: the application provides `impl Inspect for Model`.
    pub(crate) inspect: bool,
    /// `#[model(wire)]`: the record can be rebuilt from named column values (`Model::__from_named`), as the wire
    /// formats (`MessagePack`, Rails' YAML) need.
    pub(crate) wire: bool,
    /// `#[model(enumerate_columns)]`: `to_sql` lists every column, not `"table".*` (Rails
    /// `enumerate_columns_in_select_statements`).
    pub(crate) enumerate_columns: bool,
    /// `#[model(select_star)]`: a read selects `"table".*`, and a column the table no longer has
    /// reads as NULL (Rails' cached columns after `remove_column`).
    pub(crate) select_star: bool,
    /// `#[model(alias_attribute(new_name = "name"))]`: Rails `alias_attribute :new_name, :name`.
    pub(crate) aliases: Vec<(String, String)>,
    /// Where each of `aliases` names its attribute.
    pub(crate) alias_spans: Vec<proc_macro2::Span>,
    /// `#[model(table_prefix = "..", table_suffix = "..", singular)]`: Rails `table_name_prefix`,
    /// `table_name_suffix` and `pluralize_table_names = false`, fixed at the macro. They shape the
    /// derived table name only; an explicit `table_name = ".."` is used as written.
    pub(crate) table_prefix: Option<String>,
    pub(crate) table_suffix: Option<String>,
    pub(crate) singular: bool,
    /// The path of the ORM crate (`crate = loco_rs::orm`), `::loco_orm` when not given.
    pub(crate) krate: Option<syn::Path>,
    /// `#[model(default_scope = f)]` and `default_scope_all_queries = f`, in the order
    /// written; the flag is `all_queries`.
    pub(crate) scopes: Vec<(Expr, bool)>,
    /// `#[model(default_load = [a, b])]`: relations every `Model::query()` loads.
    pub(crate) default_load: Vec<Ident>,
    /// `#[model(default_eager_load = [a, b])]`: relations every `Model::query()` reads from its own
    /// statement's `LEFT JOIN` (Rails `default_scope { includes(..).references(..) }`).
    pub(crate) default_eager: Vec<Ident>,
    /// `#[model(strict_loading_by_default)]`, `= true` or `= false` (Rails `self.strict_loading_by_default = ..`).
    pub(crate) strict_by_default: Option<bool>,
    /// `#[model(lock_optimistically = false)]` (Rails `self.lock_optimistically = false`): the
    /// `#[lock_version]` field is a plain column.
    pub(crate) lock_off: bool,
    /// `#[model(strict_loading_mode = "n_plus_one_only")]` (Rails `self.strict_loading_mode`).
    pub(crate) n_plus_one: bool,
    /// `#[model(params)]`: generate `<Model>Params`, the serde shape nested attributes take.
    pub(crate) params: bool,
    /// `#[model(destroy_async_batch_size = 100)]`: how many children one `destroy_async` job of this owner
    /// takes (Rails `destroy_association_async_batch_size`).
    pub(crate) destroy_async_batch_size: Option<usize>,
    /// `#[model(join_hooks)]`: a keyless join model runs `JoinHooks::after_destroy` on each row an association removes.
    pub(crate) join_hooks: bool,
    /// `#[model(implicit_order_column = [a, b])]` / `[a, none]`: the columns `first` and `last`
    /// order by before the key; a trailing `none` leaves the key out.
    pub(crate) implicit: Vec<Ident>,
    pub(crate) implicit_only: bool,
    /// `#[model(record_timestamps = false)]`: the managed timestamps are not set unless a write asks.
    pub(crate) no_record_timestamps: bool,
    /// `#[model(database = "name")]`: the base (database) this model's queries route to.
    pub(crate) database: Option<String>,
    /// `#[model(timestamps)]`: injects `created_at` / `updated_at` unless listed.
    pub(crate) timestamps: bool,
    /// `#[model(validate = f)]` / `validate(with = f, on = ..)`: model-level validators in
    /// the order written, each with the contexts it runs in (empty: every context).
    pub(crate) validators: Vec<ModelCheck>,
    /// `#[model(contexts = [publish, archive])]`: contexts no rule names, for callbacks.
    pub(crate) contexts: Vec<Ident>,
    /// `#[model(sti(column = field, kinds = [E::A, E::B]))]`: a single-table-inheritance
    /// subtype.
    pub(crate) sti: Option<StiArgs>,
    /// `#[model(filter_attributes = [..])]`: the model's own `filter_attributes`.
    pub(crate) filter: Option<Vec<Expr>>,
    /// Cache keys, `to_param` and the param delimiter.
    pub(crate) extras: Extras,
}

/// `#[model(cache_versioning, collection_cache_versioning, cache_timestamp_format = f, cache_key = "..",
/// to_param = field, param_delimiter = "..")]`: Rails' class attributes of
/// `ActiveRecord::Integration`, fixed per model.
#[derive(Default, Clone)]
pub struct Extras {
    pub(crate) cache_versioning: bool,
    pub(crate) collection_cache_versioning: bool,
    pub(crate) cache_format: Option<Ident>,
    pub(crate) cache_key: Option<String>,
    /// `#[model(ignored_columns)]` (Rails `self.ignored_columns = [..]`): the struct leaves out
    /// columns the table has, so Rails' `to_sql` lists the columns instead of `"t".*`.
    pub(crate) ignored_columns: bool,
    /// The names listed in `ignored_columns = [..]`, for reflection.
    pub(crate) ignored_names: Vec<String>,
    pub(crate) to_param: Option<Ident>,
    pub(crate) param_delimiter: Option<String>,
    /// `model_name = "Blog::Post"`, or the path of a function that returns a `ModelName`.
    pub(crate) model_name: Option<Expr>,
}

/// A subtype's discriminator field and the kinds it covers: its own (the first) and its
/// descendants'.
pub struct StiArgs {
    pub(crate) column: Ident,
    pub(crate) kinds: Vec<Expr>,
    /// `within = [Base, Parent]`: the models a query of this subtype may be `widen`ed to.
    pub(crate) within: Vec<syn::Path>,
    /// `base = Product`: the root of the hierarchy, whose name a polymorphic reference to this
    /// subtype stores (Rails `polymorphic_name` is the `base_class` name, so `book.reviews`
    /// asks for `reviewable_type = 'Product'`). `base = Self` for a subtype below an abstract class, which Rails makes
    /// its own `base_class`.
    pub(crate) base: Option<syn::Path>,
    /// `default = Kind::A` on the base: the kind a new row starts with when the create names no
    /// discriminator (Rails' `inheritance_column` default).
    pub(crate) default: Option<Expr>,
}

impl StiArgs {
    /// `base = Self`.
    pub(crate) fn own_base(&self) -> bool {
        self.base.as_ref().is_some_and(|base| base.is_ident("Self"))
    }
}

pub fn parse_sti(list: &syn::MetaList) -> Result<StiArgs> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut column = None;
    let mut kinds = Vec::new();
    let mut within = Vec::new();
    let mut base = None;
    let mut default = None;
    for meta in metas {
        match &meta {
            Meta::NameValue(pair) if pair.path.is_ident("base") => {
                base = Some(path_value(&pair.value, "`base = Product`")?);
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
pub fn dependent_tokens(p: &Tokens, dependent: Option<&Ident>, other: &str) -> Tokens {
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
pub fn crate_path(value: &Expr) -> Result<syn::Path> {
    match value {
        Expr::Path(path) => Ok(path.path.clone()),
        other => Err(Error::new(
            other.span(),
            "`crate` takes a path, for example `crate = loco_rs::orm`",
        )),
    }
}

/// The path as a prefix for generated code; `::loco_orm` when none was given.
pub fn crate_tokens(path: Option<&syn::Path>) -> Tokens {
    path.map_or_else(|| quote!(::loco_orm), |path| quote!(#path))
}

/// The path of `key = path`, or an error with `message` at the value.
pub fn path_value(expr: &Expr, message: &str) -> Result<syn::Path> {
    match expr {
        Expr::Path(path) => Ok(path.path.clone()),
        other => Err(Error::new(other.span(), message)),
    }
}

/// The integer of `key = n`, or an error with `message` at the value.
pub fn int_value<N>(expr: &Expr, message: &str) -> Result<N>
where
    N: std::str::FromStr,
    N::Err: std::fmt::Display,
{
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Int(n), ..
        }) => n.base10_parse(),
        other => Err(Error::new(other.span(), message)),
    }
}

/// The options of one list by name: one given twice is an error, as the first would do nothing.
#[derive(Default)]
pub struct Given(Vec<(String, Span)>);

impl Given {
    pub(crate) fn once(&mut self, name: &str, span: Span) -> Result<()> {
        if self.span(name).is_some() {
            return Err(Error::new(span, format!("`{name}` is given twice")));
        }
        self.0.push((name.to_owned(), span));
        Ok(())
    }

    /// Where the option stands, when it was given.
    pub(crate) fn span(&self, name: &str) -> Option<Span> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, span)| *span)
    }

    /// An error with `message` at the first of `names` that was given.
    pub(crate) fn refuse(&self, names: &[&str], message: impl Fn(&str) -> String) -> Result<()> {
        match self
            .0
            .iter()
            .find(|(name, _)| names.contains(&name.as_str()))
        {
            Some((name, span)) => Err(Error::new(*span, message(name))),
            None => Ok(()),
        }
    }
}

pub fn string_value(expr: &Expr) -> Result<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Ok(text.value()),
        other => Err(Error::new(other.span(), "expected a string literal")),
    }
}

/// One `#[model(validate(..))]`: the validator, the contexts it runs in and its conditions.
#[derive(Clone)]
pub struct ModelCheck {
    pub with: Expr,
    pub contexts: Vec<Ident>,
    /// `when = ..` (false) and `unless = ..` (true), as written.
    pub gates: Vec<(bool, Expr)>,
}

/// `validate(with = f, on = create)`, `validate(with = f, on = [create, special], when = g)`: `with` is a
/// function's path or the value of a type that implements `ModelValidator`.
pub fn parse_model_validator(list: &syn::MetaList) -> Result<ModelCheck> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut with = None;
    let mut contexts = Vec::new();
    let mut gates = Vec::new();
    for meta in &metas {
        let Meta::NameValue(pair) = meta else {
            return Err(Error::new(
                meta.span(),
                "expected `with = f`, `on = context`, `when = f` or `unless = f`",
            ));
        };
        if pair.path.is_ident("with") {
            with = Some(pair.value.clone());
        } else if pair.path.is_ident("on") {
            contexts.extend(context_variants(&pair.value)?);
        } else if pair.path.is_ident("when") || pair.path.is_ident("unless") {
            gates.push((pair.path.is_ident("unless"), pair.value.clone()));
        } else {
            return Err(Error::new(
                pair.path.span(),
                "`#[model(validate(..))]` takes `with = f`, `on = ..`, `when = ..` and `unless = ..`",
            ));
        }
    }
    let Some(with) = with else {
        return Err(Error::new(list.span(), "`validate(..)` needs `with = f`"));
    };
    Ok(ModelCheck {
        with,
        contexts,
        gates,
    })
}

pub fn parse_model_args(args: Tokens) -> Result<ModelArgs> {
    let mut out = ModelArgs::default();
    if args.is_empty() {
        return Ok(out);
    }
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    let mut given = Given::default();
    for meta in metas {
        let name = meta
            .path()
            .get_ident()
            .map(std::string::ToString::to_string)
            .unwrap_or_default();
        // These add up.
        if ![
            "validate",
            "default_scope",
            "default_scope_all_queries",
            "alias_attribute",
        ]
        .contains(&name.as_str())
        {
            given.once(&name, meta.span())?;
        }
        match (name.as_str(), &meta) {
            ("table_name", Meta::NameValue(pair)) => out.table = Some(string_value(&pair.value)?),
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
                    let value = pair.value.span();
                    let pair = (alias, string_value(&pair.value)?);
                    // Rails: declaring the same alias again changes nothing.
                    if !out.aliases.contains(&pair) {
                        out.aliases.push(pair);
                        out.alias_spans.push(value);
                    }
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
            ("model_name", Meta::NameValue(pair)) => {
                let named = match &pair.value {
                    Expr::Path(_) => true,
                    other => !string_value(other)?.trim().is_empty(),
                };
                if !named {
                    return Err(Error::new(
                        pair.value.span(),
                        "`model_name` cannot be blank: give a name (`\"Blog::Post\"`) or a function that returns a `ModelName`",
                    ));
                }
                out.extras.model_name = Some(pair.value.clone());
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
            ("destroy_async_batch_size", Meta::NameValue(pair)) => {
                let message = "`destroy_async_batch_size` is a number of rows, 1 or more";
                let size = int_value(&pair.value, message)?;
                if size == 0 {
                    return Err(Error::new(pair.value.span(), message));
                }
                out.destroy_async_batch_size = Some(size);
            }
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
            ("strict_loading_by_default", Meta::Path(_)) => out.strict_by_default = Some(true),
            ("strict_loading_by_default", Meta::NameValue(pair)) => match &pair.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(b),
                    ..
                }) => out.strict_by_default = Some(b.value),
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`strict_loading_by_default` takes `true` or `false`",
                    ))
                }
            },
            ("lock_optimistically", Meta::NameValue(pair)) => match &pair.value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(b),
                    ..
                }) => out.lock_off = !b.value,
                _ => {
                    return Err(Error::new(
                        pair.value.span(),
                        "`lock_optimistically` takes `true` or `false`",
                    ))
                }
            },
            ("filter_attributes", Meta::Path(path)) => {
                return Err(Error::new(
                    path.span(),
                    "a bare `filter_attributes` does nothing: every model filters what `loco_orm::filter::set_default` names; a list of its own is `filter_attributes = [AttrFilter::name_contains(\"token\")]`",
                ))
            }
            ("filter_attributes", Meta::NameValue(pair)) => {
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
                        "`default_scope` takes the path of a `fn(Query<Self>) -> Query<Self>` or a closure `|q| q.joins(..)` (a scope that joins)",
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
            ("implicit_order_column", Meta::NameValue(pair)) => {
                let Expr::Array(list) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "`implicit_order_column` takes a list of field names: `implicit_order_column = [title, author_name]`; end it with `none` to leave the key out",
                    ));
                };
                if !list
                    .elems
                    .iter()
                    .any(|e| !matches!(e, Expr::Path(p) if p.path.is_ident("none")))
                {
                    return Err(Error::new(
                        list.span(),
                        "`implicit_order_column` needs at least one field before `none`",
                    ));
                }
                for item in &list.elems {
                    match item {
                        Expr::Path(path) if path.path.is_ident("none") => out.implicit_only = true,
                        Expr::Path(path) if !out.implicit_only => {
                            let Some(ident) = path.path.get_ident() else {
                                return Err(Error::new(
                                    item.span(),
                                    "`implicit_order_column` lists field names; `none` may only come last",
                                ));
                            };
                            out.implicit.push(ident.clone());
                        }
                        _ => return Err(Error::new(
                            item.span(),
                            "`implicit_order_column` lists field names; `none` may only come last",
                        )),
                    }
                }
            }
            ("primary_key", Meta::NameValue(pair)) if matches!(&pair.value, Expr::Path(path) if path.path.is_ident("none")) =>
            {
                out.keyless = true;
            }
            ("primary_key", Meta::NameValue(pair)) if matches!(&pair.value, Expr::Tuple(_)) => {
                let Expr::Tuple(tuple) = &pair.value else {
                    return Err(Error::new(
                        pair.value.span(),
                        "a composite key names 2 to 4 fields: `#[model(primary_key = (shop_id, id))]`",
                    ));
                };
                if !(2..=4).contains(&tuple.elems.len()) {
                    return Err(Error::new(
                        tuple.span(),
                        "a composite key names 2 to 4 fields: `#[model(primary_key = (shop_id, id))]`",
                    ));
                }
                for item in &tuple.elems {
                    match item {
                        Expr::Path(path) => {
                            let Some(ident) = path.path.get_ident().cloned() else {
                                return Err(Error::new(
                                    item.span(),
                                    "a composite key lists field names: `primary_key = (shop_id, id)`",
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
                                "a composite key lists field names: `primary_key = (shop_id, id)`",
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
            ("primary_key", _) => {
                return Err(Error::new(
                    meta.span(),
                    "`#[model(primary_key = ..)]` takes `none` or a tuple of fields `(a, b)`; for one key, name a field `id` or mark it `#[primary_key]`",
                ));
            }
            ("contexts", Meta::NameValue(pair)) => out.contexts = context_variants(&pair.value)?,
            ("validate", Meta::NameValue(pair)) => {
                let path = path_value(
                    &pair.value,
                    "`validate` takes the path of a `fn(&Validator<Self>)`",
                )?;
                out.validators.push(ModelCheck {
                    with: Expr::Path(syn::ExprPath {
                        attrs: Vec::new(),
                        qself: None,
                        path,
                    }),
                    contexts: Vec::new(),
                    gates: Vec::new(),
                });
            }
            ("validate", Meta::List(list)) => out.validators.push(parse_model_validator(list)?),
            ("schema", _) => {
                return Err(Error::new(
                    meta.span(),
                    format!("`#[model({name})]` is not supported yet"),
                ));
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "unknown `#[model]` option; expected `table_name = \"..\"`, `table_prefix = \"..\"`, `table_suffix = \"..\"`, `singular`, `view`, `timestamps`, `record_timestamps = bool`, `validate = f`, `contexts = [..]`, `implicit_order_column = [..]`, `callbacks`, `enumerate_columns`, `select_star`, `crate = path`, `default_scope = f` or `primary_key = none`",
                ));
            }
        }
    }
    if out.table.is_some() {
        given.refuse(&["table_prefix", "table_suffix", "singular"], |name| {
            format!("`{name}` shapes the table name Loco derives; `table_name` is used as written")
        })?;
    }
    if !out.keyless {
        given.refuse(&["join_hooks"], |_| {
            "`join_hooks` is for a join model without a key (`primary_key = none`); one with a key takes `callbacks`".into()
        })?;
    }
    if out.strict_by_default != Some(true) {
        given.refuse(&["strict_loading_mode"], |_| {
            "`strict_loading_mode` is the mode of `strict_loading_by_default`, which this model does not have".into()
        })?;
    }
    Ok(out)
}
