//! `#[terminals]`: a method that runs statements on `db: &E` loses the argument. It returns a
//! `Run`, which runs on the executor in scope when awaited, or on the one `.on(&e)` names.
//! The method itself stays, hidden, as `__in_<name>`, for callers that hold an executor.

use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote, ToTokens};
use syn::{
    Attribute, FnArg, GenericParam, Ident, ImplItem, Item, Pat, ReturnType, Signature, TraitItem,
    Type, TypeParamBound, WherePredicate,
};

pub(crate) fn terminals_impl(args: Tokens, input: Tokens) -> syn::Result<Tokens> {
    let p: syn::Path = if args.is_empty() {
        syn::parse_quote!(::loco_orm)
    } else {
        let arg: syn::MetaNameValue = syn::parse2(args)?;
        if !arg.path.is_ident("crate") {
            return Err(syn::Error::new_spanned(
                arg.path,
                "#[terminals] takes only `crate = path`",
            ));
        }
        crate::args::crate_path(&arg.value)?
    };
    let mut out = Tokens::new();
    match syn::parse2::<Item>(input)? {
        Item::Impl(mut block) => {
            let renaming = block.trait_.is_some();
            let mut items = Vec::new();
            for item in block.items.drain(..) {
                let ImplItem::Fn(mut f) = item else {
                    items.push(item);
                    continue;
                };
                let public = renaming || matches!(f.vis, syn::Visibility::Public(_));
                match Terminal::of(&f.sig).filter(|_| public) {
                    Some(t) => {
                        if !renaming {
                            let inline = f.sig.asyncness.is_some().then_some(&f.block);
                            let (sig, body) = t.wrapper(&f.sig, &p, inline);
                            let attrs = &f.attrs;
                            let vis = &f.vis;
                            items.push(syn::parse2(quote!(#(#attrs)* #vis #sig { #body }))?);
                        }
                        hide(&mut f.attrs, &mut f.sig, !renaming);
                        items.push(ImplItem::Fn(f));
                    }
                    None => items.push(ImplItem::Fn(f)),
                }
            }
            block.items = items;
            block.to_tokens(&mut out);
        }
        Item::Trait(mut block) => {
            let mut items = Vec::new();
            for item in block.items.drain(..) {
                let TraitItem::Fn(mut f) = item else {
                    items.push(item);
                    continue;
                };
                if let Some(t) = Terminal::of(&f.sig) {
                    let (sig, body) = t.wrapper(&f.sig, &p, None);
                    let attrs = &f.attrs;
                    items.push(syn::parse2(quote!(#(#attrs)* #sig { #body }))?);
                    hide(&mut f.attrs, &mut f.sig, true);
                }
                items.push(TraitItem::Fn(f));
            }
            block.items = items;
            block.to_tokens(&mut out);
        }
        other => {
            return Err(syn::Error::new_spanned(
                other,
                "#[terminals] goes on an impl or a trait",
            ))
        }
    }
    Ok(out)
}

/// Rename to `__in_<name>`; out of the docs when it sits next to its wrapper.
fn hide(attrs: &mut Vec<Attribute>, sig: &mut Signature, twin: bool) {
    sig.ident = format_ident!("__in_{}", sig.ident);
    if twin {
        attrs.retain(|a| !a.path().is_ident("doc") && !a.path().is_ident("must_use"));
        attrs.push(syn::parse_quote!(#[doc(hidden)]));
    }
}

/// A method that takes `db: &E`, `E` a generic of its own used nowhere else, and returns a
/// future of a `Result`.
struct Terminal {
    db: usize,
    ty: Ident,
    output: Type,
    sends: bool,
    write: bool,
    /// A `Lockable` bound: `.on` takes only an executor that can take row locks.
    lock: bool,
    carried: Vec<TypeParamBound>,
}

impl Terminal {
    fn of(sig: &Signature) -> Option<Self> {
        if sig.ident.to_string().starts_with("__") {
            return None;
        }
        sig.inputs.iter().enumerate().find_map(|(i, arg)| {
            let FnArg::Typed(arg) = arg else { return None };
            let Type::Reference(r) = &*arg.ty else {
                return None;
            };
            let Type::Path(p) = &*r.elem else { return None };
            let ty = p.path.get_ident()?;
            sig.generics
                .type_params()
                .any(|g| g.ident == *ty)
                .then_some(())?;
            Self::with(sig, i, ty.clone())
        })
    }

    fn with(sig: &Signature, db: usize, ty: Ident) -> Option<Self> {
        let (output, sends) = match &sig.output {
            ReturnType::Type(_, ty) if sig.asyncness.is_some() => ((**ty).clone(), false),
            ReturnType::Type(_, ty) => future_output(ty)?,
            ReturnType::Default => return None,
        };
        let mut bounds = Vec::new();
        for p in sig.generics.type_params().filter(|g| g.ident == ty) {
            bounds.extend(p.bounds.iter().cloned());
        }
        for pred in sig.generics.where_clause.iter().flat_map(|w| &w.predicates) {
            let WherePredicate::Type(pt) = pred else {
                continue;
            };
            if is_ident(&pt.bounded_ty, &ty) {
                bounds.extend(pt.bounds.iter().cloned());
            } else if mentions(pred, &ty) {
                return None;
            }
        }
        let names: Vec<String> = bounds.iter().filter_map(bound_name).collect();
        let elsewhere = sig
            .inputs
            .iter()
            .enumerate()
            .any(|(i, a)| i != db && mentions(a, &ty))
            || mentions(&sig.output, &ty)
            || sig.generics.params.iter().any(|g| match g {
                GenericParam::Type(t) if t.ident != ty => t.bounds.iter().any(|b| mentions(b, &ty)),
                _ => false,
            });
        let exec = |n: &String| {
            matches!(
                n.as_str(),
                "Executor" | "Primary" | "Writes" | "Suits" | "Lockable"
            )
        };
        let known = names.iter().all(|n| exec(n) || n == "Send" || n == "Sync");
        if elsewhere || !known || !names.iter().any(exec) || !is_result(&output) {
            return None;
        }
        let lock = names.iter().any(|n| n == "Lockable");
        let write = names
            .iter()
            .any(|n| n != "Executor" && n != "Send" && n != "Sync");
        // A bound past `Executor` and `Primary` names another generic (`Suits<Self::Write>`,
        // `Writes<M>`): the wrapper keeps it, on `Current`, for the caller to settle.
        let carried = bounds
            .into_iter()
            .filter(|b| bound_name(b).is_some_and(|n| n == "Writes" || n == "Suits"))
            .collect();
        Some(Self {
            db,
            ty,
            output,
            sends,
            write,
            lock,
            carried,
        })
    }

    /// The public method. With `inline` (the body of an `async` original) it runs that body
    /// itself on `Current`, so its future holds the arguments once, not once more around a
    /// call to the twin.
    fn wrapper(
        &self,
        sig: &Signature,
        p: &syn::Path,
        inline: Option<&syn::Block>,
    ) -> (Signature, Tokens) {
        let mut wrapper = sig.clone();
        wrapper.asyncness = None;
        let ty = &self.ty;
        let mut args = Vec::new();
        let mut binds = Vec::new();
        let mut inputs = syn::punctuated::Punctuated::new();
        for (i, arg) in sig.inputs.iter().enumerate() {
            match arg {
                FnArg::Receiver(r) => {
                    let mut r = r.clone();
                    if r.reference.is_none() && inline.is_none() {
                        r.mutability = None;
                    }
                    args.push(quote!(self));
                    inputs.push(FnArg::Receiver(r));
                }
                FnArg::Typed(t) if i == self.db => {
                    let pat = &t.pat;
                    binds.push(quote!(let #pat: &#p::Current = &__db;));
                    args.push(quote!(&__db));
                }
                FnArg::Typed(t) => {
                    let name = match &*t.pat {
                        Pat::Ident(p) if p.subpat.is_none() => p.ident.clone(),
                        _ => format_ident!("__arg{i}"),
                    };
                    let pat = &t.pat;
                    binds.push(quote!(let #pat = #name;));
                    let mut t = t.clone();
                    t.pat = syn::parse_quote!(#name);
                    args.push(quote!(#name));
                    inputs.push(FnArg::Typed(t));
                }
            }
        }
        wrapper.inputs = inputs;
        if self.sends && sig.asyncness.is_none() {
            // The original builds part of its future before it awaits, and may hold an argument
            // only by reference there; the wrapper carries every argument into its future.
            sendable(&mut wrapper, ty);
        }
        let turbofish: Vec<Tokens> = sig
            .generics
            .params
            .iter()
            .filter_map(|g| match g {
                GenericParam::Type(t) if t.ident == *ty => Some(quote!(#p::Current)),
                GenericParam::Type(t) => Some(t.ident.to_token_stream()),
                GenericParam::Const(c) => Some(c.ident.to_token_stream()),
                GenericParam::Lifetime(_) => None,
            })
            .collect();
        wrapper.generics.params = sig
            .generics
            .params
            .iter()
            .filter(|g| !matches!(g, GenericParam::Type(t) if t.ident == *ty))
            .cloned()
            .collect();
        if let Some(w) = &mut wrapper.generics.where_clause {
            w.predicates = w
                .predicates
                .iter()
                .filter(|p| !matches!(p, WherePredicate::Type(t) if is_ident(&t.bounded_ty, ty)))
                .cloned()
                .collect();
        }
        if !self.carried.is_empty() {
            let carried = &self.carried;
            wrapper
                .generics
                .make_where_clause()
                .predicates
                .push(syn::parse_quote!(#p::Current: #(#carried)+*));
        }
        let output = &self.output;
        let send = self.sends.then(|| quote!(+ Send));
        let kind = match self.carried.first().and_then(|b| write_kind(b, p)) {
            Some(w) => quote!(PrimaryOnly<#w>),
            None if self.lock => quote!(Locking),
            None if self.write => quote!(PrimaryOnly),
            None => quote!(AnyExec),
        };
        wrapper.output = syn::parse_quote! {
            -> #p::exec::Run<
                impl ::core::future::IntoFuture<
                    Output = #output,
                    IntoFuture = impl ::core::future::Future<Output = #output> #send,
                >,
                #p::exec::#kind,
            >
        };
        if let Some(block) = inline {
            let body = quote! {
                #p::exec::Run::__lazy(move || async move {
                    #[allow(dead_code)]
                    type #ty = #p::Current;
                    let __db = #p::Current::get()?;
                    #(#binds)*
                    let __out: #output = #block;
                    __out
                })
            };
            return (wrapper, body);
        }
        let twin = format_ident!("__in_{}", sig.ident);
        let body = quote! {
            #p::exec::Run::__lazy(move || async move {
                let __db = #p::Current::get()?;
                Self::#twin::<#(#turbofish),*>(#(#args),*).await
            })
        };
        (wrapper, body)
    }
}

/// The write kind a `Suits<W>` or `Writes<M>` bound names, for `.on` to check its executor.
fn write_kind(bound: &TypeParamBound, p: &syn::Path) -> Option<Tokens> {
    let TypeParamBound::Trait(t) = bound else {
        return None;
    };
    let seg = t.path.segments.last()?;
    let syn::PathArguments::AngleBracketed(a) = &seg.arguments else {
        return None;
    };
    let Some(syn::GenericArgument::Type(arg)) = a.args.first() else {
        return None;
    };
    match seg.ident.to_string().as_str() {
        "Suits" => Some(arg.to_token_stream()),
        "Writes" => Some(quote!(<#arg as #p::Model>::Write)),
        _ => None,
    }
}

/// Bound by `Send` each argument the wrapper's future takes in.
fn sendable(wrapper: &mut Signature, db: &Ident) {
    let mut held = Vec::new();
    for arg in &mut wrapper.inputs {
        let FnArg::Typed(t) = arg else { continue };
        if let Type::ImplTrait(it) = &mut *t.ty {
            it.bounds.push(syn::parse_quote!(::core::marker::Send));
        }
        for g in wrapper.generics.type_params() {
            if g.ident != *db && mentions(&t.ty, &g.ident) && !held.contains(&g.ident) {
                held.push(g.ident.clone());
            }
        }
    }
    let wc = wrapper.generics.make_where_clause();
    for g in held {
        wc.predicates
            .push(syn::parse_quote!(#g: ::core::marker::Send));
    }
}

/// `impl Future<Output = T> (+ Send)`: `T`, and whether it is `Send`.
fn future_output(ty: &Type) -> Option<(Type, bool)> {
    let Type::ImplTrait(it) = ty else { return None };
    let mut output = None;
    let mut sends = false;
    for b in &it.bounds {
        let TypeParamBound::Trait(t) = b else {
            continue;
        };
        let last = t.path.segments.last()?;
        match last.ident.to_string().as_str() {
            "Send" => sends = true,
            "Future" => {
                let syn::PathArguments::AngleBracketed(a) = &last.arguments else {
                    return None;
                };
                output = a.args.iter().find_map(|a| match a {
                    syn::GenericArgument::AssocType(at) if at.ident == "Output" => {
                        Some(at.ty.clone())
                    }
                    _ => None,
                });
            }
            _ => {}
        }
    }
    Some((output?, sends))
}

fn is_result(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Result"))
}

fn is_ident(ty: &Type, ident: &Ident) -> bool {
    matches!(ty, Type::Path(p) if p.qself.is_none() && p.path.is_ident(ident))
}

fn bound_name(b: &TypeParamBound) -> Option<String> {
    let TypeParamBound::Trait(t) = b else {
        return None;
    };
    Some(t.path.segments.last()?.ident.to_string())
}

/// Whether `node` names `ident` anywhere.
fn mentions<T: ToTokens>(node: &T, ident: &Ident) -> bool {
    node.to_token_stream().into_iter().any(|t| has(&t, ident))
}

fn has(t: &proc_macro2::TokenTree, ident: &Ident) -> bool {
    match t {
        proc_macro2::TokenTree::Ident(i) => i == ident,
        proc_macro2::TokenTree::Group(g) => g.stream().into_iter().any(|t| has(&t, ident)),
        _ => false,
    }
}
