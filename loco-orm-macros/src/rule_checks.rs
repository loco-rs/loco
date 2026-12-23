//! The statements of the `#[validate(..)]` rules that take several options: `length` and `range`.

use crate::field_info::{add_valued, add_with};
use crate::rule_options::{bound, message_value, Shared};
use crate::{quote, Error, Expr, Meta, Punctuated, Result, Spanned, ToTokens, Token, Tokens};

/// What every rule's statement is built from.
pub struct RuleCx<'a> {
    /// The ORM crate.
    pub(crate) p: &'a Tokens,
    /// `Self::column`.
    pub(crate) col: &'a Tokens,
    /// The options the rule shares with the others.
    pub(crate) shared: &'a Shared,
}

/// The `key = value` pairs of a rule, a `message` taken off.
struct Pairs {
    pairs: Vec<syn::MetaNameValue>,
    message: Option<Tokens>,
}

fn pairs(cx: &RuleCx<'_>, list: &syn::MetaList, expected: &str) -> Result<Pairs> {
    let mut out = Pairs {
        pairs: Vec::new(),
        message: None,
    };
    for meta in list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
        let Meta::NameValue(pair) = meta else {
            return Err(Error::new(meta.span(), expected));
        };
        if pair.path.is_ident("message") {
            out.message = Some(message_value(cx.p, cx.col, &pair.value)?);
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
    let col = cx.col;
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
            "too_short" => too_short = Some(message_value(p, col, value)?),
            "too_long" => too_long = Some(message_value(p, col, value)?),
            "wrong_length" => wrong_length = Some(message_value(p, col, value)?),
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
            || quote! { __e.add_kind(#col, __k); },
            |text| quote! { __e.add_kind_with(#col, __k, #text); },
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
    let col = cx.col;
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
    let add =
        quote! { if let ::core::option::Option::Some(__k) = __r { __e.add_kind(#col, __k); } };
    let add = add_valued(p, col, &add_with(col, &add, given.message));
    match (digits, decimal) {
        (Some(d), Err(message)) => Err(Error::new(d.span(), message)),
        (Some(d), Ok(())) => {
            Ok(quote! { let __r = #p::validate::range_digits(__v, #min, #max, #d); #add })
        }
        (None, _) => Ok(quote! { let __r = #p::validate::range(__v, #min, #max); #add }),
    }
}
