//! `#[db_enum]` and `#[sti_enum]`.

use crate::{
    crate_path, crate_tokens, quote, snake_case, Error, Expr, Fields, IdentExt, ItemEnum, Meta,
    Punctuated, Result, Span, Spanned, ToTokens, Token, Tokens,
};

/// One `on(Model::column, ..)` binding of a `#[db_enum]`: Rails' `enum :column, [..], prefix:, suffix:, scopes:,
/// instance_methods:` on the model that owns the column.
pub struct EnumBinding {
    pub(crate) model: syn::Path,
    pub(crate) column: syn::Ident,
    pub(crate) prefix: Option<String>,
    pub(crate) suffix: Option<String>,
    pub(crate) scopes: bool,
    pub(crate) instance_methods: bool,
}

/// `prefix = true` (the column's name), `prefix = "in"` (that text).
pub fn enum_affix(value: &Expr, column: &str) -> Result<Option<String>> {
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

pub fn enum_binding(list: &syn::MetaList) -> Result<EnumBinding> {
    let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut iter = metas.iter();
    let Some(Meta::Path(target)) = iter.next() else {
        return Err(Error::new(
            list.span(),
            "`on(Model::column, ..)` starts with the column: `on(Book::status)`",
        ));
    };
    let mut segments: Vec<_> = target.segments.iter().cloned().collect();
    let Some(tail) = segments.pop() else {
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
    let column = tail.ident;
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
pub const RESERVED_CLASS_METHODS: &[(&str, &str)] = &[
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

pub const RESERVED_INSTANCE_METHODS: &[&str] =
    &["id", "valid", "save", "change", "reload", "delete"];

/// Enum (column) names Rails refuses: `columns`, `logger` and `attributes` are methods of every model.
pub const RESERVED_ENUM_NAMES: &[(&str, bool)] =
    &[("column", true), ("logger", false), ("attributes", false)];

/// The scopes, predicates and bang setters Rails' `enum` generates for one bound column.
pub fn enum_methods(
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
                #[inline]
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
                    #[inline]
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
                #[inline]
                pub fn #predicate(&self) -> bool {
                    #krate::__private::EnumHolds::holds(&self.#column, &#enum_name::#variant)
                }
                /// Store this value and return the saved row (Rails' generated bang setter).
                #[allow(non_snake_case)]
                #[inline]
                pub async fn #setter<X>(&self, db: &X) -> #krate::Result<#model>
                where
                    X: #krate::Executor + #krate::__private::Suits<<#model as #krate::Model>::Write>,
                {
                    <#model as #krate::__private::Record>::change(self)
                        .set(#model::#column, #enum_name::#variant)
                        .__in_update(db)
                        .await
                }
            });
        }
    }
    let warnings_fn = syn::Ident::new(&format!("{}_enum_warnings", column.unraw()), column.span());
    let block = quote! {
        impl #model {
            #(#items)*
            /// What Rails logs when the enum's values clash with the generated negative scopes.
            #[inline]
            pub fn #warnings_fn() -> ::std::vec::Vec<&'static str> {
                ::std::vec![#(#warnings),*]
            }
        }
    };
    Ok(crate::terminals::in_place(krate, block))
}

pub fn db_enum_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    // The Rails keys of the enum (`EnumLabels`): `#[label]`, or the stored text for a text or native enum and
    // the `snake_case` variant name for an integer, float or boolean one.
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
                Meta::Path(path)
                    if ["int", "float", "bool"]
                        .iter()
                        .any(|kind| path.is_ident(kind)) =>
                {
                    by_name = true;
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
        // `#[label("red")]` is read below, for every kind of enum.
        variant
            .attrs
            .retain(|a| !a.path().is_ident("method_name") && !a.path().is_ident("label"));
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
            if attr.path().is_ident("label") {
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
    Ok(crate::own_scope::move_impls(quote! {
        #core
        #(#methods)*
        impl #krate::__private::CastInput for #name {
            fn cast_input(
                input: #krate::types::AttributeInput,
            ) -> #krate::Result<::core::option::Option<Self>> {
                #krate::__private::cast_enum(input)
            }
        }
        impl #krate::__private::EnumLabels for #name {
            const LABELS: &'static [&'static str] = &[#(#labels),*];
            #[inline]
            fn label(&self) -> &'static str {
                match self { #(#name::#idents => #labels,)* }
            }
            #[inline]
            fn from_label(label: &str) -> ::core::option::Option<Self> {
                match label {
                    #(#labels => ::core::option::Option::Some(#name::#idents),)*
                    _ => ::core::option::Option::None,
                }
            }
        }
    }))
}

