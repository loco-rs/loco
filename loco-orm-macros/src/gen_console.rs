//! The console registration (`console` feature): `#[model]` implements `ConsoleRegister`, and
//! `#[console]` adds a model's marked methods. The work is in `loco_orm::console::model`; what is
//! generated here only lists what the model has.

use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, FnArg, Ident, ImplItem, ImplItemFn, ItemImpl, Result, ReturnType, Type};

use crate::model::Generator;

/// The most arguments a scope or `#[console]` method may take from a script.
pub const MAX_ARGUMENTS: usize = 2;

impl Generator<'_> {
    /// `impl ConsoleRegister for Model`, when the macros are built with the console.
    pub(crate) fn console(&self) -> Option<Tokens> {
        if !cfg!(feature = "console") {
            return None;
        }
        let (krate, model) = (&self.krate, self.model);
        let name = self.model_name.as_str();
        let relations = self.relations.iter().map(|relation| {
            let relation = &relation.name;
            quote!(__console.relation(#model::#relation);)
        });
        let opaque = self.fields.iter().filter_map(|field| {
            let ty = &field.ty;
            let Type::Path(path) = ty else { return None };
            let last = path.path.segments.last()?.ident.to_string();
            // `Encrypted<S>` says how to seal itself; these do not.
            (last.starts_with("Encrypted") && last != "Encrypted").then(|| {
                let name = field.ident.unraw().to_string();
                quote!(__console.opaque(#name);)
            })
        });
        let writable = (self.writable && self.has_key())
            .then(|| quote!(__console.writable(#model::column_defaults);));
        Some(quote! {
            #krate::__console_items! {
                const _: () = {
                    impl #krate::console::ConsoleRegister for #model {
                        #[inline]
                        fn register(engine: &mut #krate::console::rhai::Engine) {
                            #[allow(unused_imports)]
                            use #krate::console::model::NoHooks as _;
                            let mut __console =
                                #krate::console::model::Registration::<#model>::new(engine, #name);
                            #(#opaque)*
                            #writable
                            #(#relations)*
                            <#model>::__console_scopes(&mut __console);
                            <#model>::__console_methods(&mut __console);
                            __console.finish();
                        }
                    }
                };
            }
        })
    }
}

/// The closure arguments `__a0, __a1`, and the statements that read each as its type into
/// `__v0, __v1`, with the expressions to call with. `None` for a type a script cannot pass.
pub fn arguments(
    krate: &Tokens,
    types: &[&Type],
) -> Option<(Vec<Ident>, Vec<Tokens>, Vec<Tokens>)> {
    let (mut idents, mut reads, mut passed) = (Vec::new(), Vec::new(), Vec::new());
    for (at, ty) in types.iter().enumerate() {
        let (given, value) = (format_ident!("__a{at}"), format_ident!("__v{at}"));
        let (owned, pass) = match ty {
            Type::Reference(reference) if reference.mutability.is_none() => {
                match &*reference.elem {
                    Type::Path(path) if path.path.is_ident("str") => {
                        (quote!(::std::string::String), quote!(&#value))
                    }
                    _ => return None,
                }
            }
            Type::Reference(_) | Type::ImplTrait(_) => return None,
            // A borrow inside (`Option<&str>`) has nothing to borrow from.
            owned if borrows(&quote!(#owned)) => return None,
            owned => (quote!(#owned), quote!(#value)),
        };
        reads.push(quote! {
            let #value: #owned = (&&#krate::console::model::Argument::<#owned>::new()).read(&#given)?;
        });
        idents.push(given);
        passed.push(pass);
    }
    Some((idents, reads, passed))
}

/// Whether a type has a reference or a lifetime anywhere in it.
fn borrows(ty: &Tokens) -> bool {
    ty.clone().into_iter().any(|tree| match tree {
        proc_macro2::TokenTree::Punct(punct) => matches!(punct.as_char(), '&' | '\''),
        proc_macro2::TokenTree::Group(group) => borrows(&group.stream()),
        _ => false,
    })
}

/// Brings the traits [`arguments`] reads through into scope.
pub fn argument_traits(krate: &Tokens) -> Tokens {
    quote! {
        #[allow(unused_imports)]
        use #krate::console::model::{ArgumentDeserialize as _, ArgumentOther as _};
    }
}

/// `#[console]` / `#[console(crate = path)]` on an `impl Model` block.
pub fn expand(args: Tokens, input: Tokens) -> Result<Tokens> {
    let krate = crate::scopes::orm_crate(args, "console")?;
    let mut block: ItemImpl = syn::parse2(input).map_err(|error| {
        Error::new(
            error.span(),
            "`#[console]` goes on an `impl Model` block, and marks the methods inside it",
        )
    })?;
    if block.trait_.is_some() {
        return Err(Error::new(
            block.span(),
            "`#[console]` goes on an inherent `impl Model` block",
        ));
    }
    let mut marked = Vec::new();
    let mut hidden = Vec::new();
    for item in &mut block.items {
        let ImplItem::Fn(function) = item else {
            continue;
        };
        let before = function.attrs.len();
        function.attrs.retain(|a| !a.path().is_ident("console"));
        if function.attrs.len() == before {
            hidden.push(function.clone());
        } else {
            marked.push(function.clone());
        }
    }
    if !cfg!(feature = "console") {
        return Ok(crate::own_scope::move_impls(quote!(#block)));
    }
    let model = &block.self_ty;
    let registrations = marked
        .iter()
        .map(|function| register(&krate, model, function))
        .collect::<Result<Vec<_>>>()?;
    // A method a script could reach for but may not call says how to allow it.
    let refusals = hidden.iter().filter_map(|function| {
        let receiver = function.sig.receiver()?;
        let public = !matches!(function.vis, syn::Visibility::Inherited);
        let taken = function.sig.inputs.len() - 1;
        let name = function.sig.ident.unraw().to_string();
        (public && receiver.colon_token.is_none() && taken <= MAX_ARGUMENTS)
            .then(|| quote!(__console.hidden(#name, #taken);))
    });
    let traits = argument_traits(&krate);
    Ok(crate::own_scope::move_impls(quote! {
        #block
        #krate::__console_items! {
            impl #model {
                #[doc(hidden)]
                #[inline]
                pub fn __console_methods(
                    __console: &mut #krate::console::model::Registration<'_, Self>,
                ) {
                    #traits
                    #[allow(unused_imports)]
                    use #krate::console::model::{
                        ReturnedDebug as _, ReturnedSerialize as _, ReturnedValue as _,
                    };
                    #(#refusals)*
                    #(#registrations)*
                }
            }
        }
    }))
}

/// The registration of one marked method.
fn register(krate: &Tokens, model: &Type, function: &ImplItemFn) -> Result<Tokens> {
    let signature = &function.sig;
    let name = &signature.ident;
    let script_name = name.unraw().to_string();
    let refuse = |what: &str| {
        Err(Error::new(
            signature.span(),
            format!("a `#[console]` method {what}"),
        ))
    };
    if !signature.generics.params.is_empty() {
        return refuse("cannot be generic");
    }
    let types: Vec<&Type> = signature
        .inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Typed(typed) => Some(&*typed.ty),
            FnArg::Receiver(_) => None,
        })
        .collect();
    if types.len() > MAX_ARGUMENTS {
        return refuse("takes at most two arguments");
    }
    let Some((idents, reads, passed)) = arguments(krate, &types) else {
        return refuse(
            "takes owned values or `&str` (not a database: it runs on the one in scope)",
        );
    };
    let receiver = signature.receiver();
    let call = match receiver {
        None => quote!(<#model>::#name(#(#passed),*)),
        Some(receiver) if receiver.colon_token.is_some() => {
            return refuse("takes `&self`, `&mut self` or `self`")
        }
        Some(receiver) if receiver.reference.is_none() => {
            quote!(<#model>::#name(::core::clone::Clone::clone(__it.record()), #(#passed),*))
        }
        Some(receiver) if receiver.mutability.is_some() => {
            quote!(<#model>::#name(__it.record_mut(), #(#passed),*))
        }
        Some(_) => quote!(<#model>::#name(__it.record(), #(#passed),*)),
    };
    let value = if signature.asyncness.is_some() {
        quote! {
            #krate::console::wait(async {
                ::core::result::Result::<_, #krate::Error>::Ok(#call.await)
            })?
        }
    } else {
        call
    };
    let checked = if returns_result(&signature.output) {
        quote!(let __value = __value.map_err(#krate::console::error)?;)
    } else {
        quote!()
    };
    let written = signature
        .receiver()
        .is_some_and(|r| r.reference.is_some() && r.mutability.is_some())
        .then(|| quote!(__it.written()?;));
    let body = quote! {
        #(#reads)*
        let __value = #value;
        #written
        #checked
        ::core::result::Result::Ok(#krate::console::model::Returned(__value).script())
    };
    let count = types.len();
    let dynamic = quote!(#krate::console::rhai::Dynamic);
    let cfg = function.attrs.iter().filter(|a| a.path().is_ident("cfg"));
    let registration = if receiver.is_some() {
        let method = Ident::new(&format!("method{count}"), Span::call_site());
        quote! {
            __console.#method(#script_name, |__it, #(#idents: #dynamic),*| {
                #body
            });
        }
    } else {
        let method = Ident::new(&format!("function{count}"), Span::call_site());
        quote! {
            __console.#method(#script_name, |#(#idents: #dynamic),*| {
                #body
            });
        }
    };
    // A method compiled out takes its registration with it.
    Ok(quote!(#(#cfg)* { #registration }))
}

/// Whether the return type is a `Result`, by its name (`Result<T>`, `loco_rs::Result<T>`).
fn returns_result(output: &ReturnType) -> bool {
    let ReturnType::Type(_, ty) = output else {
        return false;
    };
    matches!(&**ty, Type::Path(path) if path
        .path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "Result"))
}
