//! `Generator::module`: the model's module (`mod post`) of column markers, and the markers of polymorphic fields.

use crate::*;

impl<'a> Generator<'a> {
    pub(crate) fn module(&self) -> Result<Tokens> {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let mut items = Vec::new();
        let mut decoys = Vec::new();
        let mut col_aliases = Vec::new();
        let null_of = |nullable: bool| {
            if nullable {
                quote!(#p::Nullable)
            } else {
                quote!(#p::NotNull)
            }
        };

        for field in self.transients {
            let ident = &field.ident;
            col_aliases.push(quote! { pub type #ident = super::#ident; });
            let ty = &field.ty;
            let column = format!("~{}", field.ident.unraw());
            let null = null_of(field.nullable);
            decoys.push(quote! { pub enum #ident {} });
            items.push(quote! {
                #[derive(Clone, Copy, Debug)]
                pub struct #ident;
                impl #p::Column for #ident {
                    type Model = #model;
                    type Type = #ty;
                    type Null = #null;
                    const NAME: &'static str = #column;
                }
            });
        }
        for field in self.fields {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            if !field.spike_plain() {
                decoys.push(quote! { pub enum #ident {} });
                col_aliases.push(quote! { pub type #ident = super::#ident; });
            }
            match &field.kind {
                FieldKind::Plain if field.spike_plain() => {
                    let index = self
                        .fields
                        .iter()
                        .filter(|f| f.spike_plain())
                        .position(|f| std::ptr::eq(f, field))
                        .unwrap_or(0);
                    let (group, slot) = (index / 32, index % 32);
                    col_aliases.push(quote! {
                        pub type #ident = #p::Col<#model, super::#ident, #group, #slot>;
                    });
                    items.push(quote! {
                        pub enum #ident {}
                        #[allow(non_upper_case_globals)]
                        pub const #ident: #p::Col<#model, #ident, #group, #slot> = #p::Col::new();
                    });
                }
                FieldKind::Plain => {
                    let null = null_of(field.nullable);
                    // A `#[column(decimal(p, s))]` column casts what a projection reads to its scale.
                    let post_read = field.decimal_pq.map(|(precision, scale)| {
                        quote! {
                            fn post(value: Self::Type) -> Self::Type {
                                #krate::types::cast_decimal::<#precision, #scale>(value)
                            }
                        }
                    });
                    items.push(quote! {
                        #[derive(Clone, Copy, Debug)]
                        pub struct #ident;
                        impl #p::Column for #ident {
                            type Model = #model;
                            type Type = #ty;
                            type Null = #null;
                            const NAME: &'static str = #column;
                            #post_read
                        }
                    });
                    {
                        let operand = format_ident!("__{}_operand", ident.unraw());
                        let message = format!(
                            "column `{}::{}` is `{}`; it cannot be compared with `{{Self}}`",
                            module,
                            ident.unraw(),
                            type_text(ty),
                        );
                        let label =
                            format!("expected `{}` or an expression of that type", type_text(ty));
                        let ordered = format_ident!("__{}_ordered", ident.unraw());
                        let methods = [
                            ("eq", "Eq", "=", true),
                            ("ne", "Ne", "<>", true),
                            ("gt", "Gt", ">", true),
                            ("ge", "Ge", ">=", true),
                            ("lt", "Lt", "<", true),
                            ("le", "Le", "<=", true),
                        ]
                        .map(|(name, op, sign, order)| {
                            let method = format_ident!("{}", name);
                            let op = format_ident!("{}", op);
                            let doc = format!("`self {sign} v`; see `Compare::{name}`.");
                            if field.normalize.is_some() {
                                // `#[column(normalize = ..)]`: `eq` / `ne` are generated with the
                                // normalizer (`normalize_cmp`).
                                quote! {}
                            } else if order {
                                quote! {
                                    #[doc = #doc]
                                    #[allow(clippy::should_implement_trait)]
                                    pub fn #method<V, O, W>(self, __rhs: V) -> #p::Cond<O>
                                    where
                                        V: #ordered<O, W>,
                                    {
                                        __rhs.__cond(#p::Cmp::#op)
                                    }
                                }
                            } else {
                                quote! {
                                    #[doc = #doc]
                                    #[allow(clippy::should_implement_trait)]
                                    pub fn #method<V, O>(self, __rhs: V) -> #p::Cond<O>
                                    where
                                        V: #operand<O>,
                                    {
                                        __rhs.__cond(#p::Cmp::#op)
                                    }
                                }
                            }
                        });
                        items.push(quote! {
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #operand<O>: ::core::marker::Sized {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<O>;
                            }
                            #[diagnostic::do_not_recommend]
                            impl<V: #p::Operand<#ident, #ty>> #operand<V::Out> for V {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<V::Out> {
                                    #p::compare(#ident, __op, self)
                                }
                            }
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #ordered<O, W>: ::core::marker::Sized {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<O>;
                            }
                            #[diagnostic::do_not_recommend]
                            impl<V: #p::Comparand<#ident, W>, W> #ordered<V::Out, W> for V {
                                fn __cond(self, __op: #p::Cmp) -> #p::Cond<V::Out> {
                                    #p::compare_ordered(#ident, __op, self)
                                }
                            }
                            impl #ident {
                                #(#methods)*
                            }
                        });
                    }
                    if is_numeric(ty) {
                        for (op_trait, method, op) in [
                            (quote!(Add), quote!(add), quote!(Add)),
                            (quote!(Sub), quote!(sub), quote!(Sub)),
                            (quote!(Mul), quote!(mul), quote!(Mul)),
                            (quote!(Div), quote!(div), quote!(Div)),
                            (quote!(Rem), quote!(rem), quote!(Mod)),
                        ] {
                            items.push(quote! {
                                impl<R: #p::ArithRhs<#ident>> ::core::ops::#op_trait<R> for #ident {
                                    type Output = #p::Expr<
                                        R::Out,
                                        R::Ty,
                                        <#null as #p::Nullability>::Or<R::Null>,
                                    >;
                                    fn #method(self, __rhs: R) -> Self::Output {
                                        #p::arithmetic(self, #p::Arith::#op, __rhs)
                                    }
                                }
                            });
                        }
                    }
                    if field.required() {
                        let marker = format_ident!("__{}_is_set", ident.unraw());
                        let message = format!(
                            "cannot create `{model_name}`: required column `{module}::{}` (`{}`) is not set",
                            ident.unraw(),
                            type_text(ty),
                        );
                        let label = format!("call `.{}(..)` before `.create(..)`", ident.unraw());
                        items.push(quote! {
                            #[doc(hidden)]
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            pub trait #marker {}
                            impl #marker for #p::Set {}
                        });
                    }
                }
                FieldKind::Morph(morph) => {
                    items.push(self.morph_marker(field, morph));
                    // A polymorphic `belongs_to` declares no `inverse_of` (Rails' own
                    // `has_inverse?` is false for it): the marker answers the reflection.
                    items.push(quote! {
                        impl #p::Reflected for #ident {
                            fn __has_inverse(&self) -> bool {
                                false
                            }
                            fn __inverse_of(&self) -> Option<#p::RelationInfo> {
                                None
                            }
                            fn __klass(&self) -> #p::Result<&'static str> {
                                Err(#p::Error::Configuration(
                                    "Polymorphic associations do not support computing the class.".into(),
                                ))
                            }
                        }
                    });
                    let marker = format_ident!("__{}_is_set", ident.unraw());
                    let message = format!(
                        "cannot create `{model_name}`: required column `{module}::{}` (`{}`) is not set",
                        ident.unraw(),
                        type_text(ty),
                    );
                    let label = format!("call `.{}(..)` before `.create(..)`", ident.unraw());
                    items.push(quote! {
                        #[doc(hidden)]
                        #[diagnostic::on_unimplemented(message = #message, label = #label)]
                        pub trait #marker {}
                        impl #marker for #p::Set {}
                    });
                    items.push(self.has_trait(
                        ident,
                        &quote!(#ident),
                        &quote!(T: #p::LoadSet<#model>),
                        &quote!(),
                        &quote!(#p::One),
                        &{
                            let record = &morph.record_enum;
                            if field.nullable {
                                // An optional reference loads as `Option<Record>`: NULL, or a
                                // target that is gone, is `None` (D207).
                                quote!(::core::option::Option<#record>)
                            } else {
                                quote!(#record)
                            }
                        },
                    ));
                    {
                        // `.with(field.under::<Target, _>(..))` (D449): the same accessor over
                        // the loaded value that carries what was loaded below the targets.
                        let has = format_ident!("__has_{}", ident.unraw());
                        let record = &morph.record_enum;
                        let value = if field.nullable {
                            quote!(::core::option::Option<#record>)
                        } else {
                            quote!(#record)
                        };
                        items.push(quote! {
                            impl<N, T> #has<#p::Here> for (#p::MorphWith<#ident, N>, T)
                            where
                                N: #p::UnderSet<#value>,
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #p::MorphLoaded<#value, <N as #p::UnderSet<#value>>::Values>;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }

                            impl<N> __ser_head for #p::MorphWith<#ident, N>
                            where
                                N: #p::UnderSet<#value>,
                            {
                                fn __ser<S: #p::serde::ser::SerializeMap>(
                                    _value: &<Self as #p::Load<#model>>::Value,
                                    _map: &mut S,
                                ) -> ::core::result::Result<(), S::Error> {
                                    ::core::result::Result::Ok(())
                                }
                            }
                        });
                    }
                    {
                        // The inverse of an `as =` relation (D1913): the reference seeded from the owner reads
                        // through the same accessor as a loaded one.
                        let has = format_ident!("__has_{}", ident.unraw());
                        let record = &morph.record_enum;
                        let value = if field.nullable {
                            quote!(::core::option::Option<#record>)
                        } else {
                            quote!(#record)
                        };
                        items.push(quote! {
                            impl<__S, T> #has<#p::Here> for (#p::SeededMorph<#ident, __S>, T)
                            where
                                __S: #p::Model,
                                #ident: #p::MorphSeed<__S, Target = #model, Record = #value>,
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #value;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }

                            impl<__S> __ser_head for #p::SeededMorph<#ident, __S>
                            where
                                __S: #p::Model,
                                #ident: #p::MorphSeed<__S, Target = #model>,
                            {
                                fn __ser<S2: #p::serde::ser::SerializeMap>(
                                    _value: &<Self as #p::Load<#model>>::Value,
                                    _map: &mut S2,
                                ) -> ::core::result::Result<(), S2::Error> {
                                    ::core::result::Result::Ok(())
                                }
                            }
                        });
                    }
                    if !field.nullable {
                        let has = format_ident!("__has_{}", ident.unraw());
                        let optional_ident = format_ident!("{}_optional", ident.unraw());
                        let seeded_ident = format_ident!("{}_seeded", ident.unraw());
                        let record = &morph.record_enum;
                        items.push(quote! {
                            impl<T> #has<#p::Here> for (#seeded_ident, T)
                            where
                                T: #p::LoadSet<#model>,
                            {
                                type Item = #record;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }
                        });
                        items.push(quote! {
                            impl<T> #has<#p::Here> for (#optional_ident, T)
                            where
                                T: #p::LoadSet<#model>,
                            {
                                type Item = ::core::option::Option<#record>;
                                fn __get(
                                    __values: &<Self as #p::LoadSet<#model>>::Values,
                                ) -> &<#p::One as #p::Cardinality>::Wrap<Self::Item> {
                                    &__values.0
                                }
                            }
                        });
                    }
                }
            }
        }

        let mut checks: Vec<Tokens> = Vec::new();
        let decoys_before = decoys.len();
        self.relation_markers(&mut items, &mut decoys, &mut checks)?;
        for d in decoys.iter().skip(decoys_before) {
            let name: syn::Ident = syn::parse2(
                d.clone()
                    .into_iter()
                    .nth(2)
                    .map(|t| t.into())
                    .unwrap_or_default(),
            )
            .expect("relation marker name");
            col_aliases.push(quote! { pub type #name = super::#name; });
        }

        Ok(quote! {
            #[allow(non_camel_case_types, non_snake_case, dead_code)]
            #vis mod #module {
                use super::*;

                /// The row type of a query with the relations `R` loaded, in the order of
                /// the `includes` calls: `With<(author, comments)>`.
                pub type With<R> = #p::With<#model, R>;

                /// The columns `set_some` may write: the ones the typed setters write (not the
                /// key, not a lock version).
                #[doc(hidden)]
                #[diagnostic::on_unimplemented(
                    message = "`set_some` cannot write this column",
                    label = "the key and the lock version have no setter"
                )]
                pub trait __settable {}

                /// The columns `will_change` may mark: the settable ones and the `#[transient]`
                /// attributes (Rails `attribute_will_change!` of a virtual attribute).
                #[doc(hidden)]
                pub trait __willable {}

                /// A `#[transient]` attribute: `FORCED` is the name a new record's draft files its
                /// `will_change` under (`~~name`).
                #[doc(hidden)]
                pub trait __virtual {
                    const FORCED: &'static str;
                }

                /// One loaded thing as a field of the serialized record (a relation by its
                /// name); a value an `inverse_of` seeded is not written.
                #[doc(hidden)]
                pub trait __ser_head: #p::Load<#model> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        value: &<Self as #p::Load<#model>>::Value,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error>;
                }

                impl<I: #p::Relation<Source = #model>> __ser_head for #p::Seeded<I> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl __ser_head for #p::StrictMark {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl __ser_head for #p::LooseMark {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                /// Every loaded thing of a load list, as fields.
                #[doc(hidden)]
                pub trait __ser_set: #p::LoadSet<#model> {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        values: &<Self as #p::LoadSet<#model>>::Values,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error>;
                }

                impl __ser_set for () {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _values: &(),
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }

                impl<H: __ser_head, T: __ser_set> __ser_set for (H, T) {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        values: &<Self as #p::LoadSet<#model>>::Values,
                        map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        <H as __ser_head>::__ser(&values.0, map)?;
                        <T as __ser_set>::__ser(&values.1, map)
                    }
                }

                // Same-named types elsewhere make the compiler print `post::title`
                // rather than a bare `title` in diagnostics.
                #[doc(hidden)]
                pub mod __names {
                    #(#decoys)*
                }

                // The column types under the column's own name, for the code the macro writes.
                #[doc(hidden)]
                pub mod __col {
                    use super::*;
                    #(#col_aliases)*
                }

                #(#items)*

                // `through` and `source` must lead where the declaration says.
                #[allow(dead_code)]
                fn __check_relations() {
                    #(#checks)*
                }
            }
        })
    }

    /// The marker of a polymorphic reference: conditions and the loader.
    pub(crate) fn morph_marker(&self, field: &FieldInfo, morph: &MorphInfo) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        let ident = &field.ident;
        let (type_column, id_column) = morph.columns(&field.column);
        let id_columns = morph.key_columns(&field.column);
        let key_enum = &morph.key_enum;
        let record_enum = &morph.record_enum;
        let target_trait = format_ident!("__{}_target", ident.unraw());

        let id_arity = id_columns.len();
        let arity_message = format!(
            "`{}`: `id = (..)` names {id_arity} columns, but a target has a different number of key columns",
            field.ident
        );
        let arity_checks = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            quote! {
                const _: () = ::core::assert!(
                    <#ty as #p::Keyed>::KEY_COLUMNS.len() == #id_arity,
                    #arity_message
                );
            }
        });
        let target_impls = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            let stored = &target.stored;
            quote! {
                impl #target_trait for #ty {
                    const STORED: &'static str = #stored;
                }
            }
        });
        let seed_value_nullable = field.nullable;
        let morph_to_impls = morph.targets.iter().map(|target| {
            let ty = &target.ty;
            let variant = &target.variant;
            let value = if seed_value_nullable {
                quote!(::core::option::Option<#record_enum>)
            } else {
                quote!(#record_enum)
            };
            let seeded = if seed_value_nullable {
                quote!(::core::option::Option::Some(#record_enum::#variant(::core::clone::Clone::clone(__owner))))
            } else {
                quote!(#record_enum::#variant(::core::clone::Clone::clone(__owner)))
            };
            quote! {
                impl #p::MorphTo<#ty> for #ident {
                    const STORED: &'static str = <#ty as #target_trait>::STORED;
                }
                impl #p::MorphSeed<#ty> for #ident {
                    type Target = #model;
                    type Record = #value;
                    fn seed(__owner: &#ty) -> #value {
                        #seeded
                    }
                }
            }
        });
        let eq_arms = morph
            .targets
            .iter()
            .map(|target| {
                let variant = &target.variant;
                let stored = &target.stored;
                let bind = morph.bind_of(&p, &quote!(__id));
                quote! { #key_enum::#variant(__id) => (#stored, #bind) }
            })
            .collect::<Vec<_>>();
        let key_lists: Vec<Ident> = (0..morph.targets.len())
            .map(|i| format_ident!("__keys_{}", i))
            .collect();
        let maps: Vec<Ident> = (0..morph.targets.len())
            .map(|i| format_ident!("__rows_{}", i))
            .collect();
        let declare: Vec<Tokens> = morph
            .targets
            .iter()
            .zip(&key_lists)
            .map(|(target, list)| {
                let key_ty = morph.variant_ty(&p, target);
                quote! {
                    let mut #list: ::std::vec::Vec<#key_ty> = ::std::vec::Vec::new();
                }
            })
            .collect();
        let collect: Vec<Tokens> = morph.targets.iter().zip(&key_lists).map(|(target, list)| {
            let variant = &target.variant;
            quote! { #key_enum::#variant(__id) => #list.push(::core::clone::Clone::clone(__id)) }
        }).collect();
        let fetch: Vec<Tokens> = morph
            .targets
            .iter()
            .zip(key_lists.iter().zip(&maps))
            .map(|(target, (list, map))| {
                let ty = &target.ty;
                if let Some(column) = &target.primary_key {
                    let column_name = column.unraw().to_string();
                    // The reference holds the column's text, so the column is a `String`; the
                    // target's field type is invisible here, so a local trait says so by name.
                    let message = format!(
                        "`morph_to(.., primary_key = {column_name})`: column `{column_name}` is `{{Self}}`, \
                         but a reference holds the column's text, so it must be a `String`"
                    );
                    let label = format!("`{column_name}` is not a `String` column");
                    let column_span = column.span();
                    let read = quote_spanned! { column_span =>
                        <_ as __TextColumn>::text(&__row.#column)
                    };
                    return quote! {
                        let #map = #p::load_by_column::<#ty, E>(
                            <#ty as #p::Model>::TABLE,
                            #column_name,
                            |__row: &#ty| -> ::std::string::String {
                                #[diagnostic::on_unimplemented(message = #message, label = #label)]
                                trait __TextColumn {
                                    fn text(&self) -> ::std::string::String;
                                }
                                impl __TextColumn for ::std::string::String {
                                    fn text(&self) -> ::std::string::String {
                                        ::std::string::String::clone(self)
                                    }
                                }
                                #read
                            },
                            #list,
                            __db,
                        ).await?;
                    };
                }
                if let Some(scope) = &morph.scope {
                    return quote! {
                        let #map = #p::load_by_keys_scoped::<#ty, E>(
                            #list,
                            { let __s: fn(#p::Query<#ty>) -> #p::Query<#ty> = #scope; __s },
                            __db,
                        ).await?;
                    };
                }
                quote! {
                    let #map = match #p::database_of::<#ty, E>(__db) {
                        ::core::option::Option::Some(__routed) => {
                            #p::load_by_keys::<#ty, #p::Db>(#list, &__routed).await?
                        }
                        ::core::option::Option::None => #p::load_by_keys::<#ty, E>(#list, __db).await?,
                    };
                }
            })
            .collect();
        let attach = morph.targets.iter().zip(&maps).map(|(target, map)| {
            let variant = &target.variant;
            let ty = &target.ty;
            quote! {
                #key_enum::#variant(__id) => match #map.get(__id) {
                    ::core::option::Option::Some(__row) => {
                        #record_enum::#variant(::core::clone::Clone::clone(__row))
                    }
                    ::core::option::Option::None => {
                        return ::core::result::Result::Err(#p::Error::not_found(<#ty as #p::Model>::NAME));
                    }
                }
            }
        }).collect::<Vec<_>>();

        // One `MorphTarget` / `MorphVariant` per target model (D449); a model listed twice
        // answers once.
        let mut under_seen: ::std::vec::Vec<String> = ::std::vec::Vec::new();
        let mut under_items: ::std::vec::Vec<Tokens> = ::std::vec::Vec::new();
        for target in &morph.targets {
            let ty = &target.ty;
            let variant = &target.variant;
            let text = quote!(#ty).to_string();
            if under_seen.contains(&text) {
                continue;
            }
            under_seen.push(text);
            under_items.push(quote! {
                impl #p::MorphTarget<#ty> for #ident {}

                impl #p::MorphVariant<#ty> for #record_enum {
                    fn variant(&self) -> ::core::option::Option<&#ty> {
                        match self {
                            Self::#variant(__row) => ::core::option::Option::Some(__row),
                            #[allow(unreachable_patterns)]
                            _ => ::core::option::Option::None,
                        }
                    }
                }
            });
        }

        let optional_ident = format_ident!("{}_optional", ident.unraw());
        let attach_optional = morph
            .targets
            .iter()
            .zip(&maps)
            .map(|(target, map)| {
                let variant = &target.variant;
                quote! {
                    #key_enum::#variant(__id) => #map
                        .get(__id)
                        .map(|__row| #record_enum::#variant(::core::clone::Clone::clone(__row)))
                }
            })
            .collect::<Vec<_>>();

        let nullable = field.nullable;
        let value_ty = if nullable {
            quote!(::core::option::Option<#record_enum>)
        } else {
            quote!(#record_enum)
        };
        let collect_parent = if nullable {
            quote! {
                if let ::core::option::Option::Some(__morph) = &__parent.#ident {
                    match __morph { #(#collect,)* }
                }
            }
        } else {
            quote! { match &__parent.#ident { #(#collect,)* } }
        };
        let attach_parent = if nullable {
            quote! {
                match &__parent.#ident {
                    ::core::option::Option::Some(__morph) => match __morph { #(#attach_optional,)* },
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            }
        } else {
            quote! { match &__parent.#ident { #(#attach,)* } }
        };
        // The conditions on a NULL reference exist for an optional field only.
        let null_conds = nullable.then(|| {
            quote! {
                impl #p::OptionalMorph for #ident {}

                impl #ident {
                    /// Rows with no reference: kind and key are both NULL (Rails
                    /// `where(field: nil)`).
                    pub fn none(self) -> #p::Cond<#model> {
                        #p::morph_none::<Self>()
                    }

                    /// Rows that refer to a record: kind and key are both set.
                    pub fn some(self) -> #p::Cond<#model> {
                        #p::morph_some::<Self>()
                    }
                }
            }
        });
        let any_of = if nullable {
            quote! {
                /// Rows that refer to any of these records, or to none for a `None` (Rails
                /// `where(field: [a, nil])`).
                pub fn any_of<__I, __W, __V>(self, __values: __I) -> #p::Cond<#model>
                where
                    __I: ::core::iter::IntoIterator<Item = __V>,
                    __V: #p::MorphAssign<#key_enum, __W>,
                {
                    let __refs = __values
                        .into_iter()
                        .map(|__value| {
                            #p::MorphAssign::<#key_enum, __W>::into_morph(__value).map(|__key| match __key {
                                #(#eq_arms,)*
                            })
                        })
                        .collect();
                    #p::morph_any_opt::<Self>(__refs)
                }
            }
        } else {
            quote! {
                /// Rows that refer to any of these records (Rails `where(field: [a, b])`).
                pub fn any_of<__I>(self, __values: __I) -> #p::Cond<#model>
                where
                    __I: ::core::iter::IntoIterator,
                    __I::Item: ::core::convert::Into<#key_enum>,
                {
                    let __refs = __values
                        .into_iter()
                        .map(|__value| match ::core::convert::Into::<#key_enum>::into(__value) {
                            #(#eq_arms,)*
                        })
                        .collect();
                    #p::morph_any::<Self>(__refs)
                }
            }
        };
        let seeded_ident = format_ident!("{}_seeded", ident.unraw());
        let optional_items = if nullable {
            quote!()
        } else {
            quote! {
            /// The reference answered from a record in hand (Rails `inverse_of` on a polymorphic
            /// `has_many as:`): `Query::with_seeded(Comment::subject.seeded(record))` hands every
            /// row that record as its reference, with no statement (D1838).
            #[derive(Clone, Debug)]
            pub struct #seeded_ident(#record_enum);

            impl #ident {
                /// The reference of every row of a `related` read is `record`.
                #[must_use]
                pub const fn seeded(self, __record: #record_enum) -> #seeded_ident {
                    #seeded_ident(__record)
                }
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #seeded_ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #seeded_ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }

            impl #p::Load<#model> for #seeded_ident {
                type Value = #record_enum;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#record_enum>>> + ::core::marker::Send
                {
                    let __value = self.0.clone();
                    let __count = __parents.len();
                    async move { ::core::result::Result::Ok(::std::vec![__value; __count]) }
                }
            }

            /// The preload of the same reference that tolerates a target that is gone:
            /// the accessor answers `None` for it (D170).
            #[derive(Clone, Copy, Debug)]
            pub struct #optional_ident;

            impl #ident {
                /// Preload the reference, a missing target being `None` instead of
                /// `Error::NotFound`.
                #[must_use]
                pub const fn optional(self) -> #optional_ident {
                    #optional_ident
                }
            }

            impl #p::Preload<#model> for #optional_ident {
                type Spec = #optional_ident;
                fn into_load(self) -> #optional_ident {
                    self
                }
            }

            impl #p::EagerStep for #optional_ident {
                type Step<S: #p::ScopeOf> = S;
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #optional_ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #optional_ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }


            impl #p::Load<#model> for #optional_ident {
                type Value = ::core::option::Option<#record_enum>;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<::core::option::Option<#record_enum>>>> + ::core::marker::Send
                {
                    async move {
                        #(#declare)*
                        for __parent in __parents {
                            match &__parent.#ident {
                                #(#collect,)*
                            }
                        }
                        #(#fetch)*
                        let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                        for __parent in __parents {
                            __out.push(match &__parent.#ident {
                                #(#attach_optional,)*
                            });
                        }
                        ::core::result::Result::Ok(__out)
                    }
                }
            }


            }
        };

        let nested_items = {
            let n = morph.targets.len();
            let nested = format_ident!("{}Nested", key_enum);
            let loaded = format_ident!("{}Loaded", key_enum);
            let gens: Vec<Ident> = (0..n).map(|i| format_ident!("N{}", i)).collect();
            let tys: Vec<&Type> = morph.targets.iter().map(|t| &t.ty).collect();
            let variants: Vec<&Ident> = morph.targets.iter().map(|t| &t.variant).collect();
            let bounds: Vec<Tokens> = gens
                .iter()
                .zip(&tys)
                .map(|(g, ty)| quote!(#g: #p::LoadSet<#ty>))
                .collect();
            let outputs: Vec<Tokens> = gens
                .iter()
                .zip(&tys)
                .map(|(g, ty)| quote!(<#g as #p::LoadSet<#ty>>::Output))
                .collect();
            let loaded_variants = variants
                .iter()
                .zip(&outputs)
                .map(|(v, out)| quote!(#v(#out)));
            let units: Vec<Tokens> = (0..n).map(|_| quote!(())).collect();
            let unit_values: Vec<Tokens> = (0..n).map(|_| quote!(())).collect();
            let builders = (0..n).map(|i| {
                let ty = tys[i];
                let method = format_ident!(
                    "on_{}",
                    snake_case(&morph.targets[i].variant.to_string())
                );
                let ret_gens: Vec<Tokens> = (0..n)
                    .map(|j| {
                        let g = &gens[j];
                        if j == i {
                            quote!((<__P as #p::Preload<#ty>>::Spec, #g))
                        } else {
                            quote!(#g)
                        }
                    })
                    .collect();
                let fields: Vec<Tokens> = (0..n)
                    .map(|j| {
                        let idx = syn::Index::from(j);
                        if j == i {
                            quote!((#p::Preload::<#ty>::into_load(__spec), self.#idx))
                        } else {
                            quote!(self.#idx)
                        }
                    })
                    .collect();
                quote! {
                    /// Also load a relation of the rows that are this target (Rails
                    /// `preload(field: [{ rel: :nested }, ..])`).
                    #[must_use]
                    pub fn #method<__P: #p::Preload<#ty>>(self, __spec: __P) -> #nested<#(#ret_gens),*> {
                        #nested(#(#fields),*)
                    }
                }
            }).collect::<Vec<_>>();
            let marker_builders = (0..n).map(|i| {
                let ty = tys[i];
                let method = format_ident!(
                    "on_{}",
                    snake_case(&morph.targets[i].variant.to_string())
                );
                let ret_gens: Vec<Tokens> = (0..n)
                    .map(|j| {
                        if j == i {
                            quote!((<__P as #p::Preload<#ty>>::Spec, ()))
                        } else {
                            quote!(())
                        }
                    })
                    .collect();
                quote! {
                    /// Preload the reference and, under the rows that are this target, a
                    /// relation of theirs (Rails `preload(field: [{ rel: :nested }])`).
                    #[must_use]
                    pub fn #method<__P: #p::Preload<#ty>>(self, __spec: __P) -> #nested<#(#ret_gens),*> {
                        #nested::<#(#units),*>(#(#unit_values),*).#method(__spec)
                    }
                }
            }).collect::<Vec<_>>();
            let done_decls: Vec<Tokens> = (0..n).map(|i| {
                let ty = tys[i];
                let g = &gens[i];
                let map = &maps[i];
                let idx = syn::Index::from(i);
                let done = format_ident!("__done_{}", i);
                quote! {
                    let mut __ids = ::std::vec::Vec::new();
                    let mut __rows: ::std::vec::Vec<#ty> = ::std::vec::Vec::new();
                    for (__k, __v) in #map.iter() {
                        __ids.push(::core::clone::Clone::clone(__k));
                        __rows.push(::core::clone::Clone::clone(__v));
                    }
                    let __vals = <#g as #p::LoadSet<#ty>>::load(&self.#idx, &__rows, __db).await?;
                    let #done: ::std::collections::HashMap<_, _> = __ids
                        .into_iter()
                        .zip(__rows.into_iter().zip(__vals))
                        .map(|(__k, (__r, __v))| (__k, <#g as #p::LoadSet<#ty>>::wrap(__r, __v)))
                        .collect();
                }
            }).collect();
            let nested_attach = morph.targets.iter().enumerate().map(|(i, target)| {
                let variant = &target.variant;
                let done = format_ident!("__done_{}", i);
                let ty = &target.ty;
                (
                    quote! {
                        #key_enum::#variant(__id) => match #done.get(__id) {
                            ::core::option::Option::Some(__row) => {
                                #loaded::#variant(::core::clone::Clone::clone(__row))
                            }
                            ::core::option::Option::None => {
                                return ::core::result::Result::Err(#p::Error::not_found(<#ty as #p::Model>::NAME));
                            }
                        }
                    },
                    quote! {
                        #key_enum::#variant(__id) => #done
                            .get(__id)
                            .map(|__row| #loaded::#variant(::core::clone::Clone::clone(__row)))
                    },
                )
            }).collect::<Vec<_>>();
            let required_arms = nested_attach.iter().map(|(a, _)| a);
            let optional_arms = nested_attach.iter().map(|(_, b)| b);
            let nested_value = if nullable {
                quote!(::core::option::Option<#loaded<#(#gens),*>>)
            } else {
                quote!(#loaded<#(#gens),*>)
            };
            let nested_attach_parent = if nullable {
                quote! {
                    match &__parent.#ident {
                        ::core::option::Option::Some(__morph) => match __morph { #(#optional_arms,)* },
                        ::core::option::Option::None => ::core::option::Option::None,
                    }
                }
            } else {
                quote! { match &__parent.#ident { #(#required_arms,)* } }
            };
            let done_blocks: Vec<Tokens> = done_decls
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let _ = i;
                    quote! { #d }
                })
                .collect();
            // Each target's block shadows `__ids` / `__rows` / `__vals`; wrap in a scope that
            // yields only the map.
            let done_scoped: Vec<Tokens> = done_blocks
                .iter()
                .enumerate()
                .map(|(i, block)| {
                    let done = format_ident!("__done_{}", i);
                    quote! { let #done = { #block #done }; }
                })
                .collect();
            let ser_nested = quote! {
                impl<#(#gens),*> __ser_head for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }
            };
            let has = format_ident!("__has_{}", ident.unraw());
            let item = &nested_value;
            let nested_card = quote!(#p::One);
            quote! {
                /// The loaded form of the reference with relations of its targets loaded too.
                pub enum #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    #(#loaded_variants,)*
                }

                impl<#(#gens),*> ::core::clone::Clone for #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn clone(&self) -> Self {
                        match self {
                            #(Self::#variants(__v) => Self::#variants(::core::clone::Clone::clone(__v)),)*
                        }
                    }
                }

                impl<#(#gens),*> ::core::fmt::Debug for #loaded<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    fn fmt(&self, __f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        match self {
                            #(Self::#variants(__v) => __f.debug_tuple(stringify!(#variants)).field(__v).finish(),)*
                        }
                    }
                }

                /// The reference preloaded together with relations of its targets.
                #[derive(Clone)]
                pub struct #nested<#(#gens = ()),*>(#(pub #gens),*);

                impl<#(#gens),*> #nested<#(#gens),*> {
                    #(#builders)*
                }

                impl #ident {
                    #(#marker_builders)*
                }

                impl<#(#gens),*> #p::Preload<#model> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Spec = Self;
                    fn into_load(self) -> Self {
                        self
                    }
                }

                impl<#(#gens),*> #p::EagerStep for #nested<#(#gens),*> {
                    type Step<S: #p::ScopeOf> = S;
                }

                impl<__Mk, #(#gens),*> #p::MarkHead<#model, __Mk> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Out = Self;
                    fn mark_head(self, _mark: &__Mk) -> Self {
                        self
                    }
                }

                impl<__X: #p::Load<#model>, #(#gens),*> #p::AdoptHead<#model, __X> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Out = __X;
                    fn adopt(&self, added: __X) -> __X {
                        added
                    }
                }

                impl<#(#gens),*> #p::Load<#model> for #nested<#(#gens),*>
                where
                    #(#bounds,)*
                {
                    type Value = #nested_value;

                    fn load<E: #p::Executor>(
                        &self,
                        __parents: &[#model],
                        __db: &E,
                    ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#nested_value>>> + ::core::marker::Send
                    {
                        async move {
                            #(#declare)*
                            for __parent in __parents {
                                #collect_parent
                            }
                            #(#fetch)*
                            #(#done_scoped)*
                            let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                            for __parent in __parents {
                                __out.push(#nested_attach_parent);
                            }
                            ::core::result::Result::Ok(__out)
                        }
                    }
                }

                #ser_nested

                impl<#(#gens),*, T> #has<#p::Here> for (#nested<#(#gens),*>, T)
                where
                    #(#bounds,)*
                    T: #p::LoadSet<#model>,
                {
                    type Item = #item;
                    fn __get(
                        __values: &<Self as #p::LoadSet<#model>>::Values,
                    ) -> &<#nested_card as #p::Cardinality>::Wrap<Self::Item> {
                        &__values.0
                    }
                }
            }
        };

        quote! {
            #[derive(Clone, Copy, Debug)]
            pub struct #ident;

            #[doc(hidden)]
            pub trait #target_trait {
                const STORED: &'static str;
            }
            #(#target_impls)*
            #(#arity_checks)*

            #(#morph_to_impls)*

            #null_conds

            impl #p::Morph for #ident {
                type Model = #model;
                const TYPE_COLUMN: &'static str = #type_column;
                const ID_COLUMN: &'static str = #id_column;
                const ID_COLUMNS: &'static [&'static str] = &[#(#id_columns),*];
            }

            impl #ident {
                /// Rows that refer to exactly this record.
                pub fn eq(self, __value: impl ::core::convert::Into<#key_enum>) -> #p::Cond<#model> {
                    let (__stored, __id) = match ::core::convert::Into::<#key_enum>::into(__value) {
                        #(#eq_arms,)*
                    };
                    #p::morph_eq::<Self>(__stored, __id)
                }

                #any_of

                /// Rows that refer to a row of model `M` picked by a one-column select of its
                /// keys (Rails `where(field: Target.where(..))`).
                pub fn in_query<M, __Q, __I>(self, __query: __Q) -> #p::Cond<#model>
                where
                    M: #target_trait + #p::Keyed,
                    __Q: #p::ValuesOf<<M as #p::Keyed>::Key, __I>,
                {
                    #p::morph_in_query::<Self>(<M as #target_trait>::STORED, __query.into_values())
                }

                /// Rows that refer to a record of model `M`.
                pub fn is_a<M: #target_trait>(self) -> #p::Cond<#model> {
                    #p::morph_is::<Self>(<M as #target_trait>::STORED)
                }
            }

            impl #p::Preload<#model> for #ident {
                type Spec = #ident;
                fn into_load(self) -> #ident {
                    self
                }
            }

            #optional_items

            #nested_items

            impl #p::EagerStep for #ident {
                type Step<S: #p::ScopeOf> = S;
            }

            #(#under_items)*

            impl #ident {
                /// Also load a relation of the `T` records this reference points at
                /// (Rails `preload(field: [:a, :b])`): `under::<Target, _>(Target::relation)`,
                /// once per target model.
                #[must_use]
                pub fn under<__T, __P>(
                    self,
                    __preload: __P,
                ) -> #p::MorphWith<Self, (#p::Under<__T, __P::Spec>, ())>
                where
                    Self: #p::MorphTarget<__T>,
                    __T: #p::Model,
                    __P: #p::Preload<__T>,
                {
                    #p::MorphWith::__new(self).under(__preload)
                }
            }

            impl<__Mk> #p::MarkHead<#model, __Mk> for #ident  {
                type Out = Self;
                fn mark_head(self, _mark: &__Mk) -> Self { self }
            }
            impl<__X: #p::Load<#model>> #p::AdoptHead<#model, __X> for #ident  {
                type Out = __X;
                fn adopt(&self, added: __X) -> __X { added }
            }


            impl #p::Load<#model> for #ident {
                type Value = #value_ty;

                fn load<E: #p::Executor>(
                    &self,
                    __parents: &[#model],
                    __db: &E,
                ) -> impl #p::Future<Output = #p::Result<::std::vec::Vec<#value_ty>>> + ::core::marker::Send
                {
                    async move {
                        #(#declare)*
                        for __parent in __parents {
                            #collect_parent
                        }
                        #(#fetch)*
                        let mut __out = ::std::vec::Vec::with_capacity(__parents.len());
                        for __parent in __parents {
                            __out.push(#attach_parent);
                        }
                        ::core::result::Result::Ok(__out)
                    }
                }
            }
        }
    }

    // -- delegated types (D235) ------------------------------------------------
}
