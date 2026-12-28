//! The create shape (`NewPost`) and the params struct.

use crate::model::structure;
use crate::plain_impls::Struct;
use crate::{
    format_ident, quote, FieldInfo, FieldKind, Generate, Generator, Ident, IdentExt, RelationKind,
    Tokens,
};

impl Generator<'_> {
    /// `Model::__generated`: the columns the caller left unset get their `#[column(generate = path)]`
    /// value or secure token, then the normalizers run, before anything validates or writes.
    pub(crate) fn generated_values(&self) -> Tokens {
        let p = &self.private;
        let model = self.model;
        let generated = self.fields.iter().filter_map(|f| {
            let Some(Generate::Path(path)) = &f.generate else {
                return None;
            };
            let column = &f.column;
            Some(quote! {
                if !values.iter().any(|(__n, _)| *__n == #column) {
                    values.push((#column, #p::SqlType::to_bind(&#path())));
                }
            })
        });
        let tokens = self.fields.iter().filter_map(|f| {
            let length = f.secure_token?;
            let column = &f.column;
            // Rails' `on: :initialize` makes the token when the record is made: one it was given since stays,
            // a blank one too.
            if f.secure_initialize {
                return Some(quote! {
                    if !values.iter().any(|(__n, _)| *__n == #column) {
                        values.push((#column, #p::SqlType::to_bind(&#p::secure_token::<#length>())));
                    }
                });
            }
            Some(quote! {
                match values.iter().rposition(|(__n, _)| *__n == #column) {
                    None => values.push((#column, #p::SqlType::to_bind(&#p::secure_token::<#length>()))),
                    // A blank value counts as none (Rails `!query_attribute`).
                    Some(__i) if #p::bind_is_blank(&values[__i].1) => {
                        values[__i].1 = #p::SqlType::to_bind(&#p::secure_token::<#length>());
                    }
                    Some(_) => {}
                }
            })
        });
        // Rails' partial inserts: a `#[column(default_function)]` column holds nil until it is given a
        // value, so assigning nil is no change and the column is left out of the `INSERT` (the
        // database's function or sequence fills it, `RETURNING` reads it back).
        let nil_left_out = self.fields.iter().filter_map(|f| {
            if !(f.default_function && f.nullable && matches!(f.kind, FieldKind::Plain)) {
                return None;
            }
            let column = &f.column;
            Some(quote! {
                values.retain(|(__n, __b)| !(*__n == #column && ::core::matches!(__b, #p::Bind::Null(_))));
            })
        });
        let generated: Vec<Tokens> = generated.chain(tokens).chain(nil_left_out).collect();
        let secure_assigned = self.secure_assigned();
        let assigned = secure_assigned
            .is_some()
            .then(|| quote! { <Self as #p::Model>::__assigned(&mut values, false); });
        let normalizes = self.fields.iter().any(|f| f.normalize.is_some());
        let normalized_values =
            normalizes.then(|| quote! { #p::normalize_binds::<#model>(&mut values); });
        quote! {
            #[allow(unused_mut)]
            #[inline]
            fn __generated(
                mut values: ::std::vec::Vec<(&'static str, #p::Bind)>,
            ) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                #assigned
                #(#generated)*
                #normalized_values
                values
            }

            #secure_assigned
        }
    }

    /// `impl Valid for Post`: a stored record checks the model's rules.
    pub(crate) fn record_valid(&self) -> Option<Tokens> {
        let krate = &self.krate;
        let p = &self.private;
        let model = self.model;
        let record_check_in = if self.has_rules() {
            let ctx_enum = self.context_enum_name();
            quote! {
                let mask = context.map_or(0, #ctx_enum::__mask_of);
                #p::valid_record_in(self, mask)
            }
        } else {
            quote! { let _ = context; #krate::Record::valid_without_queries(self) }
        };
        self.has_key().then(|| {
            quote! {
                impl #p::Valid for #model {
                    type Model = #model;
                    #[inline]
                    fn check(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #krate::Record::valid_without_queries(self)
                    }
                    #[inline]
                    fn check_in(&self, context: ::core::option::Option<#p::ContextName>) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #record_check_in
                    }
                }
            }
        })
    }

    /// `NewPost`: one public field per insertable column, the plain-struct form of the create
    /// shape (`Post::create(NewPost { title, ..Default::default() }).on(&db)`). A column the insert
    /// needs is `T`; a nullable, defaulted, generated or `#[param(skip)]` one is `Option<T>`.
    pub(crate) fn new_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = &self.private;
        let (vis, model) = (self.vis, self.model);
        let name = self.named("New", "");
        let columns = self.fields.iter().filter(|f| {
            !f.key
                && !f.managed
                && !f.generated
                && !f.lock_version
                && matches!(f.kind, FieldKind::Plain)
        });
        let (mut fields, mut reads, mut binds) = (vec![], vec![], vec![]);
        let (mut idents, mut de_bounds, mut bounds) = (vec![], vec![], vec![]);
        for (field, column) in self.with_transients(columns) {
            let (ident, ty) = (&field.ident, &field.ty);
            let key = ident.unraw().to_string();
            idents.push(ident);
            if field.required() && !field.param_skip && !field.transient {
                fields.push(quote!(pub #ident: #ty,));
                reads.push(quote!(#ident: __m.req(#key)?,));
                binds.push(quote!(#p::put(&mut __v, #column, __Some(&self.#ident));));
                bounds.push(quote!(#ty: ::core::default::Default));
            } else {
                fields.push(quote!(pub #ident: ::core::option::Option<#ty>,));
                reads.push(if field.param_skip {
                    quote!(#ident: ::core::option::Option::None,)
                } else {
                    quote!(#ident: __m.opt(#key)?,)
                });
                binds.push(quote!(#p::put(&mut __v, #column, self.#ident.as_ref());));
            }
            if !field.param_skip {
                de_bounds.push(ty);
            }
        }
        // A polymorphic reference writes its kind and key columns; required when NOT NULL.
        let module = &self.module;
        let morphs = self.fields.iter().filter(|f| {
            matches!(f.kind, FieldKind::Morph(_)) && f.alias_of.is_none() && !f.readonly
        });
        for field in morphs {
            let (ident, ty) = (&field.ident, &field.ty);
            let key = ident.unraw().to_string();
            let put = quote!(#p::put_morph::<#module::#ident>);
            idents.push(ident);
            if field.nullable || field.param_skip {
                fields.push(quote!(pub #ident: ::core::option::Option<#ty>,));
                reads.push(if field.param_skip {
                    quote!(#ident: ::core::option::Option::None,)
                } else {
                    quote!(#ident: __m.opt(#key)?,)
                });
                binds.push(quote! {
                    if let ::core::option::Option::Some(__k) = &self.#ident {
                        #put(&mut __v, ::core::option::Option::Some(__k.clone()));
                    }
                });
            } else {
                fields.push(quote!(pub #ident: #ty,));
                reads.push(quote!(#ident: __m.req(#key)?,));
                binds.push(
                    quote!(#put(&mut __v, ::core::option::Option::Some(self.#ident.clone()));),
                );
                bounds.push(quote!(#ty: ::core::default::Default));
            }
            if !field.param_skip {
                de_bounds.push(ty);
            }
        }
        let de = self.de_impl(&name, &reads, &de_bounds);
        let item = structure(&name, None, &quote!(#(#fields)*));
        quote! {
            /// The columns of a new row (Rails `Post.new(title: ..)`): `Post::create(NewPost { .. }).on(&db)`,
            /// or deserialized from request params. `validate` checks the model's rules without the database.
            /// A `None` field is left out of the `INSERT`: the column's database default applies,
            /// or NULL where it has none.
            #[allow(dead_code)]
            #vis #item
            #de
            impl ::core::default::Default for #name where #(for<'__d> #bounds,)* {
                #[inline]
                fn default() -> Self {
                    #[allow(unused_imports)]
                    use ::core::default::Default as __D;
                    Self { #(#idents: __D::default(),)* }
                }
            }
            impl #name {
                #[inline]
                fn __binds(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    #[allow(unused_imports)]
                    use ::core::option::Option::Some as __Some;
                    let mut __v = ::std::vec::Vec::new();
                    #(#binds)*
                    __v
                }
                /// Whether the row passes the model's `#[validate]` rules, without writing
                /// (Rails `valid?` on a new record). Uniqueness is checked by `create`.
                #[inline]
                pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&<#model as #p::Model>::__generated(self.__binds()))
                }
            }
            impl #p::NewRow<#model> for #name {
                #[inline]
                fn __values(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    <#model as #p::Model>::__generated(self.__binds())
                }
            }
            impl #p::PartialRow<#model> for #name {
                #[inline]
                fn __partial(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    <#model as #p::Model>::__generated(self.__binds())
                }
            }
            impl #p::NewRecord<#model> for #name {
                #[inline]
                fn __given(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    self.__binds()
                }
            }
        }
    }

    /// The settable columns, then the non-decimal transients (`~name`).
    fn with_transients<'f>(
        &'f self,
        columns: impl Iterator<Item = &'f FieldInfo>,
    ) -> impl Iterator<Item = (&'f FieldInfo, String)> {
        let transients = self.transients.iter().filter(|f| f.decimal_cast.is_none());
        columns
            .map(|f| (f, f.column.clone()))
            .chain(transients.map(|f| (f, format!("~{}", f.ident.unraw()))))
    }

    /// `Deserialize` by name through `DeMap`, one call per field. Each bound is under
    /// `for<'__d>`, so it is checked where it is used and a model with a field type that cannot
    /// be deserialized still compiles.
    fn de_impl(&self, name: &Ident, reads: &[Tokens], types: &[&syn::Type]) -> Tokens {
        let p = &self.private;
        quote! {
            impl<'de> #p::serde::Deserialize<'de> for #name where #(for<'__d> #types: #p::serde::de::DeserializeOwned,)* {
                #[inline]
                fn deserialize<__D: #p::serde::Deserializer<'de>>(__d: __D) -> ::core::result::Result<Self, __D::Error> {
                    let mut __m = #p::DeMap::read(__d)?;
                    ::core::result::Result::Ok(Self { #(#reads)* })
                }
            }
        }
    }

    /// `PostChanges`: one `Option` per settable column, the plain-struct form of an update
    /// (`post.update(PostChanges { title: Some(..), ..Default::default() }).on(&db)`). `None` leaves
    /// the column alone; a nullable column is `Option<Option<T>>`, so `Some(None)` writes NULL.
    pub(crate) fn changes_struct(&self) -> Tokens {
        let p = &self.private;
        let (vis, model) = (self.vis, self.model);
        let name = self.named("", "Changes");
        let columns = self.fields.iter().filter(|f| {
            !f.key
                && !f.lock_version
                && !f.readonly
                && !f.generated
                && matches!(f.kind, FieldKind::Plain)
        });
        let (mut fields, mut reads, mut sets, mut bounds) = (vec![], vec![], vec![], vec![]);
        for (field, column) in self.with_transients(columns) {
            let (ident, ty) = (&field.ident, &field.ty);
            let key = ident.unraw().to_string();
            let null = field.nullable && !field.transient;
            let (ty_full, read, put) = if null {
                (
                    quote!(::core::option::Option<#ty>),
                    quote!(__m.given(#key)?),
                    quote!(#p::put_null),
                )
            } else {
                (quote!(#ty), quote!(__m.opt(#key)?), quote!(#p::put))
            };
            fields.push(quote!(pub #ident: ::core::option::Option<#ty_full>,));
            reads.push(if field.param_skip {
                quote!(#ident: ::core::option::Option::None,)
            } else {
                quote!(#ident: #read,)
            });
            sets.push(quote!(#put(&mut __v, #column, self.#ident.as_ref());));
            if !field.param_skip {
                bounds.push(ty);
            }
        }
        let de = self.de_impl(&name, &reads, &bounds);
        let shape = structure(&name, None, &quote!(#(#fields)*));
        let item: syn::ItemStruct = syn::parse_quote!(#vis #shape);
        let default = Struct::new(&name, &item.fields).default();
        quote! {
            /// The columns an update sets (Rails `post.update(title: ..)`): `post.update(PostChanges { .. }).on(&db)`,
            /// or deserialized from PATCH params. A `None` field is left as it is.
            #[allow(dead_code)]
            #item
            #default
            #de
            impl #p::ChangeRow<#model> for #name {
                #[inline]
                fn __sets(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut __v = ::std::vec::Vec::new();
                    #(#sets)*
                    __v
                }
            }
        }
    }

    // -- PostParams ------------------------------------------------------------

    /// `<Model>Params`: the serde shape one nested record arrives in.
    pub(crate) fn params_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = &self.private;
        let root_text = krate.to_string().replace(' ', "");
        let serde_crate = format!("{root_text}::__private::serde");
        let nested_nullable = format!("{root_text}::__private::nested_nullable");
        let nested_key = format!("{root_text}::__private::nested_key");
        let nested_flag = format!("{root_text}::__private::nested_flag");
        let vis = self.vis;
        let model = self.model;
        let name = self.named("", "Params");
        let key_ty = quote!(<#model as #p::Keyed>::Key);
        let mut fields = Vec::new();
        let mut setters = Vec::new();
        let mut values = Vec::new();
        // The `id` the params carries is the whole key, so a composite key's own `id` column
        // (`primary_key = (author_id, id)`) is that field, not a second one.
        let key_id =
            |f: &FieldInfo| f.ident == "id" && self.composite.iter().any(|k| k.ident == f.ident);
        // `#[transient]` attributes ride along in the params (Rails `attr_accessor` assigned from the
        // hash) and are handed to the record, never written.
        let mut assigns = Vec::new();
        for (field, transient) in self
            .fields
            .iter()
            .filter(|f| {
                !f.key
                    && !key_id(f)
                    && !f.managed
                    && !f.generated
                    && !f.lock_version
                    && matches!(f.kind, FieldKind::Plain)
            })
            .map(|f| (f, false))
            .chain(self.transients.iter().map(|f| (f, true)))
        {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            if field.nullable {
                fields.push(quote! {
                    #[serde(default, deserialize_with = #nested_nullable)]
                    pub #ident: ::core::option::Option<::core::option::Option<#ty>>,
                });
                setters.push(quote! {
                    #[must_use]
                    #[inline]
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(::core::option::Option::Some(value.into()));
                        self
                    }
                });
                if transient {
                    assigns.push(assign_some(ident));
                } else {
                    values.push(quote! {
                        match &self.#ident {
                            ::core::option::Option::Some(::core::option::Option::Some(v)) => {
                                out.push((#column, #p::SqlType::to_bind(v)));
                            }
                            ::core::option::Option::Some(::core::option::Option::None) => {
                                out.push((#column, #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)));
                            }
                            ::core::option::Option::None => {}
                        }
                    });
                }
            } else {
                fields.push(quote! {
                    #[serde(default)]
                    pub #ident: ::core::option::Option<#ty>,
                });
                setters.push(quote! {
                    #[must_use]
                    #[inline]
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(value.into());
                        self
                    }
                });
                if transient {
                    assigns.push(assign_some(ident));
                } else {
                    values.push(quote! {
                        if let ::core::option::Option::Some(v) = &self.#ident {
                            out.push((#column, #p::SqlType::to_bind(v)));
                        }
                    });
                }
            }
        }
        // The record's own nested relations: `<relation>_attributes`, saved right after the record
        // (`accepts_nested_attributes_for` inside `accepts_nested_attributes_for`).
        let mut child_fields = Vec::new();
        let mut child_setters = Vec::new();
        let mut child_saves = Vec::new();
        let mut child_checks = Vec::new();
        for relation in self.relations.iter().filter(|r| {
            r.nested.is_some() && matches!(r.kind, RelationKind::HasMany | RelationKind::HasOne)
        }) {
            let rel = &relation.name;
            let target = &relation.target;
            let field = format_ident!("{}_attributes", rel);
            let many = quote!(#p::NestedMany<<#target as #p::NestedModel>::Params>);
            let key = format!("{}_attributes", rel.unraw());
            child_fields.push(quote! {
                #[serde(default, rename = #key)]
                pub #field: ::core::option::Option<#many>,
            });
            child_setters.push(quote! {
                /// Nested attributes of this relation, inside this record's attributes.
                #[must_use]
                #[inline]
                pub fn #field(mut self, entries: impl ::core::convert::Into<#many>) -> Self {
                    self.#field = ::core::option::Option::Some(entries.into());
                    self
                }
            });
            child_checks.push(quote! {
                if let ::core::option::Option::Some(entries) = &params.#field {
                    #p::__validate_entries(<#model>::#rel, &entries.0, errors);
                }
            });
            child_saves.push(quote! {
                if let ::core::option::Option::Some(entries) = &params.#field {
                    #p::Graph::of(saved)
                        .nested(<#model>::#rel, entries.clone())
                        .__save_in(db)
                        .await?;
                }
            });
        }
        let children_fn = if child_saves.is_empty() {
            quote! {}
        } else {
            quote! {
                #[inline]
                fn __validate_children(
                    params: &Self::Params,
                    errors: &mut #p::ValidationErrors,
                ) {
                    #(#child_checks)*
                }

                #[inline]
                fn __children<E: #p::Executor>(
                    params: &Self::Params,
                    saved: &Self,
                    db: &E,
                ) -> impl ::core::future::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#child_saves)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        };
        let shape = structure(
            &name,
            None,
            &quote! {
            #[serde(default, deserialize_with = #nested_key)]
            pub id: ::core::option::Option<#key_ty>,
            #[serde(default, rename = "_destroy", deserialize_with = #nested_flag)]
            pub destroy: ::core::option::Option<bool>,
            #(#fields)*
            #(#child_fields)*
            },
        );
        let item: syn::ItemStruct = syn::parse_quote! {
            /// One nested record as it arrives from a form or JSON: its `id` (an existing
            /// record), `_destroy`, and the columns to set. Unknown keys are an error.
            #[derive(#p::serde::Deserialize)]
            #[serde(crate = #serde_crate, deny_unknown_fields)]
            #vis #shape
        };
        let plain = Struct::new(&name, &item.fields);
        let (clone, debug) = (plain.clone(), plain.debug(p, model, &quote!()));
        let (default, partial_eq) = (plain.default(), plain.partial_eq());
        quote! {
            #item
            #clone
            #debug
            #default
            #partial_eq

            impl #name {
                /// An empty record: `new()` adds a record, `.id(..)` names an existing one.
                #[must_use]
                #[inline]
                pub fn new() -> Self {
                    ::core::default::Default::default()
                }

                /// The existing record these attributes are for.
                #[must_use]
                #[inline]
                pub fn id(mut self, id: impl ::core::convert::Into<#key_ty>) -> Self {
                    self.id = ::core::option::Option::Some(id.into());
                    self
                }

                /// Mark the record for destruction (`_destroy`).
                #[must_use]
                #[inline]
                pub fn destroy(mut self) -> Self {
                    self.destroy = ::core::option::Option::Some(true);
                    self
                }

                #(#setters)*
                #(#child_setters)*
            }

            impl #p::NestedParams for #name {
                #[inline]
                fn __id(&self) -> ::core::option::Option<#p::Bind> {
                    self.id.as_ref().map(#p::SqlType::to_bind)
                }

                #[inline]
                fn __destroy(&self) -> bool {
                    self.destroy.unwrap_or(false)
                }

                #[inline]
                fn __empty(&self) -> bool {
                    *self == ::core::default::Default::default()
                }

                #[inline]
                fn __values(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut out = ::std::vec::Vec::new();
                    #(#values)*
                    out
                }
            }

            impl #p::NestedModel for #model {
                type Params = #name;
                #children_fn

                #[inline]
                fn __assign_transients(params: &Self::Params, record: &mut Self) {
                    let _ = (&params, &record);
                    #(#assigns)*
                }
            }
        }
    }

    // -- PostChanges -----------------------------------------------------------
}

/// `if let Some(v) = &params.<field> { record.<field> = v.clone(); }`
fn assign_some(ident: &syn::Ident) -> Tokens {
    quote! {
        if let ::core::option::Option::Some(v) = &params.#ident {
            record.#ident = v.clone();
        }
    }
}
