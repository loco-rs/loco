//! What `#[model]` knows about a field (`FieldInfo`, `MorphInfo`) and the `#[validate(..)]` rules.

use crate::*;

pub(crate) struct MorphTarget {
    pub(crate) ty: Type,
    pub(crate) variant: Ident,
    pub(crate) stored: String,
    /// `primary_key = col`: the reference holds this column's text, not the target's key
    /// (Rails `belongs_to :writer, primary_key: :name, polymorphic: true`, D415).
    pub(crate) primary_key: Option<Ident>,
}

pub(crate) struct MorphInfo {
    pub(crate) key_enum: Ident,
    pub(crate) record_enum: Ident,
    pub(crate) targets: Vec<MorphTarget>,
    /// `touch`: the target row's `updated_at` moves when this record is written (Rails
    /// `belongs_to :x, polymorphic: true, touch: true`).
    pub(crate) touch: bool,
    /// `dependent = delete`: the target row is deleted, callbacks and dependents with it, after this record
    /// (Rails `belongs_to :x, polymorphic: true, dependent: :destroy`, `delegated_type .., dependent: :destroy`).
    pub(crate) dependent: bool,
    /// `touch = col`: the target column that moves with `updated_at` (Rails
    /// `belongs_to :x, polymorphic: true, touch: :wheels_owned_at`, D235).
    pub(crate) touch_columns: Vec<Ident>,
    /// `no_from`: no `From<Key>` per target, for targets that share a key type (D235): the
    /// reference is built from the enum's variants.
    pub(crate) no_from: bool,
    /// `scope = f`: a `fn(Query<Target>) -> Query<Target>` applied to every target when this
    /// field is loaded (Rails `belongs_to :x, -> { where .. }, polymorphic: true`, D510b);
    /// reads only, a write ignores it.
    pub(crate) scope: Option<Expr>,
    /// `counter_cache = col`: every target's count column, moved when this record is written
    /// (Rails `belongs_to :x, polymorphic: true, counter_cache: true`).
    pub(crate) counter_cache: Option<Ident>,
    /// `foreign_type = col`: the column holding the target's kind (Rails `foreign_type:`);
    /// `<field>_type` otherwise (D223).
    pub(crate) foreign_type: Option<String>,
    /// `foreign_key = col`: the column holding the target's key; `<field>_id` otherwise.
    pub(crate) foreign_key: Option<String>,
    /// `id = (a, b)`: the target's composite key spread over these columns (D394); empty for a
    /// single key column.
    pub(crate) id_columns: Vec<String>,
    /// Per `id = (..)` column: the ordinary model field (index into the fields) that is the
    /// same column. The morph owns no such column; it reads the field's value (D447).
    pub(crate) shared: Vec<Option<usize>>,
    /// `required` (`Some(false)`) or `required = always` (`Some(true)`): the target must exist
    /// (D260, Rails `belongs_to :x, polymorphic: true, required: true`).
    pub(crate) required: Option<bool>,
    /// `id_text`: the key column is text (`varchar`) while the targets' keys are not (Rails
    /// `t.string :resource_id` on a polymorphic reference, D415). The key is written and
    /// compared as its text and parsed back on a read.
    pub(crate) id_text: bool,
}

impl MorphInfo {
    /// `primary_key = col` on every target: the reference holds the column's text.
    pub(crate) fn by_column(&self) -> bool {
        self.targets.iter().all(|t| t.primary_key.is_some())
    }

    /// The key column is text: `id_text`, or a reference by a target column.
    pub(crate) fn text_key(&self) -> bool {
        self.id_text || self.by_column()
    }

