//! `#[scopes]` on an `impl Model` block and `#[scope]` on its query functions (Rails `scope
//! :published, -> { .. }`): each scope becomes a model static (`Post::published()`) and a method
//! of one extension trait on the query type (`Post::published().recent()`).
//!
//! The output is kept small on purpose: the scope body stays where it was written (a hidden
//! associated function, so `Self` is still the model), and each scope adds two one-line
//! forwarders and one trait method. No generic impls are emitted.

use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote, ToTokens};
use syn::ext::IdentExt;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Error, FnArg, Ident, ImplItem, ImplItemFn, ItemImpl, Meta, Pat, PatType, Result, Token, Type,
    Visibility,
};

/// The ORM crate the arguments of `#[attribute(crate = path)]` name, `::loco_orm` when none.
pub fn orm_crate(args: Tokens, attribute: &str) -> Result<Tokens> {
    let mut krate = None;
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    for meta in metas {
        match &meta {
            Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                krate = Some(crate::args::crate_path(&pair.value)?);
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    format!("unknown `#[{attribute}]` option; expected `crate = path`"),
                ))
            }
        }
    }
    Ok(krate.map_or_else(|| quote!(::loco_orm), |path| quote!(#path)))
}

/// The methods `Query` has only over the model's own scope type, which the check of a scope's name
/// does not see (`names_free`).
const ONLY_ON_THE_MODELS_QUERY: [&str; 5] =
    ["inspect", "pretty_print", "stream", "for_inspect", "widen"];

/// `#[scopes]` / `#[scopes(crate = loco_rs::orm)]`.
pub fn expand(args: Tokens, input: Tokens) -> Result<Tokens> {
    let krate = orm_crate(args, "scopes")?;

    let mut block: ItemImpl = syn::parse2(input)?;
    if block.trait_.is_some() {
        return Err(Error::new(
            block.span(),
            "`#[scopes]` goes on an inherent `impl Model` block",
        ));
    }
    let model = &block.self_ty;
    let Type::Path(model_path) = &**model else {
        return Err(Error::new(
            model.span(),
            "`#[scopes]` needs a named model type",
        ));
    };
    let Some(model_name) = model_path.path.segments.last().map(|s| &s.ident) else {
        return Err(Error::new(
            model.span(),
            "`#[scopes]` needs a named model type",
        ));
    };
    let trait_name = format_ident!("{}Scopes", model_name);

    let mut scope_names = Vec::new();
    let mut names_free = Vec::new();
    let mut console = Vec::new();
    let mut statics = Vec::new();
    let mut decls = Vec::new();
    let mut defs = Vec::new();
    let mut query_ty: Option<Tokens> = None;
    let mut own = true;
    let mut trait_vis = Visibility::Inherited;

    for item in &mut block.items {
        let ImplItem::Fn(func) = item else { continue };
        let before = func.attrs.len();
        func.attrs.retain(|a| !a.path().is_ident("scope"));
        if func.attrs.len() == before {
            continue;
        }
        let mut parts = scope_parts(func)?;
        own &=
            matches!(&parse_query(&parts.query.to_token_stream())?, Some(args) if args.len() == 1);
        if cfg!(feature = "console") {
            let hidden = format_ident!("__scope_{}", func.sig.ident);
            console.extend(console_scope(
                &krate, model, model_name, &parts, func, &hidden,
            ));
        }
        as_the_model_starts(&mut parts.query, model, model_name, &krate);
        if let Some(FnArg::Typed(first)) = func.sig.inputs.first_mut() {
            as_the_model_starts(&mut first.ty, model, model_name, &krate);
        }
        if let syn::ReturnType::Type(_, output) = &mut func.sig.output {
            as_the_model_starts(output, model, model_name, &krate);
        }
        let query = unself(&parts.query, model);
        match &query_ty {
            None => query_ty = Some(query),
            Some(seen) if seen.to_string() != query.to_string() => {
                return Err(Error::new(
                    parts.query.span(),
                    format!(
                        "every `#[scope]` of one `#[scopes]` block takes the same query type \
                         (`{seen}` here); put scopes over another query type in their own block"
                    ),
                ));
            }
            Some(_) => {}
        }
        if matches!(trait_vis, Visibility::Inherited) {
            trait_vis = func.vis.clone();
        }

        let name = func.sig.ident.clone();
        if ONLY_ON_THE_MODELS_QUERY.iter().any(|taken| name == taken) {
            return Err(Error::new(
                name.span(),
                format!(
                    "`{name}` is a method of `Query`: a chained call would run that method, not \
                     this scope; name the scope otherwise"
                ),
            ));
        }
        scope_names.push(name.to_string());
        let hidden = format_ident!("__scope_{}", name);
        let vis = func.vis.clone();
        let (generics, where_clause) = (&func.sig.generics, &func.sig.generics.where_clause);
        let output = &func.sig.output;
        let (t_generics, t_where, t_output) = (
            unself(generics, model),
            unself(where_clause, model),
            unself(output, model),
        );
        let docs: Vec<_> = func
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("doc"))
            .cloned()
            .collect();
        let names = &parts.arg_names;
        let tys = &parts.arg_types;
        let t_tys: Vec<_> = tys.iter().map(|t| unself(t, model)).collect();

        statics.push(quote! {
            #(#docs)*
            #[must_use]
            #[allow(dead_code)]
            #[inline]
            #vis fn #name #generics (#(#names: #tys),*) #output #where_clause {
                Self::#hidden(<Self as #krate::Model>::query(), #(#names),*)
            }
        });
        // A method of `Query` wins over the trait's, so a chained call would drop the scope without a
        // word. It is looked up on the query of another scope type: `Query` has the same methods
        // there, and the scope trait none.
        let free = quote::quote_spanned!(name.span()=> <__Query>::#name);
        names_free.push(quote! {
            #[allow(dead_code, non_camel_case_types)]
            trait #hidden: ::core::marker::Sized {
                fn #name(self) -> ScopeNameIsTakenByAMethodOfQuery {
                    ScopeNameIsTakenByAMethodOfQuery
                }
            }
            impl #hidden for __Query {}
            const _: fn(__Query) -> ScopeNameIsTakenByAMethodOfQuery = #free;
        });
        decls.push(quote! {
            #(#docs)*
            #[must_use]
            fn #name #t_generics (self, #(#names: #t_tys),*) #t_output #t_where;
        });
        defs.push(quote! {
            #[inline]
            fn #name #t_generics (self, #(#names: #t_tys),*) #t_output #t_where {
                <#model>::#hidden(self, #(#names),*)
            }
        });
        func.sig.ident = hidden;
        func.vis = Visibility::Inherited;
        func.attrs.retain(|a| !a.path().is_ident("doc"));
        func.attrs.push(syn::parse_quote!(#[doc(hidden)]));
    }

    let Some(query_ty) = query_ty else {
        return Err(Error::new(
            block.span(),
            "`#[scopes]` found no `#[scope]` function in this block",
        ));
    };
    let doc = format!(
        "The `#[scope]` functions of [`{model_name}`] as methods of its query, so scopes chain: \
         `{model_name}::a().b()`."
    );
    // Only the block over the model's own query names the model's scopes: a second block, over
    // another query type, must not declare the constant again.
    let names_const = own.then(|| {
        quote! {
            #[doc(hidden)]
            pub const __SCOPES: &'static [&'static str] = &[#(#scope_names),*];
        }
    });
    let console = (!console.is_empty()).then(|| {
        let traits = crate::gen_console::argument_traits(&krate);
        quote! {
            #krate::__console_items! {
                impl #model {
                    #[doc(hidden)]
                    #[inline]
                    pub fn __console_scopes(
                        __console: &mut #krate::console::model::Registration<'_, Self>,
                    ) {
                        #traits
                        #(#console)*
                    }
                }
            }
        }
    });
    Ok(crate::own_scope::move_impls(quote! {
        #block
        #console
        impl #model {
            #names_const
            #(#statics)*
        }
        #[doc = #doc]
        #[allow(dead_code)]
        #trait_vis trait #trait_name { #(#decls)* }
        impl #trait_name for #query_ty { #(#defs)* }
        const _: () = {
            type __Query = <#query_ty as #krate::__private::ScopedQuery>::Elsewhere;
            #[allow(dead_code)]
            struct ScopeNameIsTakenByAMethodOfQuery;
            #(#names_free)*
        };
    }))
}

