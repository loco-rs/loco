//! The statements of the `#[validate(..)]` rules that take several options: `length`, `range`,
//! `numericality`, `comparison` and `acceptance`.

use crate::field_info::{add_valued, add_with};
use crate::rule_options::{bound, literal_bool, message_value, not_blank, Shared};
use crate::{
    format_ident, quote, Error, Expr, Meta, Punctuated, Result, Spanned, ToTokens, Token, Tokens,
};

/// What every rule's statement is built from.
pub struct RuleCx<'a> {
    /// The ORM crate.
    pub(crate) p: &'a Tokens,
    /// `Self::column`.
    /// The column's name in a draft.
    pub(crate) column: &'a str,
    /// The name errors are filed under.
    pub(crate) key: &'a Tokens,
    /// The options the rule shares with the others.
    pub(crate) shared: &'a Shared,
}

/// The `key = value` pairs of a rule, a `message` taken off.
struct Pairs {
    pairs: Vec<syn::MetaNameValue>,
    message: Option<Tokens>,
}

/// The options that need no value.
const FLAGS: [&str; 4] = ["odd", "even", "only_integer", "only_numeric"];

fn pairs(cx: &RuleCx<'_>, list: &syn::MetaList, expected: &str) -> Result<Pairs> {
    let mut out = Pairs {
        pairs: Vec::new(),
        message: None,
    };
    for meta in list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
        let pair = match meta {
            Meta::NameValue(pair) => pair,
            // `odd` is `odd = true`.
            Meta::Path(path) if FLAGS.iter().any(|flag| path.is_ident(flag)) => {
                syn::parse_quote!(#path = true)
            }
            other => return Err(Error::new(other.span(), expected)),
        };
        if pair.path.is_ident("message") {
            out.message = Some(message_value(cx.p, cx.column, &pair.value)?);
        } else {
            out.pairs.push(pair);
        }
    }
    Ok(out)
}

/// A literal that cannot be a length: negative, fractional or text.
fn length_literal(value: &Expr) -> Result<()> {
    let bad = match value {
        Expr::Unary(unary) => matches!(unary.op, syn::UnOp::Neg(_)),
        Expr::Lit(lit) => !matches!(lit.lit, syn::Lit::Int(_)),
        _ => false,
    };
    if bad {
        return Err(Error::new(
            value.span(),
            "a length is a whole number of 0 or more, or a function returning one",
        ));
    }
    Ok(())
}