    /// The type of a key enum variant: the target's key, `String` for `primary_key = col`.
    pub(crate) fn variant_ty(&self, p: &Tokens, target: &MorphTarget) -> Tokens {
        let ty = &target.ty;
        if target.primary_key.is_some() {
            quote!(::std::string::String)
        } else {
            quote!(<#ty as #p::Keyed>::Key)
        }
    }

    /// The type the key column holds for a target: the target's key, or `String` for `id_text`.
    pub(crate) fn column_ty(&self, p: &Tokens, target: &Type) -> Tokens {
        if self.text_key() {
            quote!(::std::string::String)
        } else {
            quote!(<#target as #p::Keyed>::Key)
        }
    }

    /// The bind of a key held in `expr` (a place expression of the target's key type).
    pub(crate) fn bind_of(&self, p: &Tokens, expr: &Tokens) -> Tokens {
        if self.text_key() {
            quote!(#p::SqlType::to_bind(&::std::string::ToString::to_string(&#expr)))
        } else {
            quote!(#p::SqlType::to_bind(&#expr))
        }
    }

    /// The logical type of the key column.
    pub(crate) fn logical(&self, p: &Tokens, first: &Type) -> Tokens {
        if self.text_key() {
            quote!(#p::LogicalType::Text)
        } else {
            quote!(<<#first as #p::Keyed>::Key as #p::SqlType>::LOGICAL)
        }
    }

    /// Reads the key of `target` at `index`: a required column, parsed back for `id_text`.
    pub(crate) fn read_key(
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
    pub(crate) fn columns(&self, column: &str) -> (String, String) {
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
    pub(crate) fn shared_mask(&self) -> Vec<bool> {
        (0..self.id_columns.len())
            .map(|at| self.shared.get(at).is_some_and(Option::is_some))
            .collect()
    }

    /// How many key columns the morph itself stores.
    pub(crate) fn owned_ids(&self) -> usize {
        let shared = self.shared_mask().into_iter().filter(|s| *s).count();
        self.id_columns.len().max(1) - shared
    }

    /// Every key column of the field named `column`: the `id = (..)` tuple, or the one key.
    pub(crate) fn key_columns(&self, column: &str) -> Vec<String> {
        if self.id_columns.is_empty() {
            vec![self.columns(column).1]
        } else {
            self.id_columns.clone()
        }
    }
}

pub(crate) enum FieldKind {
    Plain,
    Morph(Box<MorphInfo>),
}

/// The pairs a morph write sets for its key: every key column, less the ones an ordinary field
/// of the model writes itself (D447).
pub(crate) fn morph_split(p: &Tokens, id_columns: &[String], mask: &[bool]) -> Tokens {
    if mask.iter().any(|shared| *shared) {
        quote!(#p::split_key_owned(&[#(#id_columns),*], &[#(#mask),*], id))
    } else {
        quote!(#p::split_key(&[#(#id_columns),*], id))
    }
}

/// `Model::__bind_at`: the bind of the column at one position of `COLUMNS`, each arm the same
/// expression `__binds` writes for that column, so reading one column clones one value.
pub(crate) fn bind_at_fn(p: &Tokens, binds: &[Tokens]) -> Tokens {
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
pub(crate) enum Stamp {
    Created,
    Updated,
}

pub(crate) struct FieldInfo {
    pub(crate) ident: Ident,
    /// The type without `Option`.
    pub(crate) ty: Type,
    pub(crate) nullable: bool,
    pub(crate) column: String,
    pub(crate) key: bool,
    /// Marked `#[primary_key]` (not only named `id`).
    pub(crate) key_attr: bool,
    pub(crate) has_default: bool,
    /// `#[column(default_function)]`: the database fills the column with a function or a sequence
    /// (a nil assigned to it is no change and is left out of the `INSERT`).
    pub(crate) default_function: bool,
    /// `#[column(stored(color, size))]` (Rails `store_accessor` / `store accessors:`): the keys of a
    /// store column, listed by `Model::stored_attributes()` (D2115).
    pub(crate) stored: Vec<String>,
    /// `#[column(stored(..Parent, width))]`: the keys the parent model's store column already lists (Rails: a
    /// subclass's `stored_attributes` start with its parent's).
    pub(crate) stored_from: Option<syn::Path>,
    pub(crate) managed: bool,
    /// The managed timestamp this field is, when it is one.
    pub(crate) stamp: Option<Stamp>,
    /// Marked `#[lock_version]` (SPEC §6.5).
    pub(crate) lock_version: bool,
    /// Marked `#[soft_delete]` (SPEC §6.7).
    pub(crate) soft_delete: bool,
    /// `#[column(readonly)]` (Rails `attr_readonly`): the changeset has no setter for it.
    pub(crate) readonly: bool,
    /// `#[param(skip)]`: never read from request params (the `NewPost` field is `serde(skip)`).
    pub(crate) param_skip: bool,
    /// `#[column(generated)]` (a generated column, D790): the database computes it, so no
    /// setter, no INSERT or UPDATE column; the row still reads it.
    pub(crate) generated: bool,
    pub(crate) kind: FieldKind,
    /// The `#[validate(..)]` rules, each a statement over `__v` (the `Option<&T>` value)
    /// and `__e` (the errors).
    pub(crate) rules: Vec<Rule>,
    /// `#[column(generate)]` / `#[column(generate = path)]`: a column the create shape does
    /// not require.
    pub(crate) generate: Option<Generate>,
    /// `#[column(normalize = path)]` (Rails `normalizes`, D219): `path` runs on every value the
    /// create shape or a changeset writes to the column.
    pub(crate) normalize: Option<syn::Path>,
    /// `#[column(normalize = f, apply_to_nil)]` (Rails `normalizes .., apply_to_nil: true`): `f` takes and
    /// returns an `Option`, and also runs when the value written is NULL.
    pub(crate) normalize_nil: bool,
    /// `#[column(secure_token)]` / `secure_token(length = n)` (Rails `has_secure_token`, D219).
    pub(crate) secure_token: Option<usize>,
    /// `#[column(secure_password)]` / `secure_password(cost = n)` (Rails `has_secure_password`, D255):
    /// the digest column; the cost is the bcrypt cost.
    pub(crate) secure_password: Option<u32>,
    /// `secure_password(reset_token(expires_in = secs))`: the password-reset token's life; `None` for
    /// `reset_token = false` (Rails `has_secure_password reset_token: ..`, default 15 minutes).
    pub(crate) secure_reset_expires: Option<u64>,
    /// `secure_token(initialize)` (Rails `has_secure_token on: :initialize`): `new()` already holds it.
    pub(crate) secure_initialize: bool,
    /// `#[column(initial = path)]` (D266, Rails `attribute :x, default: -> { .. }`): `Model::new()`
    /// holds `path()` already; a function is called again by every `new()`.
    pub(crate) initial: Option<syn::Path>,
    /// `#[transient]` (D219): an attribute that is not a column. It is defaulted on decode, set
    /// on the create shape and the changeset, and read by validators; nothing is stored.
    pub(crate) transient: bool,
    /// `#[transient(decimal(precision = p, scale = s))]` (D249): assignment casts a float, text
    /// or decimal as Rails' `attribute :n, :decimal` does.
    pub(crate) decimal_cast: Option<(Option<u32>, Option<u32>)>,
    /// `#[column(char = N)]` (D788): a fixed-width text column. Writes and finders right-pad the
    /// value with spaces to `N`; a record read trims the padding.
    pub(crate) char_len: Option<u32>,
    /// `#[column(decimal(p, s))]` (D1854): a record read casts the value as Rails' decimal type does: rounded to
    /// the scale, then to `p` significant digits (at most 16 for a float, `Float::DIG + 1`).
    pub(crate) decimal_pq: Option<(u32, u32)>,
    /// A second `#[polymorphic]` over the column pair an earlier field already stores (Rails
    /// `belongs_to :thing, polymorphic: true, foreign_type: .., foreign_key: ..` next to
    /// `belongs_to :sponsorable, polymorphic: true`, D447): the index of that earlier field.
    /// The alias owns no column; it reads the pair and writes through to it.
    pub(crate) alias_of: Option<usize>,
}

pub(crate) fn opt_u32(v: Option<u32>) -> Tokens {
    match v {
        Some(n) => quote!(::core::option::Option::Some(#n)),
        None => quote!(::core::option::Option::None),
    }
}

/// How a `#[column(generate ..)]` column gets its value on create.
pub(crate) enum Generate {
    /// `generate = path`: `path()` fills it when the caller left it unset.
    Path(syn::Path),
    /// `generate`: a callback fills it with `Draft::set`; unset at the INSERT is `Blank`.
    Callback,
}

/// One `#[validate]` rule, as the statement the model's check runs.
pub(crate) struct Rule {
    /// The rule's name as written (`presence`, `length`, `unique`, ..), for `validators`.
    pub(crate) name: String,
    /// A statement over `__d` (the draft), `__v` and `__e`; a `query` rule one over `__d`,
    /// `__db` and `__e` that may `.await`.
    pub(crate) stmt: Tokens,
    /// Whether the rule needs the database (`unique`).
    pub(crate) query: bool,
    /// The contexts it runs in (`on = ..`), as `Create`/`Update`/`SpecialCase`.
    pub(crate) contexts: Vec<Ident>,
}

impl FieldInfo {
    pub(crate) const fn required(&self) -> bool {
        !self.nullable
            && !self.generated
            && !self.has_default
            && !self.managed
            && !self.key
            && self.generate.is_none()
            && self.secure_token.is_none()
    }

    /// S13 spike: a column that needs no per-column impl (a plain column without the rare features).
    pub(crate) fn spike_plain(&self) -> bool {
        matches!(self.kind, FieldKind::Plain)
            && self.decimal_pq.is_none()
            && self.normalize.is_none()
            && self.secure_token.is_none()
            && self.secure_password.is_none()
    }

    pub(crate) fn width(&self) -> usize {
        match &self.kind {
            FieldKind::Plain => 1,
            FieldKind::Morph(_) if self.alias_of.is_some() => 0,
            FieldKind::Morph(morph) => 1 + morph.owned_ids(),
        }
    }
}

/// `add` with a message of the rule's own when it has one (Rails' `message:`): the kind
/// stays typed, only the text changes.
pub(crate) fn add_with(col: &Tokens, add: &Tokens, message: Option<String>) -> Tokens {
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
pub(crate) fn add_valued(p: &Tokens, col: &Tokens, add: &Tokens) -> Tokens {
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
pub(crate) fn message_only(meta: &Meta) -> Result<Option<String>> {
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

pub(crate) fn is_string(ty: &Type) -> bool {
    let inner = option_inner(ty).unwrap_or(ty);
    last_ident(inner).is_some_and(|name| name == "String")
}

/// `#[validate(presence, length(minimum = 3, maximum = 20), range(min = 1, max = 5), inclusion = [..],
/// exclusion = [..], absence, format = predicate, custom = check)]` (SPEC §6.9): each rule
/// becomes a statement over `__v: Option<&T>` and `__e: &mut ValidationErrors`.
pub(crate) fn parse_validate(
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
            ("uniqueness", Meta::Path(_) | Meta::List(_)) => {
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
                            "expected `minimum = n`, `maximum = n`, `is = n` or `message = \"..\"`",
                        ));
                    };
                    let value = &pair.value;
                    let at = if pair.path.is_ident("minimum") {
                        0
                    } else if pair.path.is_ident("maximum") {
                        1
                    } else if pair.path.is_ident("is") {
                        2
                    } else if pair.path.is_ident("message") {
                        message = Some(string_value(value)?);
                        continue;
                    } else {
                        return Err(Error::new(
                            pair.span(),
                            "expected `minimum`, `maximum`, `is` or `message`",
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
                    "format" if matches!(&value, Expr::Lit(lit) if matches!(lit.lit, syn::Lit::Str(_))) =>
                    {
                        let pattern = string_value(&value)?;
                        if let Err(e) = regex::Regex::new(&pattern) {
                            return Err(Error::new(
                                value.span(),
                                format!("`format` regex does not compile: {e}"),
                            ));
                        }
                        if !text {
                            return Err(Error::new(
                                value.span(),
                                "a regex `format` checks a text column; use `format = f` for other types",
                            ));
                        }
                        quote! {{
                            static __RE: ::std::sync::LazyLock<#p::__private::Regex> =
                                ::std::sync::LazyLock::new(|| {
                                    #p::__private::Regex::new(#pattern).expect("checked when the model expanded")
                                });
                            let __r = #p::validate::format_regex(__v.map(::std::string::String::as_str), &__RE);
                            #add
                        }}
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
                     `email`, `url`, `uuid`, `uniqueness` or `on = context`",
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
