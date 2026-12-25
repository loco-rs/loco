//! `#[terminals]`: a method that runs statements on `db: &E` loses the argument. It returns a
//! `Run`, which runs on the executor in scope when awaited, or on the one `.on(&e)` names.
//! The method itself stays, hidden, as `__in_<name>`, for callers that hold an executor.

use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote, ToTokens};
use syn::{
    Attribute, Block, FnArg, GenericParam, Ident, ImplItem, Item, Pat, ReturnType, Signature,
    TraitItem, Type, TypeParamBound, Visibility, WherePredicate,
};

pub fn terminals_impl(args: Tokens, input: Tokens) -> syn::Result<Tokens> {
    let p: syn::Path = if args.is_empty() {
        syn::parse_quote!(::loco_orm)
    } else {
        let arg: syn::MetaNameValue = syn::parse2(args)?;
        if !arg.path.is_ident("crate") {
            let msg = "#[terminals] takes only `crate = path`";
            return Err(syn::Error::new_spanned(arg.path, msg));
        }
        crate::args::crate_path(&arg.value)?
    };
    expand(&p, input)
}

/// What `#[terminals(crate = p)]` makes of a generated impl, for a macro that writes the impl
/// itself: the attribute in its output would send the block through the compiler once more.
pub fn in_place(p: &Tokens, block: Tokens) -> Tokens {
    syn::parse2(p.clone())
        .and_then(|p| expand(&p, block))
        .unwrap_or_else(|error| error.to_compile_error())
}

/// The type of a terminal over any executor that gives `output`, for a generated method that
/// hands on the terminal written in loco-orm.
pub fn run_of(p: &Tokens, output: &Tokens) -> Tokens {
    quote! {
        #p::exec::Run<
            impl ::core::future::IntoFuture<
                Output = #output,
                IntoFuture = impl ::core::future::Future<Output = #output>,
            >,
            #p::exec::AnyExec,
        >
    }
}

fn expand(p: &syn::Path, input: Tokens) -> syn::Result<Tokens> {
    // Each terminal: its wrapper, then the original renamed (hidden when the wrapper is there).
    let split = |attrs: &mut Vec<Attribute>,
                 vis: &Visibility,
                 sig: &mut Signature,
                 block: Option<Block>,
                 wrap: bool| {
        let t = Terminal::of(sig)?;
        let out = wrap.then(|| t.wrapper(attrs, vis, sig, p, block));
        sig.ident = format_ident!("__in_{}", sig.ident);
        if wrap {
            attrs.retain(|a| !a.path().is_ident("doc") && !a.path().is_ident("must_use"));
            attrs.push(syn::parse_quote!(#[doc(hidden)]));
        }
        out
    };
    let out = match syn::parse2::<Item>(input)? {
        Item::Impl(mut block) => {
            let renaming = block.trait_.is_some();
            let mut items = Vec::new();
            for mut item in block.items.drain(..) {
                if let ImplItem::Fn(f) = &mut item
                    && (renaming || matches!(f.vis, Visibility::Public(_)))
                {
                    let body = f.sig.asyncness.is_some().then(|| f.block.clone());
                    let vis = f.vis.clone();
                    let wrapper = split(&mut f.attrs, &vis, &mut f.sig, body, !renaming);
                    items.extend(wrapper.map(syn::parse2).transpose()?);
                }
                items.push(item);
            }
            block.items = items;
            block.into_token_stream()
        }
        Item::Trait(mut block) => {
            let mut items = Vec::new();
            for mut item in block.items.drain(..) {
                if let TraitItem::Fn(f) = &mut item {
                    let inherited = Visibility::Inherited;
                    let wrapper = split(&mut f.attrs, &inherited, &mut f.sig, None, true);
                    items.extend(wrapper.map(syn::parse2).transpose()?);
                }
                items.push(item);
            }
            block.items = items;
            block.into_token_stream()
        }
        other => {
            let msg = "#[terminals] goes on an impl or a trait";
            return Err(syn::Error::new_spanned(other, msg));
        }
    };
    Ok(out)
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
        attrs: &[Attribute],
        vis: &Visibility,
        sig: &Signature,
        p: &syn::Path,
        inline: Option<Block>,
    ) -> Tokens {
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
        if self.sends && sig.asyncness.is_none() {
            // The original builds part of its future before it awaits, and may hold an argument
            // only by reference there; the wrapper carries every argument into its future.
            sendable(&mut wrapper, ty);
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
        let twin = format_ident!("__in_{}", sig.ident);
        let body = inline.map_or_else(
            || {
                quote! {
                    let __db = #p::Current::get()?;
                    Self::#twin::<#(#turbofish),*>(#(#args),*).await
                }
            },
            |block| {
                quote! {
                    #[allow(dead_code)]
                    type #ty = #p::Current;
                    let __db = #p::Current::get()?;
                    #(#binds)*
                    let __out: #output = #block;
                    __out
                }
            },
        );
        quote! {
            #(#attrs)*
            #[track_caller]
            #vis #wrapper {
                let __at = ::core::panic::Location::caller();
                #p::exec::Run::__lazy(move || async move {
                    // Awaited where it is written: wrapping the future would copy it, so the
                    // call site is tracked (boxed) only once something listens.
                    if #p::exec::__listening() {
                        ::std::boxed::Box::pin(#p::exec::__source(__at, async move { #body })).await
                    } else {
                        #body
                    }
                })
            }
        }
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
    let mut rest = Vec::new();
    for g in wrapper.generics.type_params_mut() {
        if !held.contains(&g.ident) {
        } else if g.bounds.is_empty() {
            rest.push(g.ident.clone());
        } else {
            g.bounds.push(syn::parse_quote!(::core::marker::Send));
        }
    }
    let wc = wrapper.generics.make_where_clause();
    for g in rest {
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