/// `length(minimum = n, maximum = n, is = n, within = a..=b, message = "..", too_short = "..", ..)`.
pub fn length(cx: &RuleCx<'_>, meta: &Meta) -> Result<Tokens> {
    const EXPECTED: &str = "expected `minimum = n`, `maximum = n`, `is = n`, `within = a..=b`, \
         `too_short = \"..\"`, `too_long = \"..\"`, `wrong_length = \"..\"` or `message = \"..\"`";
    let p = cx.p;
    let (column, key) = (cx.column, cx.key);
    let Meta::List(list) = meta else {
        return Err(Error::new(meta.span(), EXPECTED));
    };
    let given = pairs(cx, list, EXPECTED)?;
    let none = quote!(::core::option::Option::None);
    let (mut is, mut min, mut max) = (None, None, None);
    let mut within = None;
    let (mut too_short, mut too_long, mut wrong_length) = (None, None, None);
    for pair in given.pairs {
        let value = &pair.value;
        let key = pair.path.to_token_stream().to_string();
        match key.as_str() {
            "minimum" | "maximum" | "is" => {
                length_literal(value)?;
                let value = bound(p, value);
                let slot = match key.as_str() {
                    "minimum" => &mut min,
                    "maximum" => &mut max,
                    _ => &mut is,
                };
                *slot = Some(quote! {
                    ::core::option::Option::Some({
                        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation, clippy::unnecessary_cast)]
                        let __n = (#value) as usize;
                        __n
                    })
                });
            }
            "within" | "in_range" => within = Some(bound(p, value)),
            "too_short" => too_short = Some(message_value(p, column, value)?),
            "too_long" => too_long = Some(message_value(p, column, value)?),
            "wrong_length" => wrong_length = Some(message_value(p, column, value)?),
            _ => return Err(Error::new(pair.span(), EXPECTED)),
        }
    }
    // Rails: `allow_blank: false` alone asks for one character.
    if cx.shared.allow_blank == Some(false) && min.is_none() && is.is_none() && within.is_none() {
        min = Some(quote!(::core::option::Option::Some(1)));
    }
    if is.is_none() && min.is_none() && max.is_none() && within.is_none() {
        return Err(Error::new(
            list.span(),
            "`length` needs a bound: `within`, `minimum`, `maximum` or `is`",
        ));
    }
    for (text, bounded, name) in [
        (&too_short, min.is_some() || within.is_some(), "too_short"),
        (&too_long, max.is_some() || within.is_some(), "too_long"),
        (&wrong_length, is.is_some(), "wrong_length"),
    ] {
        if text.is_none() {
            continue;
        }
        if given.message.is_some() {
            return Err(Error::new(
                list.span(),
                format!("`{name}` is not used beside `message`, which speaks for every failure"),
            ));
        }
        if !bounded {
            return Err(Error::new(
                list.span(),
                format!("`{name}` is the text of a bound this rule does not have"),
            ));
        }
    }
    let null_fits_maximum = cx.shared.allow_nil.is_none() && cx.shared.allow_blank.is_none();
    let is = is.unwrap_or_else(|| none.clone());
    let min = min.unwrap_or_else(|| none.clone());
    let max = max.unwrap_or(none);
    let within = within.map(|range| {
        quote! {
            let (__low, __high) = #p::validate::length_range(&(#range));
            __bounds.minimum = __low.or(__bounds.minimum);
            __bounds.maximum = __high.or(__bounds.maximum);
        }
    });
    let mutable = within.as_ref().map(|_| quote!(mut));
    // `message` speaks for every failure; the specific texts only without it.
    let add = |specific: Option<Tokens>| {
        given.message.clone().or(specific).map_or_else(
            || quote! { __e.add_kind_named(#key, __k); },
            |text| quote! { __e.add_kind_with_named(#key, __k, #text); },
        )
    };
    let (short, long, wrong) = (add(too_short), add(too_long), add(wrong_length));
    Ok(quote! {
        let #mutable __bounds = #p::validate::LengthBounds {
            is: #is,
            minimum: #min,
            maximum: #max,
            null_fits_maximum: #null_fits_maximum,
        };
        #within
        for __k in #p::validate::length(__v, __bounds) {
            match __k {
                #p::error::ErrorKind::TooShort { .. } => { #short }
                #p::error::ErrorKind::TooLong { .. } => { #long }
                _ => { #wrong }
            }
        }
    })
}

/// `range(min = v, max = v, digits = n, message = "..")`: both bounds of a comparison in one rule.
pub fn range(
    cx: &RuleCx<'_>,
    list: &syn::MetaList,
    decimal: std::result::Result<(), String>,
) -> Result<Tokens> {
    const EXPECTED: &str = "expected `min = v`, `max = v`, `digits = n` or `message = \"..\"`";
    let p = cx.p;
    let (column, key) = (cx.column, cx.key);
    let given = pairs(cx, list, EXPECTED)?;
    let none = quote!(::core::option::Option::None);
    let (mut min, mut max, mut digits) = (none.clone(), none, None);
    for pair in given.pairs {
        if pair.path.is_ident("digits") {
            digits = Some(pair.value);
            continue;
        }
        let slot = if pair.path.is_ident("min") {
            &mut min
        } else if pair.path.is_ident("max") {
            &mut max
        } else {
            return Err(Error::new(pair.span(), EXPECTED));
        };
        let value = bound(p, &pair.value);
        *slot = quote!(::core::option::Option::Some(&(#value)));
    }
    let add = quote! { if let ::core::option::Option::Some(__k) = __r { __e.add_kind_named(#key, __k); } };
    let add = add_valued(p, column, &add_with(key, &add, given.message));
    match (digits, decimal) {
        (Some(d), Err(message)) => Err(Error::new(d.span(), message)),
        (Some(d), Ok(())) => {
            Ok(quote! { let __r = #p::validate::range_digits(__v, #min, #max, #d); #add })
        }
        (None, _) => Ok(quote! { let __r = #p::validate::range(__v, #min, #max); #add }),
    }
}

/// The options that compare with a bound, in the order Rails checks them, and their `Compare`.
const COMPARE: [(&str, &str); 6] = [
    ("greater_than", "GreaterThan"),
    ("greater_than_or_equal_to", "GreaterThanOrEqualTo"),
    ("equal_to", "EqualTo"),
    ("less_than", "LessThan"),
    ("less_than_or_equal_to", "LessThanOrEqualTo"),
    ("other_than", "OtherThan"),
];

/// The place of an option in [`COMPARE`].
fn compare_rank(path: &syn::Path) -> Option<usize> {
    COMPARE.iter().position(|(name, _)| path.is_ident(name))
}

/// A number's literals as `i64` where they name no type: `10_000_000_000` is too large for the
/// `i32` they would be.
fn wide(value: &Expr) -> Expr {
    let mut value = value.clone();
    match &mut value {
        Expr::Lit(lit) => {
            if let syn::Lit::Int(int) = &lit.lit
                && int.suffix().is_empty()
                && int.base10_parse::<i64>().is_ok()
            {
                let text = format!("{}i64", int.base10_digits());
                lit.lit = syn::Lit::Int(syn::LitInt::new(&text, int.span()));
            }
        }
        Expr::Unary(unary) => *unary.expr = wide(&unary.expr),
        Expr::Paren(paren) => *paren.expr = wide(&paren.expr),
        Expr::Range(range) => {
            for end in [&mut range.start, &mut range.end].into_iter().flatten() {
                **end = wide(end);
            }
        }
        _ => {}
    }
    value
}

/// A literal that cannot be the bound of `numericality`: a text, a `bool`.
fn number_literal(value: &Expr, expected: &str) -> Result<()> {
    match value {
        Expr::Lit(lit) if !matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Float(_)) => {
            Err(Error::new(value.span(), expected))
        }
        _ => Ok(()),
    }
}

/// `add_kind`, or `add_kind_with` for a rule with a message of its own.
fn add_kind(key: &Tokens, message: Option<Tokens>) -> Tokens {
    message.map_or_else(
        || quote! { __e.add_kind_named(#key, __k); },
        |text| quote! { __e.add_kind_with_named(#key, __k, #text); },
    )
}

/// `numericality`, `numericality(greater_than = n, .., odd, even, in_range = a..=b, only_integer,
/// only_numeric, message = "..")`: Rails' `NumericalityValidator`.
pub fn numericality(cx: &RuleCx<'_>, meta: &Meta) -> Result<Tokens> {
    const EXPECTED: &str = "expected `greater_than = n`, `greater_than_or_equal_to`, `equal_to`, \
         `less_than`, `less_than_or_equal_to`, `other_than`, `in_range = a..=b`, `odd`, `even`, \
         `only_integer`, `only_numeric` or `message = \"..\"`";
    let p = cx.p;
    let (column, key) = (cx.column, cx.key);
    let given = match meta {
        Meta::List(list) => pairs(cx, list, EXPECTED)?,
        _ => Pairs {
            pairs: Vec::new(),
            message: None,
        },
    };
    let mut bounds: Vec<(usize, Tokens)> = Vec::new();
    let mut rules = Vec::new();
    for pair in given.pairs {
        let value = &pair.value;
        let key = pair.path.to_token_stream().to_string();
        if let Some(rank) = compare_rank(&pair.path) {
            number_literal(value, "a bound is a number, or a function returning one")?;
            let check = format_ident!("{}", COMPARE[rank].1);
            let value = bound(p, &wide(value));
            bounds.push((
                rank,
                quote!((#p::validate::Compare::#check, #p::validate::Number::from(#value))),
            ));
            continue;
        }
        match key.as_str() {
            // Rails checks them whatever their value is, so `false` would only mislead.
            "odd" | "even" if literal_bool(value) != Some(true) => {
                return Err(Error::new(
                    value.span(),
                    format!("write `{key}`, or leave it out"),
                ));
            }
            "odd" => rules.push(quote!(odd: true)),
            "even" => rules.push(quote!(even: true)),
            "only_integer" => {
                let value = bound(p, value);
                rules.push(quote!(only_integer: #value));
            }
            "only_numeric" => rules.push(quote!(only_numeric: #value)),
            "in_range" | "within" => {
                number_literal(value, "`in_range` takes a range: `in_range = 1..=5`")?;
                if matches!(value, Expr::Lit(_)) {
                    return Err(Error::new(
                        value.span(),
                        "`in_range` takes a range: `in_range = 1..=5`",
                    ));
                }
                let value = bound(p, &wide(value));
                rules.push(quote! {
                    within: ::core::option::Option::Some(#p::validate::NumberRange::new(&(#value)))
                });
            }
            _ => return Err(Error::new(pair.span(), EXPECTED)),
        }
    }
    bounds.sort_by_key(|(rank, _)| *rank);
    let bounds = bounds.iter().map(|(_, bound)| bound);
    let add = add_kind(key, given.message);
    Ok(quote! {
        for (__k, __number) in #p::validate::numeric_errors(
            __v,
            &#p::validate::NumberRules {
                #(#rules,)*
                bounds: &[#(#bounds),*],
                floated: __d.__core.floated(#column),
                given: __d.__core.given_text(#column),
                ..::core::default::Default::default()
            },
        ) {
            let __at = __e.len();
            #add
            // Rails' errors carry the number compared, or the value that is none.
            if let ::core::option::Option::Some(__val) = __number.or_else(|| {
                #p::__private::unique_value(&__d.__core, #column)
            }) {
                __e.attempted_since(__at, &__val);
                __e.with_last_value(__val);
            }
        }
    })
}

/// `comparison(greater_than = v, .., message = "..")`: Rails' `ComparisonValidator`.
pub fn comparison(cx: &RuleCx<'_>, meta: &Meta) -> Result<Tokens> {
    const EXPECTED: &str = "expected one of `greater_than`, `greater_than_or_equal_to`, \
         `equal_to`, `less_than`, `less_than_or_equal_to` or `other_than` to be supplied";
    let p = cx.p;
    let (column, key) = (cx.column, cx.key);
    let Meta::List(list) = meta else {
        return Err(Error::new(meta.span(), EXPECTED));
    };
    let mut given = pairs(cx, list, EXPECTED)?;
    if given.pairs.is_empty() {
        return Err(Error::new(list.span(), EXPECTED));
    }
    given.pairs.sort_by_key(|pair| compare_rank(&pair.path));
    let add = add_kind(key, given.message);
    let mut checks = Vec::new();
    for pair in &given.pairs {
        let Some(rank) = compare_rank(&pair.path) else {
            return Err(Error::new(pair.span(), EXPECTED));
        };
        let check = format_ident!("{}", COMPARE[rank].1);
        let value = bound(p, &pair.value);
        checks.push(quote! {
            {
                let __bound = #value;
                let __r = #p::validate::comparison(__x, #p::validate::Compare::#check, &__bound, || {
                    #[allow(unused_imports)]
                    use #p::validate::{BoundDisplay as _, BoundText as _};
                    (&#p::validate::Probe(::core::option::Option::Some(&__bound))).bound_text()
                });
                if let ::core::option::Option::Some(__k) = __r { #add }
            }
        });
    }
    let filled = not_blank(p);
    Ok(quote! {
        let __at = __e.len();
        // A missing value breaks the rule once, whatever its options.
        match __v {
            ::core::option::Option::Some(__x) if #filled => { #(#checks)* }
            _ => {
                let __k = #p::error::ErrorKind::Blank;
                #add
            }
        }
        if __e.len() > __at {
            if let ::core::option::Option::Some(__val) =
                #p::__private::unique_value(&__d.__core, #column)
            {
                __e.valued_since(__at, &__val);
            }
        }
    })
}

/// `acceptance`, `acceptance(accept = v, message = "..")` or `accept = [v, w]`.
pub fn acceptance(cx: &RuleCx<'_>, meta: &Meta) -> Result<Tokens> {
    const EXPECTED: &str = "expected `accept = v`, `accept = [v, w]` or `message = \"..\"`";
    let p = cx.p;
    let given = match meta {
        Meta::List(list) => pairs(cx, list, EXPECTED)?,
        _ => Pairs {
            pairs: Vec::new(),
            message: None,
        },
    };
    let mut accept: Option<Vec<Expr>> = None;
    for pair in given.pairs {
        if !pair.path.is_ident("accept") {
            return Err(Error::new(pair.span(), EXPECTED));
        }
        accept = Some(match pair.value {
            Expr::Array(list) => list.elems.into_iter().collect(),
            one => vec![one],
        });
    }
    let add = add_kind(cx.key, given.message);
    // NULL is a box that was not shown: it passes unless `allow_nil = false`.
    let null_fails = cx.shared.allow_nil == Some(false);
    let refused = accept.map_or_else(
        || quote!(#p::validate::acceptance(::core::option::Option::Some(__x)).is_some()),
        |list| quote!(!(false #(|| #p::validate::accepts(__x, &(#list)))*)),
    );
    Ok(quote! {
        if __v.map_or(#null_fails, |__x| #refused) {
            let __k = #p::error::ErrorKind::Accepted;
            #add
        }
    })
}
