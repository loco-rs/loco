//! Field attributes: `#[polymorphic]`, `#[column(..)]`, `delegate`, and the fields `#[model]` adds itself.

use crate::*;

/// `special_case` is the context variant `SpecialCase`.
pub(crate) fn context_variant(name: &Ident) -> Ident {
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
pub(crate) fn context_variants(value: &Expr) -> Result<Vec<Ident>> {
    let names: Vec<&Expr> = match value {
        Expr::Array(array) => array.elems.iter().collect(),
        other => vec![other],
    };
    names
        .into_iter()
        .map(|name| match name {
            Expr::Path(path) if path.path.get_ident().is_some() => {
                Ok(context_variant(path.path.get_ident().unwrap()))
            }
            _ => Err(Error::new(
                name.span(),
                "expected a context name such as `create`",
            )),
        })
        .collect()
}

pub(crate) fn parse_morph(attr: &Attribute, field_ty: &Type) -> Result<MorphInfo> {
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
                            "a `#[polymorphic]` `dependent` is `delete` (through the target's own delete)",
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

pub(crate) fn parse_field(field: &mut syn::Field, krate: &Tokens) -> Result<FieldInfo> {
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
    let mut param_skip = false;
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
        } else if attr.path().is_ident("primary_key") {
            key_attr = true;
        } else if attr.path().is_ident("polymorphic") || attr.path().is_ident("morph_to") {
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
/// `#[delegated_type(role(A, B), over = field)]` (D235): a typed closed set of delegates that
/// reads one `#[polymorphic]` field.
pub(crate) struct DelegatedDecl {
    pub(crate) role: Ident,
    pub(crate) types: Vec<syn::Path>,
    /// The `#[polymorphic]` field whose two columns store the reference (default: the role).
    pub(crate) over: Ident,
}

pub(crate) fn parse_delegated(attr: &Attribute) -> Result<DelegatedDecl> {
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
pub(crate) fn replace_self_type(ty: &mut syn::Type, name: &syn::Ident) {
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
pub(crate) fn inject_implied_fields(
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
