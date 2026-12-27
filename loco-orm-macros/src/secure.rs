//! `#[has_secure_password]` on the struct and `#[encrypts]` on a field: Rails' class macros over
//! the digest column and the encrypted column types.

use crate::{
    format_ident, quote, Attribute, Error, Expr, Generator, Ident, Meta, Punctuated, Result, Token,
    Tokens, Type,
};
use proc_macro2::Span;
use syn::parse::Parser as _;
use syn::spanned::Spanned as _;

/// One `#[has_secure_password]` (Rails `has_secure_password :recovery_password, ..`).
#[derive(Clone)]
pub struct SecureDecl {
    /// The virtual attribute: `password` unless named.
    pub(crate) attribute: Ident,
    /// What goes to the digest column's `secure_password(..)`: `algorithm`, `cost`, `reset_token`.
    options: Vec<Meta>,
    /// `validations = false` leaves the rules out.
    pub(crate) validations: bool,
}

impl SecureDecl {
    /// `password_digest`.
    pub(crate) fn digest(&self) -> Ident {
        format_ident!("{}_digest", self.attribute)
    }

    /// `password_confirmation`.
    pub(crate) fn confirmation(&self) -> Ident {
        format_ident!("{}_confirmation", self.attribute)
    }

    /// `password_challenge`.
    pub(crate) fn challenge(&self) -> Ident {
        format_ident!("{}_challenge", self.attribute)
    }
}

const OPTIONS: &str = "`#[has_secure_password]` takes the attribute's name (`password` when left \
     out), `algorithm = argon2id`, `cost = n`, `reset_token = false`, `reset_token(expires_in = secs)` and `validations = false`";

/// `#[has_secure_password]`, `#[has_secure_password(recovery_password, validations = false)]`.
pub fn parse_secure_password(attr: &Attribute) -> Result<SecureDecl> {
    let mut decl = SecureDecl {
        attribute: Ident::new("password", Span::call_site()),
        options: Vec::new(),
        validations: true,
    };
    let metas = match &attr.meta {
        Meta::Path(_) => return Ok(decl),
        Meta::List(list) => {
            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?
        }
        Meta::NameValue(pair) => return Err(Error::new(pair.span(), OPTIONS)),
    };
    for (at, meta) in metas.into_iter().enumerate() {
        match &meta {
            Meta::Path(path) if at == 0 => {
                decl.attribute = path
                    .get_ident()
                    .cloned()
                    .ok_or_else(|| Error::new(path.span(), OPTIONS))?;
            }
            Meta::NameValue(pair) if pair.path.is_ident("validations") => {
                decl.validations = bool_value(&pair.value)?;
            }
            Meta::NameValue(pair)
                if ["algorithm", "cost", "reset_token"]
                    .iter()
                    .any(|name| pair.path.is_ident(name)) =>
            {
                decl.options.push(meta);
            }
            Meta::List(list) if list.path.is_ident("reset_token") => decl.options.push(meta),
            other => return Err(Error::new(other.span(), OPTIONS)),
        }
    }
    Ok(decl)
}

fn bool_value(value: &Expr) -> Result<bool> {
    if let Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Bool(flag),
        ..
    }) = value
    {
        return Ok(flag.value);
    }
    Err(Error::new(value.span(), "expected `true` or `false`"))
}

