//! Relation attributes (`#[belongs_to]`, `#[has_many]`, ..): `RelationDecl` and `parse_relation`.

use crate::{
    args::Given, format_ident, quote, Attribute, Error, Expr, ExprLit, Ident, IdentExt, Lit, Parse,
    ParseStream, Punctuated, Result, Spanned, Token, Tokens, Type,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    BelongsTo,
    HasMany,
    HasOne,
    /// `has_and_belongs_to_many` over a join table with no model.
    Habtm,
}

/// The names of `(a, b, ..)`: two to four plain identifiers.
pub fn ident_tuple(tuple: &syn::ExprTuple) -> Result<Vec<Ident>> {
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
pub fn composite_fk_key(p: &Tokens, relation: &RelationDecl, recv: &Tokens) -> Tokens {
    let fields = relation
        .foreign_key
        .iter()
        .chain(&relation.foreign_key_rest);
    let parts = fields.map(|f| quote!(#p::KeyField::key_option(&#recv.#f)?));
    quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))())
}

pub struct RelationDecl {
    pub(crate) kind: RelationKind,
    pub(crate) name: Ident,
    pub(crate) target: Type,
    pub(crate) foreign_key: Option<Ident>,
    /// The further fields of `foreign_key = (a, b)`: the composite link's columns after
    /// the first, in key order.
    pub(crate) foreign_key_rest: Vec<Ident>,
    /// `primary_key = col`: the column the link compares on the other side: a target
    /// column of a `belongs_to`, an own column of a `has_one`/`has_many`.
    pub(crate) primary_key: Option<Ident>,
    /// The further fields of `primary_key = (a, b)`.
    pub(crate) primary_key_rest: Vec<Ident>,
    /// `touch`: the parent's `updated_at` moves when this record is written.
    pub(crate) touch: bool,
    /// `touch = col` (Rails `belongs_to :x, touch: :col`): the parent's `col` moves too.
    pub(crate) touch_column: Option<Ident>,
    /// `deprecated`: using the association is reported.
    pub(crate) deprecated: bool,
    /// `disable_joins`: a `through` read one statement per link, no JOIN.
    pub(crate) disable_joins: bool,
    /// `readonly` (Rails `-> { readonly }`): the rows the relation loads are `Readonly<T>`.
    pub(crate) readonly: bool,
    /// `strict_loading` (Rails `has_many :x, strict_loading: true`): the rows it loads are strict.
    pub(crate) strict_loading: bool,
    /// `strict_loading = false` (Rails `strict_loading: false`): the relation reads lazily on a strict row.
    pub(crate) strict_loading_off: bool,
    /// `through = relation`: a relation of this model that leads to the join model.
    pub(crate) through: Option<Ident>,
    /// `source = relation`: the join model's relation that reaches the target.
    pub(crate) source: Option<Ident>,
    /// `source_type = Model`: the model a polymorphic `source` is read as.
    pub(crate) source_type: Option<Type>,
    /// `as = field`: the target's `#[polymorphic]` field that points back here.
    pub(crate) morph_as: Option<Ident>,
    /// `as = field, foreign_type = col`: the field's kind column, checked at compile time.
    pub(crate) morph_type: Option<Ident>,
    /// `as = field, foreign_key = col`: the field's key column, checked at compile time.
    pub(crate) morph_key: Option<Ident>,
    /// `inverse_of = relation`: the target's relation that points back here.
    pub(crate) inverse_of: Option<Ident>,
    /// `inverse_of = false`: none, and none is looked up.
    pub(crate) inverse_off: bool,
    /// `dependent = delete | delete_all | nullify | restrict`.
    pub(crate) dependent: Option<Ident>,
    /// `ensuring_owner_was = path` (with `dependent = destroy_async`): the key it was written with and the
    /// predicate the job asks of the owner (when it still exists) before it destroys the children.
    pub(crate) ensuring_owner_was: Option<(Ident, syn::Path)>,
    /// `autosave` / `autosave = false`.
    pub(crate) autosave: Option<bool>,
    /// `validate` / `validate = false`: whether the graph validates the associated records.
    pub(crate) validate: Option<bool>,
    /// `presence` on a `has_many` / `has_one` (Rails `validates :players, presence: true`).
    pub(crate) presence: bool,
    /// `required` on a `has_one` (Rails `has_one :x, required: true`): a new owner with none attached
    /// is `must exist`.
    pub(crate) required_one: bool,
    /// `required` (`Some(false)`) or `required = always` (`Some(true)`) on a `belongs_to`:
    /// a save checks the parent exists; `always` also when the key did not change.
    pub(crate) required: Option<bool>,
    /// `optional` on a `belongs_to`: the injected foreign key is `Option<Id<Parent>>`.
    pub(crate) optional: bool,
    /// `default = path` on a `belongs_to` (Rails `belongs_to :x, default: -> { .. }`): an
    /// async fn that names the parent when the key is NULL before validation.
    pub(crate) default: Option<syn::Path>,
    /// `size(min = n, max = m)`: `validates_size_of` over the association; checked by
    /// `valid_with(Relation.holding(..))`.
    pub(crate) size: Option<(Option<Expr>, Option<Expr>)>,
    /// `before_add` / `after_add` / `before_remove` / `after_remove = f`: a typed
    /// `fn(&Owner, Member<Target>) -> Result<()>` run around a collection's writes.
    pub(crate) callbacks: Vec<(&'static str, Expr)>,
    /// `before_add_in = f` and the like: an `async fn(Owner, Member, &db) -> Result<()>`, by the
    /// `CollectionPoint` it runs at.
    pub(crate) callbacks_in: Vec<(&'static str, Expr)>,
    /// `nested(allow_destroy, limit = n, reject_if = f, update_only, index_errors)`.
    pub(crate) nested: Option<NestedDecl>,
    /// `counter_cache = field`: the parent's count column.
    pub(crate) counter_cache: Option<Ident>,
    /// `counter_cache(active = false)`: the column is named but not read or kept by the
    /// association (Rails `counter_cache: { active: false }`).
    pub(crate) counter_inactive: bool,
    /// `scope = |q| ..` or `scope = Model::named_scope`: a typed `fn(Query<Target>) -> Query<Target>`
    /// applied wherever the relation is read.
    pub(crate) scope: Option<Expr>,
    /// `scope_with = |q, owner| ..`: a scope that reads the owner, `fn(Query<Target>, &Source)
    /// -> Query<Target>` (Rails `->(owner) { .. }`). Applied by `record.related(..)` only.
    pub(crate) scope_with: Option<Expr>,
    /// `scope_on = |q: Query<Link>| ..` on a `through` relation: a scope on the intermediate link
    /// that reaches `Link` (Rails `where(posts: { .. })` in the through relation's own scope).
    /// A `Link` that no hop of the relation reaches panics the first time the relation is read.
    pub(crate) scope_on: Option<Expr>,
    /// `join_table = "name"`: the table of a `has_and_belongs_to_many`.
    pub(crate) join_table: Option<syn::LitStr>,
    /// `foreign_key = ".."`: the join table's column for this model (habtm).
    pub(crate) habtm_self: Option<syn::LitStr>,
    /// `association_foreign_key = ".."`: the join table's column for the target (habtm).
    pub(crate) habtm_other: Option<syn::LitStr>,
}

#[derive(Default)]
pub struct NestedDecl {
    pub(crate) allow_destroy: bool,
    pub(crate) update_only: bool,
    pub(crate) index_errors: bool,
    pub(crate) limit: Option<Expr>,
    /// `limit_fn = path`: a `fn() -> usize` (Rails' `limit: -> { .. }`).
    pub(crate) limit_fn: Option<Expr>,
    /// `limit_of = path`: a `fn(&Owner) -> usize` (Rails' `limit: :method`, called on the owner).
    pub(crate) limit_of: Option<Expr>,
    /// `reject_if_of = path`: a `fn(Option<&Owner>, &Params) -> bool` (`None`: the owner is a new record) (Rails' `reject_if: :method`).
    pub(crate) reject_of: Option<Expr>,
    /// `reject_if = path`, `reject_all_blank` or `reject_empty`.
    pub(crate) reject: Option<NestedReject>,
}

pub enum NestedReject {
    AllBlank,
    Empty,
    With(Box<Expr>),
}

impl RelationDecl {
    /// Whether it reads its rows by joining the table of another relation.
    pub(crate) const fn goes_through(&self) -> bool {
        self.through.is_some() && !self.disable_joins
    }
}

pub struct RelationBody {
    pub(crate) name: Ident,
    pub(crate) target: Type,
    pub(crate) options: Vec<(Ident, Expr)>,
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

pub fn option_ident(key: &Ident, value: Expr) -> Result<Ident> {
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

/// The options of each kind of relation, for the message of an unknown one.
const OPTIONS: [(&[RelationKind], &[&str]); 8] = {
    use RelationKind::{BelongsTo, Habtm, HasMany, HasOne};
    [
        (
            &[BelongsTo, HasMany, HasOne, Habtm],
            &[
                "foreign_key",
                "scope",
                "scope_with",
                "scope_on",
                "inverse_of",
                "autosave",
                "validate",
                "presence",
                "size",
                "nested",
                "readonly",
                "strict_loading",
                "deprecated",
            ],
        ),
        (
            &[BelongsTo, HasMany, HasOne],
            &["primary_key", "dependent", "ensuring_owner_was"],
        ),
        (
            &[HasMany, HasOne],
            &[
                "through",
                "source",
                "source_type",
                "disable_joins",
                "as",
                "foreign_type",
            ],
        ),
        (&[BelongsTo, HasOne], &["required", "touch"]),
        (&[BelongsTo], &["optional", "default"]),
        (&[BelongsTo, HasMany], &["counter_cache"]),
        (
            &[HasMany, Habtm],
            &[
                "before_add",
                "after_add",
                "before_remove",
                "after_remove",
                "before_add_in",
                "after_add_in",
                "before_remove_in",
                "after_remove_in",
            ],
        ),
        (&[Habtm], &["join_table", "association_foreign_key"]),
    ]
};

fn options_of(kind: RelationKind) -> impl Iterator<Item = &'static str> {
    OPTIONS
        .iter()
        .filter(move |(kinds, _)| kinds.contains(&kind))
        .flat_map(|(_, names)| names.iter().copied())
}

/// Rails: "Unknown key: :trough. Valid keys are: ..".
fn unknown_option(kind: RelationKind, name: &str) -> String {
    let shape = match kind {
        RelationKind::BelongsTo => "belongs_to",
        RelationKind::HasMany => "has_many",
        RelationKind::HasOne => "has_one",
        RelationKind::Habtm => "has_and_belongs_to_many",
    };
    let valid: Vec<_> = options_of(kind).map(|o| format!("`{o}`")).collect();
    format!(
        "relation option `{name}` is not supported here; `{shape}` takes {}",
        valid.join(", ")
    )
}

pub fn parse_relation(attr: &Attribute, kind: RelationKind) -> Result<RelationDecl> {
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
        inverse_off: false,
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
        callbacks_in: Vec::new(),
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
    let mut given = Given::default();
    for (key, value) in body.options {
        let name = key.to_string();
        // The callbacks of a collection add up.
        if !["before_add", "after_add", "before_remove", "after_remove"].contains(&name.as_str()) {
            given.once(&name, key.span())?;
        }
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
                decl.habtm_self = Some(literal(&value)?);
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
                Expr::Path(path) => decl.default = Some(path.path),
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
            // `query_constraints:`: the same rows are `foreign_key = (a, b)`.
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
                if kind == RelationKind::BelongsTo && !["delete", "delete_all", "destroy_async"].contains(&how.to_string().as_str()) {
                    return Err(Error::new(
                        how.span(),
                        "a `belongs_to` `dependent` is `delete` (through the target's own delete) or `delete_all` (one DELETE), run after the owner's DELETE, or `destroy_async` (by a job, after the commit)",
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
            "ensuring_owner_was" if has || kind == RelationKind::BelongsTo => match value {
                Expr::Path(path) => decl.ensuring_owner_was = Some((key, path.path)),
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
                                nested.reject = Some(NestedReject::With(assign.right.clone()));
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
                let limited = nested.limit.is_some() || nested.limit_fn.is_some() || nested.limit_of.is_some();
                if limited && matches!(kind, RelationKind::HasOne | RelationKind::BelongsTo) {
                    return Err(Error::new(
                        key.span(),
                        "a limit is for the records of a collection: a `has_one` or `belongs_to` takes one",
                    ));
                }
                if nested.index_errors && kind != RelationKind::HasMany {
                    return Err(Error::new(
                        key.span(),
                        "`index_errors` numbers the records of a `has_many`",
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
            "before_add_in" | "after_add_in" | "before_remove_in" | "after_remove_in"
                if matches!(kind, RelationKind::HasMany | RelationKind::Habtm) =>
            {
                let point = match name.as_str() {
                    "before_add_in" => "BeforeAdd",
                    "after_add_in" => "AfterAdd",
                    "before_remove_in" => "BeforeRemove",
                    _ => "AfterRemove",
                };
                decl.callbacks_in.push((point, value));
            }
            "counter_cache" if matches!(kind, RelationKind::BelongsTo | RelationKind::HasMany) => {
                // a bare `counter_cache` on a `has_many` is `counter_cache: true`: the owner's
                // `<assoc>_count` column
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
            "inverse_of" | "inverse" => match value {
                Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Bool(flag),
                    ..
                }) if !flag.value => decl.inverse_off = true,
                value => decl.inverse_of = Some(option_ident(&key, value)?),
            },
            "polymorphic" => {
                return Err(Error::new(
                    key.span(),
                    "a polymorphic reference is a field: write `#[polymorphic(A, B)]` on it",
                ));
            }
            "query_constraints" => {
                // Rails raises `ConfigurationError` from `Reflection.create`.
                return Err(Error::new(
                    key.span(),
                    "setting `query_constraints` on a relation is not allowed. \
                     To get the same behavior, use `foreign_key = (a, b)` instead",
                ));
            }
            _ => {
                return Err(Error::new(key.span(), unknown_option(kind, &name)));
            }
        }
    }
    if let Some((key, _)) = &decl.ensuring_owner_was
        && decl.dependent.as_ref().map(ToString::to_string).as_deref() != Some("destroy_async")
    {
        return Err(Error::new(
            key.span(),
            format!("relation option `{key}` goes with `dependent = destroy_async`"),
        ));
    }
    if decl.through.is_some() {
        for (set, what) in [
            (decl.foreign_key.is_some(), "foreign_key"),
            (decl.morph_as.is_some(), "as"),
            (decl.primary_key.is_some(), "primary_key"),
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
        // mismatch with the field is a compile error.
        decl.morph_key = decl.foreign_key.take();
        given.refuse(&["inverse_of", "inverse"], |name| {
            format!("`{name}` does not go with `as`, which names the field that points back")
        })?;
    } else if decl.morph_type.is_some() {
        return Err(Error::new(
            decl.name.span(),
            "`foreign_type` goes with `as`: it names the kind column of the polymorphic field",
        ));
    }
    Ok(decl)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test")]
mod tests {
    use super::*;

    const KINDS: [RelationKind; 4] = [
        RelationKind::BelongsTo,
        RelationKind::HasMany,
        RelationKind::HasOne,
        RelationKind::Habtm,
    ];

    /// The error of a relation with the one option `name`, if any.
    fn refused(kind: RelationKind, name: &str) -> Option<String> {
        let name = quote::format_ident!("{name}");
        let attr: Attribute = syn::parse_quote!(#[relation(posts: Post, #name)]);
        parse_relation(&attr, kind).err().map(|e| e.to_string())
    }

    #[test]
    fn the_message_of_an_unknown_option_lists_what_the_parser_takes() {
        // Every option name the parser matches on.
        let source = include_str!("relation_parse.rs");
        let start = source.find("match name.as_str() {").unwrap();
        let body = &source[start..source.find("#[cfg(test)]").unwrap()];
        let arms = body.lines().filter(|l| {
            l.strip_prefix("            ")
                .is_some_and(|l| l.starts_with('"'))
        });
        let names: std::collections::BTreeSet<&str> = arms
            .flat_map(|l| {
                l.split(" if ")
                    .next()
                    .unwrap()
                    .split("=>")
                    .next()
                    .unwrap()
                    .split('"')
            })
            .filter(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '_') && !n.is_empty())
            .collect();
        assert!(names.len() > 30, "{names:?}");
        for kind in KINDS {
            let listed: Vec<_> = options_of(kind).collect();
            for name in &names {
                let taken =
                    !refused(kind, name).is_some_and(|e| e.contains("is not supported here"));
                // Known to the parser only to say what to write instead, or a second spelling.
                let aside = match *name {
                    "inverse" | "polymorphic" | "query_constraints" => true,
                    "touch" => kind == RelationKind::HasMany,
                    "disable_joins" => !listed.contains(&"through"),
                    _ => false,
                };
                assert_eq!(listed.contains(name), taken && !aside, "{name}");
            }
            assert!(listed.iter().all(|o| names.contains(o)), "{listed:?}");
        }
    }
}
