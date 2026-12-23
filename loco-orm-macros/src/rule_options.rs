//! The options every `#[validate(..)]` rule takes (`allow_nil`, `allow_blank`, `on`, `except_on`,
//! `when`, `unless`, `strict`), and the values a rule's own options may be: a literal, a
//! constant, or a function of the record.

use crate::{context_variants, quote, Error, Expr, Ident, Meta, Punctuated, Result, Spanned};
use crate::{ToTokens, Token, Tokens};

/// `strict = false`, `strict`, or `strict = MyError`.
#[derive(Clone)]
enum Strict {
    Off,
    On,
    As(Box<Expr>),
}

/// The options shared by all rules (Rails' `_validates_default_keys`). `None` means not given.
#[derive(Clone, Default)]
pub struct Shared {
    /// `on = create`: the contexts the rule runs in.
    pub(crate) on: Option<Vec<Ident>>,
    /// `except_on = create`: the contexts it does not run in.
    pub(crate) except_on: Option<Vec<Ident>>,
    when: Option<Tokens>,
    unless: Option<Tokens>,
    pub(crate) allow_nil: Option<bool>,
    pub(crate) allow_blank: Option<bool>,
    /// `strict`, or `strict = MyError`: the expression that makes the error.
    strict: Option<Strict>,
}

/// `name` or `name = true` / `name = false`.
fn flag(meta: &Meta) -> Result<bool> {
    match meta {
        Meta::Path(_) => Ok(true),
        Meta::NameValue(pair) => literal_bool(&pair.value)
            .ok_or_else(|| Error::new(pair.value.span(), "expected `true` or `false`")),
        Meta::List(list) => Err(Error::new(list.span(), "expected `true` or `false`")),
    }
}

/// The value of a `true` / `false` literal.
pub const fn literal_bool(expr: &Expr) -> Option<bool> {
    match expr {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Bool(value),
            ..
        }) => Some(value.value),
        _ => None,
    }
}

