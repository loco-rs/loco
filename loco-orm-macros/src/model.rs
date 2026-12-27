//! `#[model]`: the entry (`model_impl`), the `Debug` impl and the `Generator` that writes the items.

use crate::attached::{accessors, framework_path, parse_attached, AttachedDecl};
use crate::plain_impls::Struct;
use crate::secure::{apply_encrypts, inject_secure_fields, parse_secure_password, SecureDecl};
use crate::{
    crate_tokens, dangerous_name, format_ident, inject_implied_fields, parse_delegated,
    parse_field, parse_model_args, parse_relation, pluralize, quote, quote_spanned,
    replace_self_type, snake_case, static_sql, string_value, DelegatedDecl, Error, Expr, Extras,
    FieldInfo, FieldKind, Fields, Ident, IdentExt, ItemStruct, ModelArgs, RelationDecl,
    RelationKind, Result, Spanned, Stamp, ToTokens, Tokens, Type, Visibility,
};

pub fn model_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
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
    let mut attached = Vec::new();
    let mut kept = Vec::new();
    let mut secure = Vec::new();
    for attr in std::mem::take(&mut item.attrs) {
        if attr.path().is_ident("delegated_type") {
            delegated.push(parse_delegated(&attr)?);
        } else if attr.path().is_ident("has_one_attached") {
            attached.extend(parse_attached(&attr, false)?);
        } else if attr.path().is_ident("has_many_attached") {
            attached.extend(parse_attached(&attr, true)?);
        } else if attr.path().is_ident("belongs_to") {
            relations.push(parse_relation(&attr, RelationKind::BelongsTo)?);
        } else if attr.path().is_ident("has_many") {
            relations.push(parse_relation(&attr, RelationKind::HasMany)?);
        } else if attr.path().is_ident("has_one") {
            relations.push(parse_relation(&attr, RelationKind::HasOne)?);
        } else if attr.path().is_ident("has_and_belongs_to_many") {
            relations.push(parse_relation(&attr, RelationKind::Habtm)?);
        } else if attr.path().is_ident("has_secure_password") {
            secure.push(parse_secure_password(&attr)?);
        } else {
            kept.push(attr);
        }
    }
    item.attrs = kept;
    let target_aliases = alias_relative_targets(&item.ident, &mut relations)?;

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
    inject_secure_fields(&mut named.named, &secure);
    let mut parsed = Vec::new();
    for field in &mut named.named {
        // `id: Id<Self>` reads as the model's own key.
        replace_self_type(&mut field.ty, &item.ident);
        let krate = crate_tokens(args.krate.as_ref());
        let encrypts = apply_encrypts(field, &krate)?;
        let mut info = parse_field(field, &krate)?;
        info.encrypts = encrypts;
        parsed.push(info);
    }
    let (mut fields, transients): (Vec<FieldInfo>, Vec<FieldInfo>) =
        parsed.into_iter().partition(|f| !f.transient);
    // A `#[polymorphic]` over a column pair an earlier one stores is an alias of it.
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
                    "two `#[polymorphic]` fields over one column pair must both be `Option`: \
                     the pair can be unset",
                ));
            }
            fields[at].alias_of = Some(primary);
        }
    }
    // The user names the key enum; a type the macro writes for this model may have that name.
    let model_name = syn::ext::IdentExt::unraw(&item.ident).to_string();
    for field in &fields {
        let FieldKind::Morph(morph) = &field.kind else {
            continue;
        };
        let taken = [
            format!("New{model_name}"),
            format!("Loaded{model_name}"),
            format!("{model_name}Changes"),
            format!("{model_name}Changeset"),
            format!("{model_name}Context"),
            format!("{model_name}Params"),
            format!("{model_name}Scopes"),
        ];
        if taken.iter().any(|name| morph.key_enum == name) {
            return Err(Error::new(
                morph.key_enum.span(),
                format!(
                    "`#[model]` writes a type named `{0}` for `{model_name}`: \
                     give the key enum another name, such as `{0}Key`",
                    morph.key_enum
                ),
            ));
        }
    }
    // A key column of `id = (..)` that is also an ordinary field is read from the field.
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
            "`#[soft_delete]` needs a keyed table: not a view or a `primary_key = none` model",
        ));
    }
    if fields.iter().filter(|f| f.soft_delete).count() > 1 {
        return Err(Error::new(
            item.ident.span(),
            "a model has one `#[soft_delete]` field",
        ));
    }
    if args.lock_off && !fields.iter().any(|f| f.lock_version) {
        return Err(Error::new(
            item.ident.span(),
            "`lock_optimistically` is for a model with a `#[lock_version]` field",
        ));
    }
    for relation in relations.iter().filter(|r| r.optional) {
        let key = relation
            .foreign_key
            .clone()
            .unwrap_or_else(|| format_ident!("{}_id", syn::ext::IdentExt::unraw(&relation.name)));
        if fields.iter().any(|f| f.ident == key && !f.nullable) {
            return Err(Error::new(
                relation.name.span(),
                format!("an `optional` parent needs a key that can be NULL: `{key}: Option<..>`"),
            ));
        }
    }
    if fields.iter().filter(|f| f.lock_version).count() > 1 {
        return Err(Error::new(
            item.ident.span(),
            "a model has one `#[lock_version]` field",
        ));
    }
    if args.lock_off {
        for field in &mut fields {
            field.lock_version = false;
        }
    }

    if args.view && args.keyless {
        return Err(Error::new(
            item.ident.span(),
            "`#[model(view)]` already has no key unless a field is marked `#[primary_key]`; drop `primary_key = none`",
        ));
    }
    if !args.composite.is_empty() && (args.view || args.keyless) {
        return Err(Error::new(
            item.ident.span(),
            "a composite `primary_key = (..)` cannot go with `view` or `primary_key = none`",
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
                format!("`primary_key = (..)` names `{name}`, which is not a field of this struct"),
            ));
        };
        if field.key_attr
            || !matches!(field.kind, FieldKind::Plain)
            || matches!(field.ty, syn::Type::Tuple(_))
        {
            return Err(Error::new(
                name.span(),
                "a composite key field must be a plain column, without `#[primary_key]` (the tuple names the key)",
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
    // target. The link then runs over the constraints (`primary_key = (..)`).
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
            let derived = format_ident!("{}_id", key_stem(&args, &owner));
            let fks: Vec<Ident> = args
                .constraints
                .iter()
                .map(|c| if c == key { derived.clone() } else { c.clone() })
                .collect();
            // With one constraint (the key) this is the ordinary one-column link.
            relation.foreign_key = Some(fks[0].clone());
            if fks.len() != 1 {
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
            "`#[primary_key]` contradicts `#[model(primary_key = none)]`",
        ));
    }
    if let [first, second, ..] = keys[..] {
        return Err(Error::new(
            second.ident.span(),
            format!(
                "`#[model]` needs exactly one key; a key of several columns is named on the model: \
                 `#[model(primary_key = ({}, {}))]`",
                first.ident, second.ident
            ),
        ));
    }
    if keys.is_empty() && !args.view && !args.keyless && composite.is_empty() {
        return Err(Error::new(
            item.ident.span(),
            "`#[model]` needs exactly one key: a field named `id` or one marked `#[primary_key]` \
             (or `#[model(primary_key = none)]`, or `#[model(view)]`)",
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
             tuple: `foreign_key = (shop_id, order_id)`",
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
                // A composite-key model's relations carry a composite link.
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
    for ((alias, target), span) in args.aliases.iter().zip(&args.alias_spans) {
        if !fields.iter().any(|f| f.column == *target)
            && !transients.iter().any(|t| t.ident.unraw() == target)
        {
            // Rails raises `ArgumentError` for it when the class is first used.
            return Err(Error::new(
                *span,
                format!(
                    "`{}` aliases `{target}`, but `{target}` is not an attribute: name a column, or write a \
                     method `{alias}` of your own",
                    item.ident
                ),
            ));
        }
    }
    for relation in &relations {
        let name = relation.name.unraw().to_string();
        if dangerous_name(&name) || fields.iter().any(|f| f.ident == relation.name) {
            return Err(Error::new(
                relation.name.span(),
                format!("relation `{name}` collides with a field or a model verb"),
            ));
        }
    }

    let framework = match attached.first() {
        Some(first) => {
            if args.database.is_some() {
                return Err(Error::new(
                    first.name.span(),
                    "attachments live in the default database: drop `database = ..` or the \
                     attachment",
                ));
            }
            if key.is_none() || args.view {
                return Err(Error::new(
                    first.name.span(),
                    "attachments need a model with a single-column key",
                ));
            }
            Some(framework_path(args.krate.as_ref(), first)?)
        }
        None => None,
    };
    for (at, decl) in attached.iter().enumerate() {
        let name = decl.name.unraw().to_string();
        if dangerous_name(&name)
            || fields.iter().any(|f| f.ident == decl.name)
            || relations.iter().any(|r| r.name == decl.name)
            || attached[..at].iter().any(|other| other.name == decl.name)
        {
            return Err(Error::new(
                decl.name.span(),
                format!("attachment `{name}` collides with a field, relation or model verb"),
            ));
        }
    }

    let plain = Struct::new(&item.ident, &item.fields);
    let (clone, partial_eq) = (plain.clone(), plain.partial_eq());
    let generator = Generator::new(
        &item,
        &args,
        Parts {
            fields: &fields,
            transients: &transients,
            relations: &relations,
            delegated: &delegated,
            attached: &attached,
            framework,
            secure: &secure,
            key,
            composite,
            sti: args.sti.as_ref().map(|s| (&s.column, s.kinds.as_slice())),
        },
    );
    // The `Debug` of a `#[model(inspect)]` one is its own `inspect` text.
    let private = &generator.private;
    let own = args.inspect.then(|| {
        quote! {
            if let ::core::option::Option::Some(__done) = #private::own_debug(self, __f) {
                return __done;
            }
        }
    });
    let debug = plain.debug(private, &item.ident, &quote!(#own));
    // Every generated function is written with `#[inline]`: compiled where it is called, not as a
    // root of the model's crate. `every_generated_function_is_inline` holds it to that.
    let generated = generator.generate()?;
    Ok(crate::own_scope::move_impls(quote! {
        #[allow(clippy::use_self, clippy::derive_partial_eq_without_eq)]
        #item
        #clone
        #debug
        #partial_eq
        #target_aliases
        #generated
    }))
}

/// A relation target written relative to this module (`super::authors::Author`) is named
/// through a private alias module, so the path resolves the same inside the generated module
/// as it does here. The alias keeps the target's own last name (`__post_targets::Author`).
fn alias_relative_targets(model: &syn::Ident, relations: &mut [RelationDecl]) -> Result<Tokens> {
    let module = format_ident!("__{}_targets", snake_case(&model.to_string()));
    let mut aliases: Vec<(syn::Ident, Type)> = Vec::new();
    for relation in relations.iter_mut() {
        let Type::Path(target) = &relation.target else {
            continue;
        };
        let Some(first) = target.path.segments.first() else {
            continue;
        };
        if target.qself.is_some()
            || target.path.leading_colon.is_some()
            || !(first.ident == "super" || first.ident == "self")
        {
            continue;
        }
        let Some(last) = target.path.segments.last() else {
            continue;
        };
        let name = last.ident.clone();
        // One level deeper: `super::x` is `super::super::x`, `self::x` is `super::x`.
        let mut deeper = target.clone();
        if first.ident == "self" {
            deeper.path.segments[0].ident = format_ident!("super");
        } else {
            deeper.path.segments.insert(0, syn::parse_quote!(super));
        }
        let deeper = Type::Path(deeper);
        match aliases.iter().find(|(n, _)| *n == name) {
            Some((_, earlier)) if earlier != &deeper => {
                return Err(Error::new(
                    relation.target.span(),
                    format!(
                        "two relation targets named `{name}` by relative paths; bring one in with `use`"
                    ),
                ));
            }
            Some(_) => {}
            None => aliases.push((name.clone(), deeper)),
        }
        relation.target = syn::parse_quote!(#module::#name);
    }
    if aliases.is_empty() {
        return Ok(quote!());
    }
    let items = aliases
        .iter()
        .map(|(name, ty)| quote!(pub(super) type #name = #ty;));
    Ok(quote! {
        #[doc(hidden)]
        #[allow(non_snake_case, dead_code)]
        mod #module {
            #(#items)*
        }
    })
}

/// What a foreign key that points at a model is named by (Rails `model_name.to_s.foreign_key`): the
/// last part of `model_name = ".."`, else the struct. A `model_name` that is a function is not known
/// here.
fn key_stem(args: &ModelArgs, model: &str) -> String {
    let named = args.extras.model_name.as_ref();
    let named = named.and_then(|name| string_value(name).ok());
    let last = named.as_deref().and_then(|name| name.rsplit("::").next());
    let is_name = |name: &&str| syn::parse_str::<Ident>(name).is_ok();
    snake_case(last.map(str::trim).filter(is_name).unwrap_or(model))
}

pub struct Generator<'a> {
    pub(crate) vis: &'a Visibility,
    pub(crate) model: &'a Ident,
    pub(crate) model_name: String,
    pub(crate) table: String,
    pub(crate) module: Ident,
    /// `post` of the foreign key `post_id` that points at this model.
    pub(crate) key_stem: Ident,
    pub(crate) changes_trait: Ident,
    pub(crate) loaded: Ident,
    pub(crate) fields: &'a [FieldInfo],
    /// `#[transient]` fields: not columns.
    pub(crate) transients: &'a [FieldInfo],
    pub(crate) relations: &'a [RelationDecl],
    pub(crate) delegated: &'a [DelegatedDecl],
    /// `has_one_attached` / `has_many_attached`.
    pub(crate) attached: &'a [AttachedDecl],
    /// The framework's root path, when the model has attachments.
    pub(crate) framework: Option<Tokens>,
    /// `#[has_secure_password]` attributes.
    pub(crate) secure: &'a [SecureDecl],
    pub(crate) key: Option<&'a FieldInfo>,
    /// The fields of a composite key (`primary_key = (a, b)`), empty for any other model.
    pub(crate) composite: Vec<&'a FieldInfo>,
    /// The fields of `query_constraints = (..)`, in the order declared.
    pub(crate) constraints: Vec<&'a FieldInfo>,
    /// Not a view: `new`, `insert_all`, setters and bulk writes are generated.
    pub(crate) writable: bool,
    /// `#[model(callbacks)]`: writes run the application's `Callbacks` and need a transaction.
    pub(crate) callbacks: bool,
    /// `#[model(inspect)]`: `inspect` asks the application's `Inspect`.
    pub(crate) inspect: bool,
    pub(crate) wire: bool,
    /// `#[model(enumerate_columns)]`: `to_sql` lists every column.
    pub(crate) enumerate_columns: bool,
    /// `#[model(select_star)]`: a read selects `"table".*`; a column the table lost reads as NULL.
    pub(crate) select_star: bool,
    /// `#[model(alias_attribute(..))]` pairs.
    pub(crate) aliases: Vec<(String, String)>,
    /// The path of the ORM crate as the attribute gives it.
    pub(crate) path: Tokens,
    /// The ORM crate in generated code: a private import beside the model. The code names it
    /// some six hundred times, and the compiler reads and resolves each path on every build.
    pub(crate) krate: Tokens,
    /// Its `__private`, likewise.
    pub(crate) private: Tokens,
    pub(crate) scopes: Vec<(Expr, bool)>,
    pub(crate) default_load: Vec<Ident>,
    pub(crate) default_eager: Vec<Ident>,
    /// The record itself refuses lazy reads, or does not whatever the process-wide default; a model in the
    /// `n_plus_one_only` mode reads its own relations.
    pub(crate) strict_by_default: Option<bool>,
    /// `#[model(strict_loading_mode = "n_plus_one_only")]` (Rails `self.strict_loading_mode`).
    pub(crate) n_plus_one: bool,
    /// With `strict_loading_by_default`: every record says `is_strict_loading`.
    pub(crate) n_plus_one_strict: bool,
    pub(crate) implicit: Vec<Ident>,
    pub(crate) implicit_only: bool,
    pub(crate) no_record_timestamps: bool,
    pub(crate) database: Option<String>,
    pub(crate) validators: Vec<crate::args::ModelCheck>,
    pub(crate) contexts: Vec<Ident>,
    pub(crate) params: bool,
    pub(crate) join_hooks: bool,
    /// `destroy_async_batch_size = n`.
    pub(crate) destroy_async_batch_size: Option<usize>,
    pub(crate) sti: Option<(&'a Ident, &'a [Expr])>,
    pub(crate) sti_within: Vec<syn::Path>,
    pub(crate) sti_base: Option<syn::Path>,
    /// `base = Self`: the model is its own `base_class`.
    pub(crate) sti_own_base: bool,
    pub(crate) sti_default: Option<Expr>,
    pub(crate) filter: Option<Vec<Expr>>,
    pub(crate) extras: Extras,
}

/// What `Generator::new` takes from the parsed struct besides the item and its arguments.
pub struct Parts<'a> {
    pub(crate) fields: &'a [FieldInfo],
    pub(crate) transients: &'a [FieldInfo],
    pub(crate) relations: &'a [RelationDecl],
    pub(crate) delegated: &'a [DelegatedDecl],
    pub(crate) attached: &'a [AttachedDecl],
    pub(crate) framework: Option<Tokens>,
    /// `#[has_secure_password]` attributes.
    pub(crate) secure: &'a [SecureDecl],
    pub(crate) key: Option<&'a FieldInfo>,
    pub(crate) composite: Vec<&'a FieldInfo>,
    pub(crate) sti: Option<(&'a Ident, &'a [Expr])>,
}

/// `struct Name<generics> { fields }`, spanned at `name`. The compiler puts the span of a type into
/// the code that drops it, and a span the macro makes changes with the arguments of `#[model]`:
/// every unit that drops the type, shared ones included, would compile again after an edit of those.
pub fn structure(name: &Ident, generics: Option<&Tokens>, fields: &Tokens) -> Tokens {
    let generics = generics.map(|inside| quote_spanned!(name.span()=> <#inside>));
    quote_spanned!(name.span()=> struct #name #generics { #fields })
}

impl<'a> Generator<'a> {
    pub(crate) fn new(item: &'a ItemStruct, args: &ModelArgs, parts: Parts<'a>) -> Self {
        let Parts {
            fields,
            transients,
            relations,
            delegated,
            attached,
            framework,
            secure,
            key,
            composite,
            sti,
        } = parts;
        let model = &item.ident;
        let model_name = model.to_string();
        let snake = snake_case(&model_name);
        let alias = |of: &str| format_ident!("__{}_{}", snake, of).into_token_stream();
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
            module: crate::module_ident(model, model.span()),
            key_stem: Ident::new(&key_stem(args, &model_name), model.span()),
            changes_trait: format_ident!("{}Changeset", model_name, span = model.span()),
            loaded: format_ident!("Loaded{}", model_name, span = model.span()),
            fields,
            transients,
            relations,
            delegated,
            attached,
            framework,
            secure,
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
            path: crate_tokens(args.krate.as_ref()),
            krate: alias("orm"),
            private: alias("private"),
            scopes: args.scopes.clone(),
            default_load: args.default_load.clone(),
            default_eager: args.default_eager.clone(),
            strict_by_default: args.strict_by_default.map(|on| on && !args.n_plus_one),
            n_plus_one: args.n_plus_one,
            n_plus_one_strict: args.n_plus_one && args.strict_by_default == Some(true),
            implicit: args.implicit.clone(),
            implicit_only: args.implicit_only,
            no_record_timestamps: args.no_record_timestamps,
            database: args.database.clone(),
            validators: args.validators.clone(),
            contexts: args.contexts.clone(),
            params: args.params,
            join_hooks: args.join_hooks,
            destroy_async_batch_size: args.destroy_async_batch_size,
            sti,
            filter: args.filter.clone(),
            extras: args.extras.clone(),
            // `base = Base` names the model the polymorphic reference stores; it is the first
            // widening target, as `within = [Base, ..]` would say.
            sti_within: args
                .sti
                .as_ref()
                .map(|s| {
                    let mut within = s.within.clone();
                    if let Some(base) = &s.base
                        && !s.own_base()
                        && !within
                            .iter()
                            .any(|w| quote!(#w).to_string() == quote!(#base).to_string())
                    {
                        within.insert(0, base.clone());
                    }
                    within
                })
                .unwrap_or_default(),
            sti_base: args
                .sti
                .as_ref()
                .filter(|s| !s.own_base())
                .and_then(|s| s.base.clone()),
            sti_own_base: args
                .sti
                .as_ref()
                .is_some_and(crate::args::StiArgs::own_base),
            sti_default: args.sti.as_ref().and_then(|s| s.default.clone()),
        }
    }

    /// The `Model` items of Rails' `Integration`: cache key settings, the cache
    /// timestamp and the `to_param` text.
    pub(crate) fn integration_items(&self) -> Tokens {
        let p = &self.krate;
        let x = &self.extras;
        // Only what differs from the trait's default.
        let versioning = x.cache_versioning.then(|| {
            quote!(
                const CACHE_VERSIONING: bool = true;
            )
        });
        let collection = x.collection_cache_versioning.then(|| {
            quote!(
                const COLLECTION_CACHE_VERSIONING: bool = true;
            )
        });
        let format = x
            .cache_format
            .as_ref()
            .and_then(|format| match format.to_string().as_str() {
                "number" => Some(format_ident!("Number")),
                "nsec" => Some(format_ident!("Nsec")),
                "db" => Some(format_ident!("Db")),
                _ => None,
            })
            .map(
                |variant| quote!(const CACHE_FORMAT: #p::CacheFormat = #p::CacheFormat::#variant;),
            );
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
                #[inline]
                fn __cache_timestamp(&self) -> ::core::option::Option<#p::Timestamp> {
                    [#(#p::CacheStamp::cache_stamp(&self.#stamps)),*].into_iter().flatten().max()
                }
                #[inline]
                fn __collection_timestamp(&self) -> ::core::option::Option<#p::Timestamp> {
                    #p::CacheStamp::cache_stamp(&self.#first_stamp)
                }
            }
        });
        let ignored_names = &x.ignored_names;
        let ignored = x.ignored_columns.then(|| {
            quote! {
                const IGNORED_COLUMNS: bool = true;
                const IGNORED_COLUMN_NAMES: &'static [&'static str] = &[#(#ignored_names),*];
            }
        });
        let view = (!self.writable).then(|| {
            quote!(
                const WRITABLE: bool = false;
            )
        });
        let delimiter = x.param_delimiter.as_ref().map(|d| {
            quote! { const PARAM_DELIMITER: &'static str = #d; }
        });
        let model_name = x.model_name.as_ref().map(|name| {
            let value = match name {
                syn::Expr::Path(path) => quote!(#path()),
                text => quote!(#p::naming::ModelName::new(#text)),
            };
            quote! { #[inline] fn __model_name() -> #p::naming::ModelName { #value } }
        });
        let suffix = x.to_param.as_ref().map(|field| {
            quote! {
                #[inline]
                fn __param_suffix(&self) -> ::core::option::Option<::std::string::String> {
                    #p::ParamText::param_text(&self.#field)
                }
            }
        });
        quote! {
            #versioning
            #collection
            #format
            const CACHE_KEY_NAME: &'static str = #name;
            #ignored
            #view
            #delimiter
            #model_name
            #timestamp
            #suffix
        }
    }

    /// Whether the model implements `Keyed`: one key field or a composite key.
    pub(crate) const fn has_key(&self) -> bool {
        self.key.is_some() || !self.composite.is_empty()
    }

    /// Whether the columns of `query_constraints` order the rows in place of the key (Rails `query_constraints_list`).
    pub(crate) const fn constraints_order(&self) -> bool {
        self.implicit.is_empty() && !self.constraints.is_empty()
    }

    /// `Model::__static_sql`: written for a model with one key column, plain columns, no
    /// single-table inheritance, no soft delete, no `select_star` and no `query_constraints`; the others keep the
    /// trait's default and render every statement.
    pub(crate) fn static_sql(&self) -> Option<Tokens> {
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

    /// The base model of the family, whose name a polymorphic reference to this subtype stores.
    pub(crate) fn family_base(&self) -> Option<&syn::Path> {
        self.sti_within.first().filter(|_| !self.sti_own_base)
    }

    pub(crate) fn generate(&self) -> Result<Tokens> {
        let model_impl = self.model_impl();
        let module = self.module()?;
        let consts = self.consts();
        let new_shape = self.writable.then(|| {
            let (valid, plain, changes) = (
                self.record_valid(),
                self.new_struct(),
                self.changes_struct(),
            );
            quote!(#valid #plain #changes)
        });
        let changes = self.changes();
        let loaded = self.loaded();
        let secure = self.secure_items();
        let morphs = self.morph_enums();
        let delegates = self.delegated_items()?;
        let context_enum = self.context_enum();
        let params = (self.params && self.writable && self.has_key()).then(|| self.params_struct());
        let scope_key = self.scope_key();
        let attached = self
            .framework
            .as_ref()
            .map(|root| accessors(self.model, root, self.attached));
        let console = self.console();
        let (path, orm, private) = (&self.path, &self.krate, &self.private);
        Ok(quote! {
            #[allow(unused_imports)]
            use #path as #orm;
            #[allow(unused_imports)]
            use #path::__private as #private;
            #model_impl
            #scope_key
            #module
            #consts
            #new_shape
            #changes
            #loaded
            #secure
            #morphs
            #delegates
            #context_enum
            #params
            #attached
            #console
        })
    }

    /// The name of a type generated next to the model, at the model's own name in the source.
    pub(crate) fn named(&self, before: &str, after: &str) -> Ident {
        format_ident!(
            "{before}{}{after}",
            self.model_name,
            span = self.model.span()
        )
    }

    pub(crate) fn context_enum_name(&self) -> Ident {
        format_ident!("{}Context", self.model_name)
    }

    /// The names `on = name` rules give, besides `Create` and `Update`.
    pub(crate) fn named_contexts(&self) -> Vec<Ident> {
        let mut names: Vec<Ident> = Vec::new();
        let validator_contexts = self.validators.iter().flat_map(|v| v.contexts.iter());
        let rule_contexts = self
            .fields
            .iter()
            .chain(self.transients.iter())
            .flat_map(|f| f.rules.iter())
            .flat_map(|r| r.contexts.iter().chain(&r.except));
        for c in rule_contexts
            .chain(validator_contexts)
            .chain(self.contexts.iter())
        {
            if c != "Create" && c != "Update" && !names.contains(c) {
                names.push(c.clone());
            }
        }
        names
    }

    pub(crate) fn has_rules(&self) -> bool {
        self.fields
            .iter()
            .chain(self.transients.iter())
            .any(|f| !f.rules.is_empty())
            || !self.validators.is_empty()
            || !self.contexts.is_empty()
            || self.secure.iter().any(|decl| decl.validations)
            || self
                .relations
                .iter()
                .any(|r| r.required.is_some() || r.presence || r.required_one || r.size.is_some())
            || self
                .fields
                .iter()
                .any(|f| matches!(&f.kind, FieldKind::Morph(m) if m.required.is_some()))
    }

    /// `<Model>Context`: the contexts a write of this model can run its rules in.
    pub(crate) fn context_enum(&self) -> Option<Tokens> {
        if !self.has_rules() {
            return None;
        }
        let vis = self.vis;
        let name = self.context_enum_name();
        let named = self.named_contexts();
        let snakes: Vec<String> = named.iter().map(|n| snake_case(&n.to_string())).collect();
        let indexes: Vec<u32> = (2..).take(named.len()).collect();
        let p = &self.private;
        let home = format_ident!("__{}_context", snake_case(&self.model_name));
        Some(quote! {
            // In a module for its derived impls, which would be in the user's own otherwise.
            #[doc(hidden)]
            mod #home {
                /// The validation contexts of this model (`on = ..`).
                #[allow(dead_code)]
                #[derive(Clone, Copy, Debug, PartialEq, Eq)]
                pub enum #name {
                    /// An insert.
                    Create,
                    /// An update of a stored row.
                    Update,
                    #(#[doc = "A named context."] #named,)*
                }
            }
            #[doc(inline)]
            #[allow(unused_imports)]
            #vis use #home::#name;

            impl #p::ValidationContext for #name {
                #[inline]
                fn mask(self) -> u64 {
                    1u64 << (self as u32)
                }
                #[inline]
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
                #[inline]
                pub fn __mask_of(name: #p::ContextName) -> u64 {
                    match name.__as_str() {
                        "create" => 1,
                        "update" => 2,
                        "" => #p::NO_CONTEXT,
                        #(#snakes => 1u64 << #indexes,)*
                        _ => 0,
                    }
                }
            }
        })
    }

    // -- scope key and CTE shape ---------------------------

    /// `ScopeKey`: the table name's 64-bit FNV-1a hash as 32 base-4 digit types
    /// in a balanced tree, so `Cond<Self> & Cond<Self>` stays `Cond<Self>`. `Shaped`: the row type a
    /// select must have to be this model's common table expression.
    pub(crate) fn scope_key(&self) -> Tokens {
        let p = &self.private;
        let model = self.model;
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.table.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        let mut keys: Vec<Tokens> = (0..32)
            .map(|n| match (hash >> (2 * n)) & 3 {
                0 => quote!(#p::Q0),
                1 => quote!(#p::Q1),
                2 => quote!(#p::Q2),
                _ => quote!(#p::Q3),
            })
            .collect();
        while keys.len() > 1 {
            keys = keys
                .chunks(2)
                .map(|pair| quote!(#p::H<#(#pair),*>))
                .collect();
        }
        let key = &keys[0];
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
}