/// The fields `#[has_secure_password]` stands for: the digest column, and the virtual
/// `password`, `password_confirmation` and `password_challenge`. A field the struct already
/// declares is kept; a declared digest column only gets its `secure_password` marker.
pub fn inject_secure_fields(
    fields: &mut Punctuated<syn::Field, Token![,]>,
    declared: &[SecureDecl],
) {
    for decl in declared {
        let digest = decl.digest();
        let options = &decl.options;
        let marker = quote!(#[column(generate, secure_password(#(#options),*))]);
        if let Some(field) = fields
            .iter_mut()
            .find(|f| f.ident.as_ref() == Some(&digest))
        {
            let nullable = crate::option_inner(&field.ty).is_some();
            let marker = if nullable {
                quote!(#[column(secure_password(#(#options),*))])
            } else {
                marker
            };
            #[allow(clippy::expect_used, reason = "the attribute is written above")]
            let marker = Attribute::parse_outer
                .parse2(marker)
                .expect("a column marker parses");
            field.attrs.extend(marker);
        } else {
            push(fields, quote!(#marker pub #digest: ::std::string::String));
        }
        for name in [
            decl.attribute.clone(),
            decl.confirmation(),
            decl.challenge(),
        ] {
            if fields.iter().all(|f| f.ident.as_ref() != Some(&name)) {
                push(
                    fields,
                    quote!(#[transient] pub #name: ::core::option::Option<::std::string::String>),
                );
            }
        }
    }
}

fn push(fields: &mut Punctuated<syn::Field, Token![,]>, field: Tokens) {
    #[allow(clippy::expect_used, reason = "`pub name: ty` always parses")]
    fields.push(
        syn::Field::parse_named
            .parse2(field)
            .expect("an implied field parses"),
    );
}

/// `#[encrypts]` / `#[encrypts(deterministic, downcase)]` on a `String` or `Option<String>`
/// field: the field's type becomes the encrypted text type over the application's keys. Whether
/// the field has the attribute.
pub fn apply_encrypts(field: &mut syn::Field, krate: &Tokens) -> Result<bool> {
    let Some(at) = field
        .attrs
        .iter()
        .position(|a| a.path().is_ident("encrypts"))
    else {
        return Ok(false);
    };
    let attr = field.attrs.remove(at);
    let (mut deterministic, mut downcase) = (false, false);
    if !matches!(attr.meta, Meta::Path(_)) {
        for meta in attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)? {
            match &meta {
                Meta::Path(path) if path.is_ident("deterministic") => deterministic = true,
                Meta::Path(path) if path.is_ident("downcase") => downcase = true,
                other => return Err(Error::new(
                    other.span(),
                    "`#[encrypts]` takes `deterministic` (the column can be queried by equality) \
                         and `downcase`; for keys or schemes of your own declare the field \
                         `Encrypted<YourScheme>`",
                )),
            }
        }
    }
    let nullable = crate::option_inner(&field.ty).is_some();
    if !crate::is_string(&field.ty) {
        return Err(Error::new(
            field.ty.span(),
            "`#[encrypts]` goes on a `String` or `Option<String>` field",
        ));
    }
    let scheme = quote!(#krate::encryption::Configured<#deterministic, #downcase>);
    let ty = if nullable {
        quote!(::core::option::Option<#krate::Encrypted<#scheme>>)
    } else {
        quote!(#krate::Encrypted<#scheme>)
    };
    field.ty = syn::parse2::<Type>(ty)?;
    Ok(true)
}

impl Generator<'_> {
    /// `Model::__assigned`: a virtual password becomes its digest before anything validates.
    pub(crate) fn secure_assigned(&self) -> Option<Tokens> {
        let p = &self.private;
        if self.secure.is_empty() {
            return None;
        }
        let module = &self.module;
        let calls = self.secure.iter().map(|decl| {
            let digest = decl.digest();
            let attribute = format!("~{}", decl.attribute);
            quote!(#p::assign_password::<#module::#digest, _>(__values, #attribute, __make);)
        });
        let names = self
            .secure
            .iter()
            .map(|decl| format!("~{}", decl.attribute));
        Some(quote! {
            const PASSWORDS: &'static [&'static str] = &[#(#names),*];

            #[inline]
            fn __assigned<__V: #p::AssignedValues>(__values: &mut __V, __make: bool) {
                #(#calls)*
            }
        })
    }

    /// The validation statements of `#[has_secure_password]`.
    pub(crate) fn secure_rules(&self) -> Vec<Tokens> {
        let p = &self.private;
        let module = &self.module;
        self.secure
            .iter()
            .filter(|decl| decl.validations)
            .map(|decl| {
                let attribute = decl.attribute.to_string();
                let digest = decl.digest();
                quote!(#p::check_password::<#module::#digest>(__d, __e, #attribute);)
            })
            .collect()
    }

    /// `user.authenticate("..")` and, with a reset token, `user.password_reset_token()` and
    /// `User::find_by_password_reset_token(token)`.
    pub(crate) fn secure_items(&self) -> Option<Tokens> {
        let p = &self.private;
        if self.secure.is_empty() {
            return None;
        }
        let model = self.model;
        let module = &self.module;
        let vis = self.vis;
        let items = self.secure.iter().map(|decl| {
            let digest = decl.digest();
            let attribute = &decl.attribute;
            let (authenticate, by) = if attribute == "password" {
                (
                    format_ident!("authenticate"),
                    format_ident!("authenticate_by"),
                )
            } else {
                (
                    format_ident!("authenticate_{attribute}"),
                    format_ident!("authenticate_by_{attribute}"),
                )
            };
            let salt = format_ident!("{attribute}_salt");
            let alias = (attribute == "password").then(|| {
                quote! {
                    /// `authenticate` under its attribute's name (Rails `authenticate_password`).
                    #[must_use]
                    #[inline]
                    #vis fn authenticate_password(&self, password: &str) -> bool {
                        self.authenticate(password)
                    }
                }
            });
            let resets = self
                .fields
                .iter()
                .any(|f| f.ident == digest && f.secure_reset_expires.is_some());
            let reset = resets.then(|| {
                let token = format_ident!("{attribute}_reset_token");
                let find = format_ident!("find_by_{attribute}_reset_token");
                let find_or_fail = format_ident!("find_by_{attribute}_reset_token_or_fail");
                let expires_in = format_ident!("{attribute}_reset_token_expires_in");
                quote! {
                    /// A signed token that lets its holder set a new password. It expires, and a
                    /// new password ends it (Rails `password_reset_token`).
                    ///
                    /// # Errors
                    /// When no message verifier is set.
                    #[inline]
                    #vis fn #token(&self) -> #p::Result<::std::string::String> {
                        #p::ResetsPassword::reset_token(Self::#digest, self)
                    }

                    /// The record a reset token names; `None` when it is invalid, expired or the
                    /// password changed since (Rails `find_by_password_reset_token`).
                    ///
                    /// # Errors
                    /// The read failed, or no message verifier is set.
                    #[inline]
                    #vis async fn #find<E: #p::Executor>(
                        token: &str,
                        db: &E,
                    ) -> #p::Result<::core::option::Option<Self>> {
                        #p::ResetsPassword::find_by_reset_token(Self::#digest, token).on(db).await
                    }

                    /// The record a reset token names (Rails `find_by_password_reset_token!`).
                    ///
                    /// # Errors
                    /// `InvalidSignature` for an invalid, expired or superseded token, `NotFound`
                    /// when the record is gone; the read failed, or no message verifier is set.
                    #[inline]
                    #vis async fn #find_or_fail<E: #p::Executor>(
                        token: &str,
                        db: &E,
                    ) -> #p::Result<Self> {
                        #p::ResetsPassword::find_by_reset_token_or_fail(Self::#digest, token).on(db).await
                    }

                    /// How long a reset token is good for (Rails `password_reset_token_expires_in`).
                    #[must_use]
                    #[inline]
                    #vis fn #expires_in(&self) -> ::core::time::Duration {
                        ::core::time::Duration::from_secs(
                            <#module::#digest as #p::ResetsPassword>::RESET_EXPIRES_IN,
                        )
                    }
                }
            });
            quote! {
                /// Whether `password` is this record's password (Rails `authenticate`).
                #[must_use]
                #[inline]
                #vis fn #authenticate(&self, password: &str) -> bool {
                    #p::SecurePassword::authenticate(Self::#digest, self, password).is_some()
                }

                #alias

                /// The salt of the stored digest, `None` when there is none (Rails `password_salt`).
                #[must_use]
                #[inline]
                #vis fn #salt(&self) -> ::core::option::Option<::std::string::String> {
                    #p::SecurePassword::salt(Self::#digest, self)
                }

                /// The record `conditions` find, when `password` is its password (Rails
                /// `authenticate_by`). A record that does not exist takes as long to refuse as a
                /// wrong password.
                ///
                /// # Errors
                /// `Error::Configuration` for conditions every record passes (`Cond::always()`,
                /// `Cond::all_of([])`); the read failed.
                #[inline]
                #vis async fn #by<E: #p::Executor>(
                    conditions: #p::Cond<Self>,
                    password: &str,
                    db: &E,
                ) -> #p::Result<::core::option::Option<Self>> {
                    <Self as #p::Model>::query()
                        // The answer is a plain record: no default load, no strict mark.
                        .unscope_loads()
                        .authenticate_by(conditions, #p::password(Self::#digest, password))
                        .on(db)
                        .await
                }

                #reset
            }
        });
        Some(crate::terminals::in_place(
            p,
            quote! { impl #model { #(#items)* } },
        ))
    }
}