pub fn db_enum_core(args: Tokens, input: Tokens) -> Result<Tokens> {
    let mut krate = None;
    let mut int = false;
    let mut float = false;
    let mut boolean = false;
    let mut native: Option<syn::LitStr> = None;
    if !args.is_empty() {
        let metas =
            syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
        for meta in &metas {
            match meta {
                Meta::Path(path) if path.is_ident("text") => {}
                Meta::Path(path) if path.is_ident("int") => int = true,
                Meta::Path(path) if path.is_ident("float") => float = true,
                Meta::Path(path) if path.is_ident("bool") => boolean = true,
                Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                    krate = Some(crate_path(&pair.value)?);
                }
                // `native = "mood"`: a PostgreSQL `CREATE TYPE mood AS ENUM` column.
                Meta::NameValue(pair) if pair.path.is_ident("native") => {
                    native = Some(syn::parse2(pair.value.to_token_stream())?);
                }
                _ => {
                    return Err(Error::new(
                        meta.span(),
                        "only `#[db_enum(text)]`, `#[db_enum(int)]`, `#[db_enum(float)]`, `#[db_enum(bool)]`, `#[db_enum(native = \"type_name\")]` (and `crate = path`) are supported",
                    ));
                }
            }
        }
    }
    let mut item: ItemEnum = syn::parse2(input)?;
    // A serde derive names the variants as they are stored (`InProgress` is `"in_progress"`).
    let has = |a: &syn::Attribute, what: &str| a.to_token_stream().to_string().contains(what);
    let serde = item
        .attrs
        .iter()
        .any(|a| a.path().is_ident("derive") && (has(a, "Serialize") || has(a, "Deserialize")));
    if serde
        && !item
            .attrs
            .iter()
            .any(|a| a.path().is_ident("serde") && has(a, "rename_all"))
    {
        item.attrs
            .push(syn::parse_quote!(#[serde(rename_all = "snake_case")]));
    }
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
    if boolean {
        return db_enum_bool(item, &p);
    }
    let mut variants = Vec::new();
    let mut stored = Vec::new();
    // `#[also("Legacy")]`: another text that reads as this variant (Rails' `find_sti_class` override mapping a stored name to a
    // class); it is never written.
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
        // name: a Rails STI class name, say.
        let mut text = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut variant.attrs) {
            if attr.path().is_ident("stored") {
                let lit: syn::LitStr = attr.parse_args()?;
                text = Some(lit.value());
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
    let (logical, to_bind, from_text, label) = native.as_ref().map_or_else(
        || {
            (
                quote!(#p::LogicalType::Text),
                quote!(#p::Bind::Text(::std::string::String::from(#p::DbEnum::as_db(self)))),
                quote!(#p::Bind::Text(text)),
                quote!(row.get_string(index)?),
            )
        },
        |ty| {
            (
                quote!(#p::LogicalType::Enum(#ty)),
                quote!(#p::Bind::Enum(#ty, ::std::string::String::from(#p::DbEnum::as_db(self)))),
                quote!(#p::Bind::Text(text) | #p::Bind::Enum(_, text)),
                quote!(row.get_enum_label(index)?),
            )
        },
    );
    // A native enum is also an array element: `Vec<Mood>` is `mood[]`.
    let array_item = native.as_ref().map(|ty| {
        quote! {
            impl #p::ArrayItem for #name {
                const ELEMENT: #p::Element = #p::Element::Enum(#ty, ::core::concat!(#ty, "[]"));
                #[inline]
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
    let tail = scalar_enum_impls(
        &p,
        name,
        &name_text,
        &logical,
        &to_bind,
        &quote!(#from_text => <#name as #p::DbEnum>::from_db(text)),
        &label,
        &quote!(<#name as #p::DbEnum>::from_db(&text)),
        "text",
    );
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        #array_item

        impl #p::DbEnum for #name {
            const VALUES: &'static [&'static str] = &[#(#stored,)*];
            #[inline]
            fn as_db(&self) -> &'static str {
                match self {
                    #(#name::#variants => #stored,)*
                }
            }
            #[inline]
            fn from_db(value: &str) -> ::core::option::Option<Self> {
                match value {
                    #(#stored => ::core::option::Option::Some(#name::#variants),)*
                    #(#also_text => ::core::option::Option::Some(#name::#also_variant),)*
                    _ => ::core::option::Option::None,
                }
            }
        }

        #tail
    })
}

/// The `SqlType` impl and operand impls of a scalar enum: `fetch` reads the stored value as an
/// option, `parse` turns the fetched `bound` into the variant.
#[allow(clippy::too_many_arguments)]
fn scalar_enum_impls(
    p: &Tokens,
    name: &syn::Ident,
    name_text: &str,
    logical: &Tokens,
    to_bind: &Tokens,
    from_bind_arm: &Tokens,
    fetch: &Tokens,
    parse: &Tokens,
    bound: &str,
) -> Tokens {
    let bound = syn::Ident::new(bound, proc_macro2::Span::call_site());
    quote! {
        impl #p::SqlType for #name {
            #[inline]
            fn decode_optional(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                #p::unknown_enum_is_null(row, index, <Self as #p::SqlType>::decode(row, index))
            }
            const LOGICAL: #p::LogicalType = #logical;
            #[inline]
            fn to_bind(&self) -> #p::Bind {
                #to_bind
            }
            #[inline]
            fn from_bind(bind: &#p::Bind) -> ::core::option::Option<Self> {
                match bind {
                    #from_bind_arm,
                    _ => ::core::option::Option::None,
                }
            }
            #[inline]
            fn decode(row: &#p::Row, index: usize) -> #p::Result<::core::option::Option<Self>> {
                match #fetch {
                    ::core::option::Option::None => {
                        ::core::result::Result::Ok(::core::option::Option::None)
                    }
                    ::core::option::Option::Some(#bound) => match #parse {
                        ::core::option::Option::Some(value) => {
                            ::core::result::Result::Ok(::core::option::Option::Some(value))
                        }
                        ::core::option::Option::None => {
                            ::core::result::Result::Err(#p::Error::Decode {
                                model: "",
                                column: ::std::format!("#{}", index),
                                message: ::std::format!(
                                    "`{}` is not a value of `{}`", #bound, #name_text
                                ),
                            })
                        }
                    },
                }
            }
        }

        impl<X, T> #p::Present<X, T> for #name {}
        impl<X: #p::IntoExpr<Type = #name>> #p::Operand<X, #name> for #name {
            type Out = X::Scope;
            type Null = #p::NotNull;
            #[inline]
            fn operand_node(self) -> #p::Fragment {
                #p::Fragment::from(#p::SqlType::to_bind(&self))
            }
        }

        impl<X> #p::Value<X, #name> for #name {
            #[inline]
            fn into_bind(self) -> #p::Bind {
                #p::SqlType::to_bind(&self)
            }
        }
    }
}

/// `#[db_enum(int)]`: a unit-variant enum stored in an integer column. Every variant names
/// its stored integer as its discriminant (`Reading = 2`), like Rails' `enum :x, { reading: 2 }`.
pub fn db_enum_int(item: &ItemEnum, p: &Tokens) -> Result<Tokens> {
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
    let tail = scalar_enum_impls(
        p,
        name,
        &name_text,
        &quote!(#p::LogicalType::Integer),
        &quote!(#p::Bind::I32(#p::DbIntEnum::as_int(self))),
        &quote!(#p::Bind::I32(value) => <#name as #p::DbIntEnum>::from_int(*value)),
        &quote!(row.get_i32(index)?),
        &quote!(<#name as #p::DbIntEnum>::from_int(stored)),
        "stored",
    );
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        impl #p::DbIntEnum for #name {
            const VALUES: &'static [i32] = &[#(#values,)*];
            #[inline]
            fn as_int(&self) -> i32 {
                match self {
                    #(#name::#variants => #values,)*
                }
            }
            #[inline]
            fn from_int(value: i32) -> ::core::option::Option<Self> {
                match value {
                    #(#values => ::core::option::Option::Some(#name::#variants),)*
                    _ => ::core::option::Option::None,
                }
            }
        }

        #tail
    })
}

/// `#[db_enum(float)]`: a unit-variant enum stored in a float column. Every variant names its
/// stored value with `#[stored(0.5)]`, like Rails' `enum :rating, { medium: 0.5 }`.
pub fn db_enum_float(mut item: ItemEnum, p: &Tokens) -> Result<Tokens> {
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
    let tail = scalar_enum_impls(
        p,
        name,
        &name_text,
        &quote!(#p::LogicalType::Double),
        &quote!(#p::Bind::F64(#p::DbFloatEnum::as_float(self))),
        &quote!(#p::Bind::F64(value) => <#name as #p::DbFloatEnum>::from_float(*value)),
        &quote!(row.get_f64(index)?),
        &quote!(<#name as #p::DbFloatEnum>::from_float(stored)),
        "stored",
    );
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        impl #p::DbFloatEnum for #name {
            const VALUES: &'static [f64] = &[#(#values,)*];
            #[inline]
            fn as_float(&self) -> f64 {
                match self {
                    #(#name::#variants => #values,)*
                }
            }
            #[inline]
            fn from_float(value: f64) -> ::core::option::Option<Self> {
                #(if value == #values { return ::core::option::Option::Some(#name::#variants); })*
                ::core::option::Option::None
            }
        }

        #tail
    })
}

/// `#[db_enum(bool)]`: a unit-variant enum stored in a boolean column. Every variant names its
/// stored value with `#[stored(true)]`, like Rails' `enum :status, { enabled: true, disabled: false }`.
pub fn db_enum_bool(mut item: ItemEnum, p: &Tokens) -> Result<Tokens> {
    let name = item.ident.clone();
    let name = &name;
    let name_text = name.to_string();
    let mut variants = Vec::new();
    let mut values: Vec<bool> = Vec::new();
    for variant in &mut item.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(bool)]` variants cannot hold data",
            ));
        }
        let mut value = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut variant.attrs) {
            if attr.path().is_ident("stored") {
                let lit: syn::LitBool = attr.parse_args()?;
                value = Some(lit.value);
            } else {
                kept.push(attr);
            }
        }
        variant.attrs = kept;
        let Some(value) = value else {
            return Err(Error::new(
                variant.span(),
                "`#[db_enum(bool)]` needs `#[stored(true)]` or `#[stored(false)]` on every variant",
            ));
        };
        if values.contains(&value) {
            return Err(Error::new(
                variant.span(),
                format!("the stored boolean {value} is used by two variants"),
            ));
        }
        values.push(value);
        variants.push(variant.ident.clone());
    }
    let tail = scalar_enum_impls(
        p,
        name,
        &name_text,
        &quote!(#p::LogicalType::Bool),
        &quote!(#p::Bind::Bool(#p::DbBoolEnum::as_bool(self))),
        &quote!(#p::Bind::Bool(value) => <#name as #p::DbBoolEnum>::from_bool(*value)),
        &quote!(row.get_bool(index)?),
        &quote!(<#name as #p::DbBoolEnum>::from_bool(stored)),
        "stored",
    );
    Ok(quote! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #item

        impl #p::DbBoolEnum for #name {
            const VALUES: &'static [bool] = &[#(#values,)*];
            #[inline]
            fn as_bool(&self) -> bool {
                match self {
                    #(#name::#variants => #values,)*
                }
            }
            #[inline]
            fn from_bool(value: bool) -> ::core::option::Option<Self> {
                #(if value == #values { return ::core::option::Option::Some(#name::#variants); })*
                ::core::option::Option::None
            }
        }

        #tail
    })
}

/// The `f64` of a float literal, optionally negative (`#[stored(-0.5)]`).
pub fn float_literal(expr: &Expr) -> Result<f64> {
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
pub fn int_discriminant(expr: &Expr) -> Result<i32> {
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

pub fn sti_enum_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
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
    Ok(crate::own_scope::move_impls(quote! {
        #[derive(Clone, Debug)]
        #item

        #[#p::terminals(crate = #p)]
        impl #name {
            /// The family member a base row is: its subtype's model, by the discriminator.
            #[inline]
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
            #[inline]
            pub const fn kind(&self) -> ::core::option::Option<#kind> {
                match self {
                    #(#kinds,)*
                }
            }

            /// Every row of the query, each as its subtype. An unknown discriminator is
            /// `Error::Decode`.
            #[inline]
            pub async fn all<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::vec::Vec<Self>> {
                let mut __out = ::std::vec::Vec::new();
                for __row in __query.__in_all(__db).await? {
                    __out.push(Self::from_base(__row)?);
                }
                ::core::result::Result::Ok(__out)
            }

            /// Rails' `inspect` of the record: its own subtype's text (`#<SpecialPost id: 2, ..>`).
            #[must_use]
            #[inline]
            pub fn inspect(&self) -> ::std::string::String {
                match self {
                    #(#name::#vs(__r) => #p::Model::inspect(__r),)*
                }
            }

            /// Ruby's `PP.pp` of the record, as its own subtype.
            #[must_use]
            #[inline]
            pub fn pretty_print(&self) -> ::std::string::String {
                match self {
                    #(#name::#vs(__r) => #p::Model::pretty_print(__r),)*
                }
            }

            /// Rails' `Relation#inspect` of the query, each row as its subtype
            /// (`Query::inspect`).
            #[inline]
            pub async fn inspect_query<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::string::String> {
                let __rows = Self::__in_all(__query.for_inspect("loading for inspect"), __db).await?;
                ::core::result::Result::Ok(#p::relation_text(
                    __rows.iter().map(Self::inspect).collect(),
                ))
            }

            /// Ruby's `PP.pp` of the query, each row as its subtype (`Query::pretty_print`).
            #[inline]
            pub async fn pretty_print_query<E: #p::Executor>(
                __query: #p::Query<#base>,
                __db: &E,
            ) -> #p::Result<::std::string::String> {
                let __rows = Self::__in_all(__query.for_inspect("loading for pp"), __db).await?;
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
            #[inline]
            pub async fn find<E: #p::Executor>(
                __key: impl ::core::convert::Into<<#base as #p::Keyed>::Key>,
                __db: &E,
            ) -> #p::Result<Self> {
                Self::from_base(#p::Query::<#base>::new().__in_find(__key, __db).await?)
            }
        }
    }))
}
