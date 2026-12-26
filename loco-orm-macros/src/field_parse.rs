//! Field attributes: `#[polymorphic]`, `#[column(..)]`, `delegate`, and the fields `#[model]` adds itself.

use crate::{
    args::Given, crate_tokens, dangerous_name, format_ident, int_value, is_date, is_integer,
    is_naive_datetime, is_string, is_timestamp, last_ident, option_ident, option_inner,
    parse_validate, path_value, quote, string_value, Attribute, Error, Expr, FieldInfo, FieldKind,
    Generate, Ident, IdentExt, Meta, MorphInfo, MorphTarget, ParseStream, Parser, PasswordCost,
    Punctuated, RelationDecl, RelationKind, Result, Rule, RuleNames, SecureDigest, Spanned, Stamp,
    ToTokens, Token, Tokens, Type, RESERVED,
};

/// `special_case` is the context variant `SpecialCase`.
pub fn context_variant(name: &Ident) -> Ident {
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

/// `on = create` / `on = [create, special_case]`: the context variants named by an `on` value.
pub fn context_variants(value: &Expr) -> Result<Vec<Ident>> {
    let names: Vec<&Expr> = match value {
        Expr::Array(array) => array.elems.iter().collect(),
        other => vec![other],
    };
    names
        .into_iter()
        .map(|name| {
            if let Expr::Path(path) = &name
                && let Some(ident) = path.path.get_ident()
            {
                return Ok(context_variant(ident));
            }
            Err(Error::new(
                name.span(),
                "expected a context name such as `create`",
            ))
        })
        .collect()
}

pub fn parse_morph(attr: &Attribute, field_ty: &Type) -> Result<MorphInfo> {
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
    let mut dependent = None;
    let mut ensuring_owner_was = None;
    let mut id_text = false;
    for meta in metas {
        let (path, stored) = match &meta {
            // `primary_key = name`: the previous target is referenced by that column.
            Meta::NameValue(pair) if pair.path.is_ident("primary_key") => {
                let column = option_ident(pair.path.require_ident()?, pair.value.clone())?;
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
                touch = true;
                touch_columns.push(option_ident(
                    pair.path.require_ident()?,
                    pair.value.clone(),
                )?);
                continue;
            }
            // `dependent = delete`: the target is destroyed with this record (`destroy_async`: by a job).
            Meta::NameValue(pair) if pair.path.is_ident("dependent") => {
                match &pair.value {
                    Expr::Path(value)
                        if value.path.is_ident("delete")
                            || value.path.is_ident("destroy_async") =>
                    {
                        dependent = value.path.get_ident().cloned();
                    }
                    other => {
                        return Err(Error::new(
                            other.span(),
                            "a `#[polymorphic]` `dependent` is `delete` (through the target's own delete) or `destroy_async` (the same, by a job after the commit)",
                        ));
                    }
                }
                continue;
            }
            Meta::NameValue(pair) if pair.path.is_ident("ensuring_owner_was") => {
                ensuring_owner_was = Some((
                    pair.path.require_ident()?.clone(),
                    path_value(
                        &pair.value,
                        "`ensuring_owner_was` is the path of a function taking the owner and answering a bool (`loco_orm::destroyed`)",
                    )?,
                ));
                continue;
            }
            // `foreign_type = imageable_class`, `foreign_key = imageable_identifier`: the two
            // columns when they are not `<field>_type` and `<field>_id`.
            Meta::NameValue(pair)
                if pair.path.is_ident("foreign_type") || pair.path.is_ident("foreign_key") =>
            {
                let key = pair.path.require_ident()?;
                let column = option_ident(key, pair.value.clone())?.unraw().to_string();
                if key == "foreign_type" {
                    foreign_type = Some(column);
                } else {
                    foreign_key = Some(column);
                }
                continue;
            }
            // `id = (title, author)`: the composite key of the targets, one column each.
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
                counter_cache = Some(option_ident(
                    pair.path.require_ident()?,
                    pair.value.clone(),
                )?);
                continue;
            }
            Meta::Path(path) if path.is_ident("no_from") => {
                no_from = true;
                continue;
            }
            // `scope = f`: a typed scope over every target.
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
    if let Some((key, _)) = &ensuring_owner_was
        && dependent
            .as_ref()
            .is_none_or(|how: &Ident| how != "destroy_async")
    {
        return Err(Error::new(
            key.span(),
            format!("`{key}` goes with `dependent = destroy_async`"),
        ));
    }
    if targets.is_empty() {
        return Err(Error::new(
            attr.span(),
            "`#[polymorphic]` needs at least one target model",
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
            "a `#[polymorphic]` field needs a named enum type",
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
        ensuring_owner_was: ensuring_owner_was.map(|(_, path)| path),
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

pub fn parse_field(field: &mut syn::Field, krate: &Tokens) -> Result<FieldInfo> {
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
    // `#[column(decimal(p, s))]`: the scale Rails rounds an assigned decimal to.
    let mut decimal_scale: Option<u32> = None;
    let mut secure_token: Option<usize> = None;
    let mut secure_password: Option<SecureDigest> = None;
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
    let mut param_skip = false;
    let mut gen_col = false;
    let mut morph_attr = None;
    let mut rules: Vec<Rule> = Vec::new();
    // Read last: a rule names its column, which `#[column(name = ..)]` may set after it.
    let mut validate_attrs = Vec::new();
    let mut kept = Vec::new();
    let mut given = Given::default();
    for attr in std::mem::take(&mut field.attrs) {
        if attr.path().is_ident("column") {
            let metas = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            for meta in metas {
                let option = meta
                    .path()
                    .get_ident()
                    .map(std::string::ToString::to_string)
                    .unwrap_or_default();
                given.once(&option, meta.span())?;
                match (option.as_str(), &meta) {
                    ("default", Meta::Path(_)) => has_default = true,
                    ("default_function", Meta::Path(_)) => {
                        has_default = true;
                        default_function = true;
                    }
                    ("stored", Meta::List(list)) => {
                        let (parent, keys) = list.parse_args_with(|input: ParseStream<'_>| {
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
                        generate = Some(Generate::Path(path_value(
                            &pair.value,
                            "`generate` takes the path of a `fn() -> T`, for example `generate = Uuid::new_v4`",
                        )?));
                    }
                    ("normalize", Meta::NameValue(pair)) => {
                        normalize = Some(path_value(
                            &pair.value,
                            "`normalize` takes the path of a function, for example `normalize = str::trim`-like `fn(String) -> String`",
                        )?);
                    }
                    ("apply_to_nil", Meta::Path(_)) => normalize_nil = true,
                    ("secure_password", Meta::Path(_)) => {
                        secure_password = Some(SecureDigest::default());
                    }
                    ("secure_password", Meta::List(list)) => {
                        let mut digest = SecureDigest::default();
                        for inner in
                            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?
                        {
                            match &inner {
                                Meta::NameValue(pair) if pair.path.is_ident("cost") => {
                                    let cost = int_value(&pair.value, "the cost is an integer")?;
                                    if !(4..=31).contains(&cost) {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "a bcrypt cost is 4 to 31",
                                        ));
                                    }
                                    digest.cost = PasswordCost::Declared(cost);
                                }
                                Meta::NameValue(pair) if pair.path.is_ident("algorithm") => {
                                    let named = |name: &str| {
                                        matches!(&pair.value, Expr::Path(path) if path.path.is_ident(name))
                                    };
                                    digest.argon2id = named("argon2id");
                                    if !digest.argon2id && !named("bcrypt") {
                                        return Err(Error::new(
                                            pair.value.span(),
                                            "the algorithm is `argon2id` or `bcrypt`",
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
                                                secure_reset_expires = Some(int_value(
                                                    &pair.value,
                                                    "`expires_in` is a number of seconds",
                                                )?);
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
                                        "`secure_password` takes `algorithm = argon2id`, `cost = n`, `reset_token = false` and `reset_token(expires_in = secs)`",
                                    ))
                                }
                            }
                        }
                        secure_password = Some(digest);
                    }
                    ("initial", Meta::NameValue(pair)) => {
                        initial = Some(path_value(
                            &pair.value,
                            "`initial` takes the path of a `fn() -> T`, for example `initial = default_name`",
                        )?);
                    }
                    ("precision", Meta::NameValue(pair)) => {
                        // `#[column(precision = n)]`: a time column keeps `n` fractional
                        // digits, as Rails' `precision:` casts on assignment. It is a
                        // `normalize` with the type's truncation.
                        let digits: u32 = int_value(
                            &pair.value,
                            "`precision` takes a number of fractional digits, `precision = 3`",
                        )?;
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
                                    secure_initialize = true;
                                }
                                Meta::NameValue(pair) if pair.path.is_ident("length") => {
                                    length =
                                        int_value(&pair.value, "the token length is an integer")?;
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
                    ("char", Meta::NameValue(pair)) => {
                        let width: u32 =
                            int_value(&pair.value, "`char` takes the column width, `char = 8`")?;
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
                    ("char", _) => {
                        return Err(Error::new(
                            meta.span(),
                            "`char` takes the column width, `char = 8`",
                        ));
                    }
                    ("max_len", _) => {
                        return Err(Error::new(
                            meta.span(),
                            "a model does not hold a column's length: the migration does (`t.string(\"code\").limit(n)`), and `#[validate(length(maximum = n))]` checks a value",
                        ));
                    }
                    _ => {
                        return Err(Error::new(meta.span(), "unknown `#[column]` option"));
                    }
                }
            }
        } else if attr.path().is_ident("transient") {
            transient = true;
            if !matches!(attr.meta, Meta::List(_)) {
                attr.meta.require_path_only()?;
            } else {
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
        } else if attr.path().is_ident("primary_key") {
            attr.meta.require_path_only()?;
            key_attr = true;
        } else if attr.path().is_ident("polymorphic") || attr.path().is_ident("morph_to") {
            morph_attr = Some(attr);
        } else if attr.path().is_ident("timestamp") {
            let which: Ident = attr.parse_args()?;
            match which.to_string().as_str() {
                "none" if name == "created_at" || name == "updated_at" => unmanaged = true,
                "none" => {
                    return Err(Error::new(
                        which.span(),
                        "only `created_at` and `updated_at` are managed by their name: this field needs no `#[timestamp(none)]`",
                    ));
                }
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
            attr.meta.require_path_only()?;
            lock_version = true;
        } else if attr.path().is_ident("validate") {
            validate_attrs.push(attr);
        } else if attr.path().is_ident("soft_delete") {
            attr.meta.require_path_only()?;
            soft_delete = true;
        } else if attr.path().is_ident("param") {
            let which: Ident = attr.parse_args()?;
            if which != "skip" {
                return Err(Error::new(which.span(), "expected `#[param(skip)]`"));
            }
            param_skip = true;
        } else {
            kept.push(attr);
        }
    }
    for attr in &validate_attrs {
        let names = RuleNames {
            column: if transient {
                format!("~{name}")
            } else {
                column.clone()
            },
            key: if transient { &name } else { &column },
        };
        rules.extend(parse_validate(
            attr,
            &ident,
            &names,
            krate,
            is_string(&field.ty) || crate::field_info::is_encrypted_text(&field.ty),
            &field.ty,
        )?);
    }
    field.attrs = kept;
    if transient {
        given.refuse(
            &[
                "default",
                "default_function",
                "stored",
                "readonly",
                "generated",
                "generate",
                "normalize",
                "secure_token",
                "precision",
                "char",
                "decimal",
            ],
            |name| {
                format!("`{name}` is for a column, and a `#[transient]` attribute has none: a value it starts with is `initial = f`")
            },
        )?;
    }
    if normalize.is_none() {
        given.refuse(&["apply_to_nil"], |_| {
            "`apply_to_nil` goes with `normalize = f`: it hands `f` a NULL too".into()
        })?;
    }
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
            "`#[lock_version]` cannot also be a timestamp or a `#[polymorphic]`",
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
            "`#[soft_delete]` is a plain deletion marker: not a managed timestamp, the key, a lock version or a `#[polymorphic]`",
        ));
    }
    if lock_version && !is_integer(&ty) {
        return Err(Error::new_spanned(
            &field.ty,
            "`#[lock_version]` needs an integer field (`i32` or `i64`, or an `Option` of one)",
        ));
    }
    let timestamp_name = name == "created_at" || name == "updated_at";
    // `created_at` / `updated_at` are managed whether the column is NOT NULL or nullable (Rails allows a NULL stamp).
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
        // Only a `Timestamp` field of that name is managed. Any other
        // type would be written with the clock's timestamp, so it is refused.
        return Err(Error::new_spanned(
            &field.ty,
            format!(
                "`{name}` is managed by Loco and must be `Timestamp`; \
                 add `#[timestamp(none)]` to manage this column yourself"
            ),
        ));
    }
    // `generate = f` may fill a key (a `Uuid` primary key); the bare callback form may not.
    let key_field = key_attr || name == "id";
    if generate.is_some()
        && (managed
            || (key_field && !matches!(generate, Some(Generate::Path(_))))
            || lock_version
            || morph_attr.is_some())
    {
        return Err(Error::new(
            field.span(),
            "`#[column(generate)]` is for a plain column (a key takes `generate = f`), not a managed timestamp, a lock version or a `#[polymorphic]`",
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
    // `precision`, `decimal(p, s)` and `char` are normalizers of their own (`helper[_opt]::<args>`).
    for (args, helper, conflict) in [
        (precision.map(|digits| format!("{digits}, _")), "truncate_to", "`precision` is a normalizer of its own; it does not go with `normalize = ..`"),
        (decimal_scale.map(|scale| scale.to_string()), "round_decimal", "`decimal(p, s)` is a normalizer of its own; it does not go with `normalize = ..` or `precision`"),
        (char_len.map(|width| width.to_string()), "pad_char", "`char` is a normalizer of its own; it does not go with `normalize = ..` or `precision`"),
    ] {
        let Some(args) = args else { continue };
        if normalize.is_some() {
            return Err(Error::new(field.span(), conflict));
        }
        if helper == "pad_char" && !is_string(&ty) {
            return Err(Error::new(
                field.ty.span(),
                "`#[column(char = N)]` is for a `String` (or `Option<String>`) field",
            ));
        }
        let opt = if nullable { "_opt" } else { "" };
        let text = format!("{krate}::types::{helper}{opt}::<{args}>");
        normalize = Some(syn::parse_str::<syn::Path>(&text)?);
    }
    let kind = match morph_attr {
        // A loaded reference has an accessor too.
        Some(_) if dangerous_name(&name) => {
            return Err(Error::new(
                ident.span(),
                format!("polymorphic reference `{name}` collides with a model verb"),
            ));
        }
        // `Option<Morph>`: both columns are NULL together.
        Some(attr) => FieldKind::Morph(Box::new(parse_morph(&attr, &ty)?)),
        None => FieldKind::Plain,
    };
    Ok(FieldInfo {
        ident,
        vis: field.vis.clone(),
        ty,
        encrypts: false,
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
        param_skip,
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
/// `#[delegated_type(role(A, B), over = field)]`: a typed closed set of delegates that
/// reads one `#[polymorphic]` field.
pub struct DelegatedDecl {
    pub(crate) role: Ident,
    pub(crate) types: Vec<syn::Path>,
    /// The `#[polymorphic]` field whose two columns store the reference (default: the role).
    pub(crate) over: Ident,
}

pub fn parse_delegated(attr: &Attribute) -> Result<DelegatedDecl> {
    attr.parse_args_with(|input: ParseStream<'_>| {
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
        let over = if input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let key: Ident = input.parse()?;
            if key != "over" {
                return Err(Error::new(
                    key.span(),
                    "unknown `#[delegated_type]` option: only `over = field` is taken (the columns are the morph field's)",
                ));
            }
            input.parse::<Token![=]>()?;
            input.parse()?
        } else {
            role.clone()
        };
        Ok(DelegatedDecl { role, types, over })
    })
}

// #[model]

/// Rewrite a bare `Self` inside a field type (`Id<Self>`, `Option<Id<Self>>`) to the model's name.
pub fn replace_self_type(ty: &mut syn::Type, name: &syn::Ident) {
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

/// Rails-style: declarations imply columns. A lone `belongs_to(rel: Parent)` adds
/// `rel_id: Id<Parent>` (`Option` when `optional`), `#[model(timestamps)]` adds
/// `created_at` / `updated_at`, and a `has_many(.., counter_cache)` adds its `i64` count column
/// (default 0). A field the struct lists itself always wins, so nothing already written changes.
pub fn inject_implied_fields(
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
        #[allow(clippy::expect_used, reason = "`pub name: ty` always parses")]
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
