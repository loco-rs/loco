//! `#[boxed]`: an `async fn` whose code stays in the crate that defines it.
//!
//! The compiler builds the body of an `async fn` in every crate that awaits it, with all the
//! futures inside. For a command such as a migration that is hundreds of kilobytes in each of
//! them. A function that returns a boxed future is built once.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    parse_quote, AngleBracketedGenericArguments, FnArg, GenericArgument, GenericParam, ItemFn,
    Lifetime, PathArguments, ReturnType, Type, TypeParamBound,
};

pub fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let ItemFn {
        attrs,
        vis,
        mut sig,
        block,
    } = syn::parse2(input)?;
    if sig.asyncness.take().is_none() {
        return Err(syn::Error::new_spanned(
            sig,
            "`#[boxed]` needs an `async fn`",
        ));
    }
    for param in &sig.generics.params {
        if !matches!(param, GenericParam::Lifetime(_)) {
            return Err(syn::Error::new_spanned(
                param,
                "`#[boxed]` compiles a function once, so it cannot be generic",
            ));
        }
    }

    // One lifetime for everything the future borrows: a trait object has room for one.
    let fut: Lifetime = parse_quote!('fut);
    for param in &mut sig.generics.params {
        if let GenericParam::Lifetime(param) = param {
            param.bounds.push(fut.clone());
        }
    }
    let mut takes_self = false;
    for input in &mut sig.inputs {
        match input {
            FnArg::Receiver(receiver) => {
                takes_self = true;
                if let Some((_, lifetime)) = &mut receiver.reference {
                    lifetime.get_or_insert_with(|| fut.clone());
                }
                name_lifetimes(&mut receiver.ty, &fut)?;
            }
            FnArg::Typed(input) => name_lifetimes(&mut input.ty, &fut)?,
        }
    }
    sig.generics.params.insert(0, parse_quote!('fut));
    if takes_self {
        sig.generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(Self: 'fut));
    }
    let output = match &mut sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, ty) => {
            name_lifetimes(ty, &fut)?;
            quote!(#ty)
        }
    };
    sig.output = parse_quote! {
        -> ::std::pin::Pin<::std::boxed::Box<
            dyn ::std::future::Future<Output = #output> + ::std::marker::Send + 'fut
        >>
    };
    Ok(quote! {
        #(#attrs)*
        #[inline(never)]
        #vis #sig {
            ::std::boxed::Box::pin(async move #block)
        }
    })
}

/// Writes `fut` where `ty` leaves a lifetime out.
fn name_lifetimes(ty: &mut Type, fut: &Lifetime) -> syn::Result<()> {
    match ty {
        Type::Reference(reference) => {
            name(reference.lifetime.get_or_insert_with(|| fut.clone()), fut);
            name_lifetimes(&mut reference.elem, fut)
        }
        Type::Slice(slice) => name_lifetimes(&mut slice.elem, fut),
        Type::Array(array) => name_lifetimes(&mut array.elem, fut),
        Type::Paren(paren) => name_lifetimes(&mut paren.elem, fut),
        Type::Tuple(tuple) => tuple
            .elems
            .iter_mut()
            .try_for_each(|ty| name_lifetimes(ty, fut)),
        Type::Path(path) => {
            for segment in &mut path.path.segments {
                if let PathArguments::AngleBracketed(arguments) = &mut segment.arguments {
                    name_in(arguments, fut)?;
                }
            }
            Ok(())
        }
        Type::TraitObject(object) => {
            for bound in &mut object.bounds {
                if let TypeParamBound::Lifetime(lifetime) = bound {
                    name(lifetime, fut);
                }
            }
            Ok(())
        }
        // A lifetime left out of a function pointer is the pointer's own.
        Type::BareFn(_) | Type::Never(_) => Ok(()),
        other => Err(syn::Error::new_spanned(
            other,
            "`#[boxed]` compiles a function once, so it takes no type of this kind",
        )),
    }
}

fn name_in(arguments: &mut AngleBracketedGenericArguments, fut: &Lifetime) -> syn::Result<()> {
    for argument in &mut arguments.args {
        match argument {
            GenericArgument::Lifetime(lifetime) => name(lifetime, fut),
            GenericArgument::Type(ty) => name_lifetimes(ty, fut)?,
            _ => {}
        }
    }
    Ok(())
}

fn name(lifetime: &mut Lifetime, fut: &Lifetime) {
    if lifetime.ident == "_" {
        *lifetime = fut.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `> >` and `>>` are the same type.
    fn without_spaces(tokens: &TokenStream) -> String {
        tokens.to_string().replace(' ', "")
    }

    fn expanded(input: TokenStream) -> String {
        without_spaces(&expand(input).unwrap())
    }

    #[test]
    fn the_future_is_a_trait_object_that_borrows_every_argument() {
        let found = expanded(quote! {
            /// Docs.
            pub async fn read<'s>(&self, session: &Session<'_>, own: &'s [&str]) -> Result<Row<'_>> {
                self.rows(session, own).await
            }
        });
        let expected = quote! {
            #[doc = r" Docs."]
            #[inline(never)]
            pub fn read<'fut, 's: 'fut>(
                &'fut self, session: &'fut Session<'fut>, own: &'s [&'fut str]
            ) -> ::std::pin::Pin<::std::boxed::Box<
                dyn ::std::future::Future<Output = Result<Row<'fut> > > + ::std::marker::Send + 'fut
            >>
            where Self: 'fut
            {
                ::std::boxed::Box::pin(async move { self.rows(session, own).await })
            }
        };
        assert_eq!(found, without_spaces(&expected));
    }

    #[test]
    fn refuses_what_is_compiled_again_for_each_caller() {
        for input in [
            quote! { async fn read<E: Executor>(db: &E) {} },
            quote! { async fn read(keep: impl Fn(i64) -> bool) {} },
        ] {
            let error = expand(input).unwrap_err().to_string();
            assert!(error.contains("compiles a function once"), "{error}");
        }
        let error = expand(quote! { fn read() {} }).unwrap_err().to_string();
        assert!(error.contains("needs an `async fn`"), "{error}");
    }
}