/// The type arguments of a query type (`Query<Post>`: one), `None` when it has none.
fn parse_query(query: &Tokens) -> Result<Option<Vec<syn::GenericArgument>>> {
    let Type::Path(path) = syn::parse2::<Type>(query.clone())? else {
        return Ok(None);
    };
    Ok(match path.path.segments.last().map(|s| &s.arguments) {
        Some(syn::PathArguments::AngleBracketed(a)) => Some(a.args.iter().cloned().collect()),
        _ => None,
    })
}

/// Whether `ty` is `Query<Self>` or `Query<Post>`, the query of the block's own model.
fn over_model(ty: &Type, model_name: &Ident) -> bool {
    let Type::Path(path) = ty else { return false };
    let Some(last) = path.path.segments.last() else {
        return false;
    };
    let syn::PathArguments::AngleBracketed(generics) = &last.arguments else {
        return false;
    };
    // `ModelQuery` is Loco's name for it.
    (last.ident == "Query" || last.ident == "ModelQuery")
        && generics.args.len() == 1
        && matches!(
            generics.args.first(),
            Some(syn::GenericArgument::Type(Type::Path(arg)))
                if arg.path.segments.last().is_some_and(|name| name.ident == "Self" || name.ident == *model_name)
        )
}

/// `Query<Post>` in a scope is what `Post::query()` answers: with the relations a model loads by
/// default, and strict when the model is. For any other model that is `Query<Post>` itself.
fn as_the_model_starts(ty: &mut Type, model: &Type, model_name: &Ident, krate: &Tokens) {
    if !over_model(ty, model_name) {
        return;
    }
    let Type::Path(path) = ty else { return };
    if let Some(last) = path.path.segments.last_mut()
        && let syn::PathArguments::AngleBracketed(generics) = &mut last.arguments
    {
        generics
            .args
            .push(syn::parse_quote!(<#model as #krate::Model>::QueryScope));
        generics
            .args
            .push(syn::parse_quote!(<#model as #krate::Model>::DefaultLoads));
    }
}

/// The console registration of one scope, when it is over the model's own query and a script can
/// pass its arguments.
fn console_scope(
    krate: &Tokens,
    model: &Type,
    model_name: &Ident,
    parts: &ScopeParts,
    func: &ImplItemFn,
    hidden: &Ident,
) -> Option<Tokens> {
    let over_model = |ty: &Type| over_model(ty, model_name);
    let syn::ReturnType::Type(_, output) = &func.sig.output else {
        return None;
    };
    let count = parts.arg_types.len();
    if !func.sig.generics.params.is_empty()
        || count > crate::gen_console::MAX_ARGUMENTS
        || !over_model(&parts.query)
        || !over_model(output)
    {
        return None;
    }
    let script_name = func.sig.ident.unraw().to_string();
    let method = Ident::new(&format!("scope{count}"), Span::call_site());
    if count == 0 {
        return Some(quote!(__console.#method(#script_name, <#model>::#hidden);));
    }
    let types: Vec<&Type> = parts.arg_types.iter().collect();
    let (idents, reads, passed) = crate::gen_console::arguments(krate, &types)?;
    let dynamic = quote!(#krate::console::rhai::Dynamic);
    Some(quote! {
        __console.#method(#script_name, |__query, #(#idents: #dynamic),*| {
            #(#reads)*
            ::core::result::Result::Ok(<#model>::#hidden(__query, #(#passed),*))
        });
    })
}

struct ScopeParts {
    query: Type,
    arg_names: Vec<Ident>,
    arg_types: Vec<Type>,
}

fn scope_parts(func: &ImplItemFn) -> Result<ScopeParts> {
    let sig = &func.sig;
    if let Some(token) = &sig.asyncness {
        return Err(Error::new(
            token.span(),
            "a `#[scope]` builds a query; it cannot be `async`",
        ));
    }
    let mut inputs = sig.inputs.iter();
    let query = match inputs.next() {
        Some(FnArg::Typed(PatType { ty, .. })) => (**ty).clone(),
        Some(FnArg::Receiver(r)) => {
            return Err(Error::new(
                r.span(),
                "a `#[scope]` takes the query as its first argument, not `self`: \
                 `fn published(q: Query<Post>) -> Query<Post>`",
            ))
        }
        None => {
            return Err(Error::new(
                sig.span(),
                "a `#[scope]` takes the query as its first argument: \
                 `fn published(q: Query<Post>) -> Query<Post>`",
            ))
        }
    };
    let mut arg_names = Vec::new();
    let mut arg_types = Vec::new();
    for (i, arg) in inputs.enumerate() {
        let FnArg::Typed(PatType { pat, ty, .. }) = arg else {
            return Err(Error::new(arg.span(), "unexpected receiver"));
        };
        let name = match &**pat {
            Pat::Ident(p) if p.by_ref.is_none() && p.subpat.is_none() => p.ident.clone(),
            _ => Ident::new(&format!("__arg{i}"), Span::call_site()),
        };
        arg_names.push(name);
        arg_types.push((**ty).clone());
    }
    Ok(ScopeParts {
        query,
        arg_names,
        arg_types,
    })
}

/// `tokens` with every `Self` replaced by the model type: the trait's `Self` is the query.
fn unself(tokens: &impl quote::ToTokens, model: &Type) -> Tokens {
    use proc_macro2::{Group, TokenTree};
    fn walk(stream: Tokens, model: &Type) -> Tokens {
        stream
            .into_iter()
            .flat_map(|tree| match tree {
                TokenTree::Ident(ident) if ident == "Self" => quote!(#model).into_iter().collect(),
                TokenTree::Group(group) => {
                    let mut out = Group::new(group.delimiter(), walk(group.stream(), model));
                    out.set_span(group.span());
                    vec![TokenTree::Group(out)]
                }
                other => vec![other],
            })
            .collect()
    }
    walk(quote!(#tokens), model)
}

/// `#[scope]` outside a `#[scopes]` block.
pub fn lone(item: &Tokens) -> Tokens {
    let span = item.span();
    let err = Error::new(
        span,
        "`#[scope]` needs `#[scopes]` on the enclosing `impl Model` block",
    )
    .to_compile_error();
    quote!(#err #item)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::{expand, lone};
    use quote::quote;

    fn error(input: proc_macro2::TokenStream) -> String {
        expand(quote!(), input).unwrap_err().to_string()
    }

    #[test]
    fn scopes_expand_to_a_static_and_a_trait_method() {
        let out = expand(
            quote!(crate = loco_rs::orm),
            quote!(impl Post {
                #[scope]
                pub fn recent(q: Query<Self>, n: u64) -> Query<Self> { q.limit(n) }
            }),
        )
        .unwrap()
        .to_string();
        assert!(out.contains("fn __scope_recent"), "{out}");
        assert!(out.contains("pub trait PostScopes"), "{out}");
        // What `Post::query()` answers.
        let started = "Query < Post , < Post as loco_rs :: orm :: Model > :: QueryScope , \
                       < Post as loco_rs :: orm :: Model > :: DefaultLoads >";
        assert!(
            out.contains(&format!("impl PostScopes for {started}")),
            "{out}"
        );
        assert!(
            out.contains("< Self as loco_rs :: orm :: Model > :: query ()"),
            "{out}"
        );
    }

    #[test]
    fn misuse_is_a_compile_error() {
        assert!(error(quote!(impl Post { fn f() {} })).contains("found no `#[scope]`"));
        assert!(error(quote!(impl Post { #[scope] fn f(&self) {} })).contains("not `self`"));
        assert!(
            error(quote!(impl Post { #[scope] async fn f(q: Q) -> Q { q } }))
                .contains("cannot be `async`")
        );
        assert!(error(quote!(impl Post {
            #[scope] fn a(q: Query<Post>) -> Query<Post> { q }
            #[scope] fn b(q: Query<Tag>) -> Query<Tag> { q }
        }))
        .contains("same query type"));
        assert!(lone(&quote!(
            fn f() {}
        ))
        .to_string()
        .contains("needs `#[scopes]`"));
    }
}
