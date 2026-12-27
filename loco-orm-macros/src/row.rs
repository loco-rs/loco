//! `#[derive(Row)]` and `#[projection]`.

use crate::{
    crate_path, crate_tokens, quote, quote_spanned, Error, Expr, Fields, IdentExt, ItemStruct,
    Meta, Punctuated, Result, Span, Spanned, Token, Tokens,
};

pub fn derive_row_impl(input: Tokens) -> Result<Tokens> {
    let item: syn::DeriveInput = syn::parse2(input)?;
    let syn::Data::Struct(data) = &item.data else {
        return Err(Error::new(
            item.ident.span(),
            "`#[derive(Row)]` reads a struct of named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(
            item.ident.span(),
            "`#[derive(Row)]` reads a struct of named fields; use a tuple type for positional rows",
        ));
    };
    let mut krate = None;
    for attr in item.attrs.iter().filter(|a| a.path().is_ident("row")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("crate") {
                return Err(meta.error("only `#[row(crate = path)]` is supported on the struct"));
            }
            krate = Some(crate_path(&meta.value()?.parse()?)?);
            Ok(())
        })?;
    }
    let krate = crate_tokens(krate.as_ref());
    let name = &item.ident;
    let name_text = name.to_string();
    let mut reads = Vec::new();
    let mut columns = Vec::new();
    for (at, field) in fields.named.iter().enumerate() {
        #[allow(clippy::expect_used, reason = "`Fields::Named` fields have idents")]
        let ident = field.ident.as_ref().expect("named field");
        let mut column = ident.unraw().to_string();
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("row")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    let lit: syn::LitStr = meta.value()?.parse()?;
                    column = lit.value();
                    Ok(())
                } else {
                    Err(meta.error("only `#[row(rename = \"column\")]` is supported"))
                }
            })?;
        }
        let ty = &field.ty;
        reads.push(quote_spanned! {ty.span()=>
            #ident: #krate::raw::read_named::<#ty>(row, start + #at, #name_text, #column)?
        });
        columns.push(column);
    }
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #krate::raw::FromRow for #name #ty_generics #where_clause {
            const NAME: &'static str = #name_text;
            const NAMED: bool = true;
            fn __places(
                names: &[::std::string::String],
            ) -> #krate::Result<::std::vec::Vec<usize>> {
                ::core::result::Result::Ok(#krate::raw::places(names, &[#(#columns),*]))
            }
            fn __from_raw(row: &#krate::__private::Row, start: usize) -> #krate::Result<Self> {
                ::core::result::Result::Ok(Self { #(#reads,)* })
            }
        }

        impl #impl_generics #krate::raw::ExtraValues for #name #ty_generics #where_clause {}
    })
}

pub fn projection_impl(args: Tokens, input: Tokens) -> Result<Tokens> {
    let mut krate = None;
    let mut model: Option<syn::Path> = None;
    let metas = syn::parse::Parser::parse2(Punctuated::<Meta, Token![,]>::parse_terminated, args)?;
    for meta in &metas {
        match meta {
            Meta::Path(path) if model.is_none() => model = Some(path.clone()),
            Meta::NameValue(pair) if pair.path.is_ident("crate") => {
                krate = Some(crate_path(&pair.value)?);
            }
            _ => {
                return Err(Error::new(
                    meta.span(),
                    "`#[projection(Model)]` takes the model the columns belong to (and `crate = path`)",
                ));
            }
        }
    }
    let model = model.ok_or_else(|| {
        Error::new(
            Span::call_site(),
            "`#[projection(Model)]` needs the model the columns belong to",
        )
    })?;
    let mut item: ItemStruct = syn::parse2(input)?;
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new(
            item.ident.span(),
            "`#[projection(Model)]` is for a struct of named fields",
        ));
    };
    let krate = crate_tokens(krate.as_ref());
    let q = quote!(#krate::query);
    let mut nodes = Vec::new();
    let mut reads = Vec::new();
    let mut names = Vec::new();
    for field in &mut fields.named {
        #[allow(clippy::expect_used, reason = "`Fields::Named` fields have idents")]
        let ident = field.ident.clone().expect("named field");
        names.push(ident.to_string());
        let mut expr: Option<Expr> = None;
        let mut kept = Vec::new();
        for attr in std::mem::take(&mut field.attrs) {
            if attr.path().is_ident("select") {
                expr = Some(attr.parse_args::<Expr>()?);
            } else {
                kept.push(attr);
            }
        }
        field.attrs = kept;
        let has_expr = expr.is_some();
        let expr = expr.map_or_else(|| quote!(#model::#ident), |e| quote!(#e));
        let span = field.ty.span();
        if has_expr {
            let label = ident.to_string();
            nodes.push(quote_spanned! {span=>
                #q::__projection_node_named::<#model, _, _>(#expr, #label, out);
            });
        } else {
            nodes.push(quote_spanned! {span=>
                #q::__projection_node::<#model, _, _>(#expr, out);
            });
        }
        reads.push(quote_spanned! {span=>
            #ident: #q::__projection_read::<#model, _, _>(#expr, row, index)?
        });
    }
    let name = &item.ident;
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();
    Ok(crate::own_scope::move_impls(quote! {
        #item

        impl #impl_generics #name #ty_generics #where_clause {
            /// The attributes a row of this select carries, in select order (Rails
            /// `record.attributes.keys` of a custom select).
            pub const ATTRIBUTE_NAMES: &'static [&'static str] = &[#(#names),*];
        }

        impl #impl_generics #q::ProjectionOf<#model> for #name #ty_generics #where_clause {
            fn __nodes(out: &mut #q::ProjectionNodes) {
                #(#nodes)*
            }
            fn __decode(row: &#krate::__private::Row, index: &mut usize) -> #krate::Result<Self> {
                ::core::result::Result::Ok(Self { #(#reads,)* })
            }
        }
    }))
}