fn joined(slot: &mut Option<Tokens>, one: Tokens) {
    *slot = Some(match slot.take() {
        Some(prev) => quote! { (#prev) && (#one) },
        None => one,
    });
}

impl Shared {
    /// Take `meta` when it is a shared option; whether it was one.
    fn take(&mut self, p: &Tokens, meta: &Meta) -> Result<bool> {
        let name = meta
            .path()
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default();
        match (name.as_str(), meta) {
            ("allow_nil", _) => self.allow_nil = Some(flag(meta)?),
            ("allow_blank", _) => self.allow_blank = Some(flag(meta)?),
            ("strict", Meta::NameValue(pair)) if !matches!(pair.value, Expr::Lit(_)) => {
                self.strict = Some(Strict::As(Box::new(pair.value.clone())));
            }
            ("strict", _) => {
                self.strict = Some(if flag(meta)? { Strict::On } else { Strict::Off });
            }
            ("on", Meta::NameValue(pair)) => self
                .on
                .get_or_insert_default()
                .extend(context_variants(&pair.value)?),
            ("except_on", Meta::NameValue(pair)) => self
                .except_on
                .get_or_insert_default()
                .extend(context_variants(&pair.value)?),
            ("when", Meta::NameValue(pair)) => {
                for one in conditions(p, &pair.value)? {
                    joined(&mut self.when, one);
                }
            }
            ("unless", Meta::NameValue(pair)) => {
                for one in conditions(p, &pair.value)? {
                    joined(&mut self.unless, quote!(!(#one)));
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Split the shared options off a list; what is left is the rule's own.
    pub(crate) fn split(p: &Tokens, metas: Vec<Meta>) -> Result<(Self, Vec<Meta>)> {
        let mut shared = Self::default();
        let mut rest = Vec::new();
        for meta in metas {
            if !shared.take(p, &meta)? {
                rest.push(meta);
            }
        }
        Ok((shared, rest))
    }

    /// The options in a rule's own list, over these (Rails: `defaults.merge(options)`).
    pub(crate) fn for_rule(&self, p: &Tokens, meta: Meta) -> Result<(Self, Meta)> {
        let Meta::List(list) = &meta else {
            return Ok((self.clone(), meta));
        };
        // `options(..)` holds the caller's own names.
        if list.path.is_ident("options") {
            return Ok((self.clone(), meta));
        }
        let metas = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
        let before = metas.len();
        let (own, rest) = Self::split(p, metas.into_iter().collect())?;
        let merged = Self {
            on: own.on.or_else(|| self.on.clone()),
            except_on: own.except_on.or_else(|| self.except_on.clone()),
            when: own.when.or_else(|| self.when.clone()),
            unless: own.unless.or_else(|| self.unless.clone()),
            allow_nil: own.allow_nil.or(self.allow_nil),
            allow_blank: own.allow_blank.or(self.allow_blank),
            strict: own.strict.or_else(|| self.strict.clone()),
        };
        let meta = if rest.is_empty() {
            Meta::Path(list.path.clone())
        } else if rest.len() == before {
            meta
        } else {
            let mut list = list.clone();
            list.tokens = quote!(#(#rest),*);
            Meta::List(list)
        };
        Ok((merged, meta))
    }

    /// `stmt` under these options: skipped for a NULL or blank value they allow or when a condition
    /// says so, and raising when `strict`.
    pub(crate) fn wrap(&self, p: &Tokens, stmt: Tokens) -> Tokens {
        let raise = match &self.strict {
            Some(Strict::On) => Some(quote!(::core::option::Option::None)),
            Some(Strict::As(raise)) => Some(quote! {
                ::core::option::Option::Some(|__m| ::std::sync::Arc::new((#raise)(__m)))
            }),
            Some(Strict::Off) | None => None,
        };
        let stmt = if let Some(raise) = raise {
            quote! {
                {
                    let __strict_from = __e.len();
                    #stmt
                    if __e.len() > __strict_from {
                        __e.mark_strict(__strict_from, #raise);
                    }
                }
            }
        } else {
            stmt
        };
        let mut gate: Option<Tokens> = None;
        for one in [&self.when, &self.unless].into_iter().flatten() {
            joined(&mut gate, one.clone());
        }
        if self.allow_blank == Some(true) {
            joined(&mut gate, not_blank(p));
        } else if self.allow_nil == Some(true) {
            joined(&mut gate, quote!(__v.is_some()));
        }
        match gate {
            Some(gate) => quote! { if #gate { #stmt } },
            None => stmt,
        }
    }
}

/// Whether `__v` holds a value that is not blank. A type that knows no blank (an enum) never is.
pub fn not_blank(p: &Tokens) -> Tokens {
    quote! {{
        #[allow(unused_imports)]
        use #p::validate::{BlankKnown as _, BlankNever as _};
        !(&#p::validate::Probe(__v)).blank()
    }}
}

/// `when = f` or `when = [f, g]`: every condition of the list.
pub fn conditions(p: &Tokens, value: &Expr) -> Result<Vec<Tokens>> {
    match value {
        Expr::Array(array) => array.elems.iter().map(|one| condition(p, one)).collect(),
        one => Ok(vec![condition(p, one)?]),
    }
}

/// `when = f`: the path of a `fn(&Draft<Self>) -> bool`, or a closure over the draft or nothing.
fn condition(p: &Tokens, value: &Expr) -> Result<Tokens> {
    match value {
        Expr::Path(path) => Ok(quote! { (#path)(__d) }),
        Expr::Closure(_) => Ok(call_closure(p, value)),
        other => Err(Error::new(
            other.span(),
            "`when` and `unless` take a `fn(&Draft<Self>) -> bool` (a path or a closure), or a list of them",
        )),
    }
}

/// A closure called with what it asks for: nothing or the draft.
fn call_closure(p: &Tokens, value: &Expr) -> Tokens {
    match value {
        Expr::Closure(closure) if closure.inputs.is_empty() => quote! { (#value)() },
        _ => quote! { #p::validate::with_draft(__d, #value) },
    }
}

/// A bound that may be a function of the record (Rails takes a proc or the name of a method):
/// a closure, the path of a function, or a value.
pub fn bound(p: &Tokens, value: &Expr) -> Tokens {
    match value {
        Expr::Closure(_) => call_closure(p, value),
        Expr::Path(_) => quote! {{
            #[allow(unused_imports)]
            use #p::validate::{BoundCall as _, BoundDraft as _, BoundValue as _};
            (&&&#p::validate::Bound(#value)).resolve(__d)
        }},
        other => other.to_token_stream(),
    }
}

/// `message = ".."`: a string, or a function returning one (Rails' proc: it may take the record,
/// and what failed). The tokens give a `&str` or a `&String`.
pub fn message_value(p: &Tokens, col: &Tokens, value: &Expr) -> Result<Tokens> {
    match value {
        Expr::Lit(_) => {
            let text = crate::string_value(value)?;
            Ok(quote!(#text))
        }
        Expr::Closure(closure) if closure.inputs.len() == 2 => Ok(quote! {
            &::std::string::String::from(#p::validate::with_message_data(
                __d,
                #p::validate::column_name(#col),
                #value,
            ))
        }),
        Expr::Closure(_) | Expr::Path(_) => {
            let text = bound(p, value);
            Ok(quote!(&::std::string::String::from(#text)))
        }
        other => Err(Error::new(
            other.span(),
            "expected a string literal, or a function returning a `String`",
        )),
    }
}

/// Whether an option is one every rule takes.
pub fn is_shared(path: &syn::Path) -> bool {
    [
        "allow_nil",
        "allow_blank",
        "on",
        "except_on",
        "when",
        "unless",
        "strict",
    ]
    .iter()
    .any(|name| path.is_ident(name))
}

/// The options of a rule as written, for `Model::validators`: its own, then those `beside` it
/// that it does not repeat.
pub fn written(rule: &Meta, beside: &[Meta]) -> Result<Vec<(String, Tokens)>> {
    let own = match rule {
        Meta::Path(_) => Vec::new(),
        Meta::List(list) => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?
            .into_iter()
            .collect(),
        // `inclusion = [..]` is `inclusion(list = [..])`, `format = f` is `format(with = f)`.
        Meta::NameValue(pair) => {
            let key = if pair.path.is_ident("inclusion") || pair.path.is_ident("exclusion") {
                "list"
            } else {
                "with"
            };
            return Ok(std::iter::once((key.to_owned(), source(&pair.value)))
                .chain(beside.iter().filter_map(named))
                .collect());
        }
    };
    let mut out: Vec<(String, Tokens)> = Vec::new();
    for (name, value) in own.iter().chain(beside).filter_map(named) {
        if !out.iter().any(|(known, _)| *known == name) {
            out.push((name, value));
        }
    }
    Ok(out)
}

/// An option's name and value; one without a value is `true`.
fn named(meta: &Meta) -> Option<(String, Tokens)> {
    let name = meta.path().get_ident()?.to_string();
    Some(match meta {
        Meta::NameValue(pair) => (name, source(&pair.value)),
        Meta::Path(_) | Meta::List(_) => (name, quote!("true")),
    })
}

/// A value as written; a text without its quotes.
fn source(value: &Expr) -> Tokens {
    match value {
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) => text.to_token_stream(),
        // `-1` may arrive as one literal, whose tokens print as `- 1`.
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(number),
            ..
        }) => number.to_string().to_token_stream(),
        Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Float(number),
            ..
        }) => number.to_string().to_token_stream(),
        Expr::Range(range) => {
            let end =
                |bound: &Option<Box<Expr>>| bound.as_deref().map(source).map(|text| quote!(#text,));
            let dots = match range.limits {
                syn::RangeLimits::HalfOpen(_) => "..",
                syn::RangeLimits::Closed(_) => "..=",
            };
            let (from, to) = (end(&range.start), end(&range.end));
            quote!(::core::concat!(#from #dots, #to))
        }
        other => quote!(::core::stringify!(#other)),
    }
}
