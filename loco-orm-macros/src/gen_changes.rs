//! The changeset setters, the loaded wrapper and the polymorphic key enums.

use crate::*;

impl<'a> Generator<'a> {
    pub(crate) fn changes(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let changes = &self.changes_trait;
        let mut setters = Vec::new();
        // A view's changeset has no setters: it cannot be written (SPEC §2.2).
        let settable = self
            .fields
            .iter()
            .filter(|f| self.writable && !f.key && !f.lock_version && !f.readonly);
        for field in settable {
            let ident = &field.ident;
            let ty = &field.ty;
            let doc = format!("Set `{}`.", ident.unraw());
            match &field.kind {
                FieldKind::Plain if field.nullable => {
                    setters.push(quote! {
                        #[doc = #doc]
                        pub fn #ident<V, W, I>(self, value: V) -> Self
                        where
                            V: #p::AssignExpr<#module::__col::#ident, W>,
                            <V as #p::AssignExpr<#module::__col::#ident, W>>::Out: #p::Within<#model, I>,
                        {
                            Self(self.0.__assign::<#module::__col::#ident, V, W, I>(value))
                        }
                    });
                }
                FieldKind::Plain => {
                    setters.push(quote! {
                        #[doc = #doc]
                        pub fn #ident<V, I>(self, value: V) -> Self
                        where
                            V: #p::Present<#module::__col::#ident, #ty>
                                + #p::Operand<#module::__col::#ident, #ty, Null = #p::NotNull>,
                            <V as #p::Operand<#module::__col::#ident, #ty>>::Out: #p::Within<#model, I>,
                        {
                            Self(self.0.__put::<#module::__col::#ident, V, I>(value))
                        }
                    });
                }
                FieldKind::Morph(morph) => {
                    let key_enum = &morph.key_enum;
                    let arms = morph.targets.iter().map(|target| {
                        let variant = &target.variant;
                        let stored = &target.stored;
                        let bind = morph.bind_of(&p, &quote!(id));
                        quote! { #key_enum::#variant(id) => (#stored, #bind) }
                    });
                    if field.nullable {
                        let first = &morph.targets[0].ty;
                        let null_logical = morph.logical(&p, first);
                        setters.push(quote! {
                            #[doc = #doc]
                            pub fn #ident<W, V: #p::MorphAssign<#key_enum, W>>(self, value: V) -> Self {
                                match #p::MorphAssign::<#key_enum, W>::into_morph(value) {
                                    ::core::option::Option::Some(key) => {
                                        let (stored, id) = match key {
                                            #(#arms,)*
                                        };
                                        Self(self.0.__morph::<#module::__col::#ident>(stored, id))
                                    }
                                    ::core::option::Option::None => Self(
                                        self.0.__morph_none::<#module::__col::#ident>(#null_logical),
                                    ),
                                }
                            }
                        });
                    } else {
                        setters.push(quote! {
                            #[doc = #doc]
                            pub fn #ident(self, value: impl ::core::convert::Into<#key_enum>) -> Self {
                                let (stored, id) = match ::core::convert::Into::<#key_enum>::into(value) {
                                    #(#arms,)*
                                };
                                Self(self.0.__morph::<#module::__col::#ident>(stored, id))
                            }
                        });
                    }
                }
            }
        }
        // `alias_attribute :heading, :title`: the changeset setter under the alias name.
        for (name, target) in &self.aliases {
            let Some(field) = self
                .fields
                .iter()
                .find(|f| f.column == *target && matches!(f.kind, FieldKind::Plain))
            else {
                continue;
            };
            if !(self.writable && !field.key && !field.lock_version && !field.readonly) {
                continue;
            }
            let ident = &field.ident;
            let ty = &field.ty;
            let name = format_ident!("{}", name);
            let doc = format!("Set `{}` (alias of `{}`).", name, ident.unraw());
            if field.nullable {
                setters.push(quote! {
                    #[doc = #doc]
                    pub fn #name<V, W, I>(self, value: V) -> Self
                    where
                        V: #p::AssignExpr<#module::__col::#ident, W>,
                        <V as #p::AssignExpr<#module::__col::#ident, W>>::Out: #p::Within<#model, I>,
                    {
                        Self(self.0.__assign::<#module::__col::#ident, V, W, I>(value))
                    }
                });
            } else {
                setters.push(quote! {
                    #[doc = #doc]
                    pub fn #name<V, I>(self, value: V) -> Self
                    where
                        V: #p::Present<#module::__col::#ident, #ty>
                            + #p::Operand<#module::__col::#ident, #ty, Null = #p::NotNull>,
                        <V as #p::Operand<#module::__col::#ident, #ty>>::Out: #p::Within<#model, I>,
                    {
                        Self(self.0.__put::<#module::__col::#ident, V, I>(value))
                    }
                });
            }
        }
        if self.writable {
            for field in self.transients {
                let ident = &field.ident;
                let ty = &field.ty;
                if let Some((precision, scale)) = field.decimal_cast {
                    let (precision, scale) = (opt_u32(precision), opt_u32(scale));
                    setters.push(quote! {
                        /// `#[transient(decimal(..))]`: cast as Rails' decimal attribute, read by the validations.
                        pub fn #ident(self, value: impl ::core::convert::Into<#krate::validate::DecimalInput>) -> Self {
                            let bind = match #krate::validate::DecimalCast::new(#precision, #scale).cast(value) {
                                ::core::option::Option::Some(cast) => #p::SqlType::to_bind(&cast),
                                ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                            };
                            Self(self.0.__set_bind::<#module::__col::#ident>(bind))
                        }
                    });
                    continue;
                }
                setters.push(quote! {
                    /// `#[transient]`: read by the validations, never stored.
                    pub fn #ident(self, value: impl ::core::convert::Into<#ty>) -> Self {
                        Self(self.0.__set_bind::<#module::__col::#ident>(
                            #p::SqlType::to_bind(&::core::convert::Into::<#ty>::into(value)),
                        ))
                    }
                });
            }
            setters.push(quote! {
                /// Assign a value object to every column it maps (Rails `customer.address = value`).
                #[must_use]
                pub fn compose<V: #krate::ComposedWrite<#model>>(self, value: &V) -> Self {
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(value)))
                }

                /// Assign nil to an `allow_nil` aggregate: every column it maps becomes NULL
                /// (Rails `customer.address = nil`). No converter runs.
                #[must_use]
                pub fn compose_none<V: #krate::ComposedNil<#model>>(self) -> Self {
                    Self(self.0.__parts(<V as #krate::ComposedNil<#model>>::nil()))
                }

                /// Assign what the aggregate's converter makes of `input` (Rails `converter:` on
                /// a value that is not the value object).
                #[must_use]
                pub fn compose_from<V: #krate::Convert<#model, In>, In>(self, input: In) -> Self {
                    let value = <V as #krate::Convert<#model, In>>::convert(input);
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(&value)))
                }

                /// [`compose_from`](Self::compose_from) for an `allow_nil` aggregate whose
                /// converter may answer nil: nil writes every mapped column NULL.
                #[must_use]
                pub fn compose_from_nil<V: #krate::ConvertNil<#model, In>, In>(self, input: In) -> Self {
                    match <V as #krate::ConvertNil<#model, In>>::convert(input) {
                        ::core::option::Option::Some(value) => {
                            Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(&value)))
                        }
                        ::core::option::Option::None => {
                            Self(self.0.__parts(<V as #krate::ComposedNil<#model>>::nil()))
                        }
                    }
                }
            });
            setters.push(quote! {
                /// Set a column: `changes.set(Post::title, "Hello")`.
                #[must_use]
                pub fn set<C, V, W, I>(self, column: C, value: V) -> Self
                where
                    C: #p::Column<Model = #model> + #p::Settable,
                    V: #krate::upsert::SetValue<C, <C as #p::Column>::Null, W>,
                    V::Out: #p::Within<#model, I>,
                {
                    Self(self.0.set(column, value))
                }

                /// Set a polymorphic reference: its kind and its key (`None` clears both).
                #[must_use]
                pub fn set_morph<P, V, W>(self, field: P, value: V) -> Self
                where
                    P: #p::Morph<Model = #model>,
                    V: #p::MorphAssign<<P as #p::Morph>::Key, W>,
                {
                    Self(self.0.set_morph(field, value))
                }

                /// Set a `#[transient(decimal(..))]` attribute.
                #[must_use]
                pub fn set_decimal<C: #p::Column<Model = #model>>(
                    self,
                    column: C,
                    value: impl ::core::convert::Into<#krate::validate::DecimalInput>,
                ) -> Self {
                    Self(self.0.set_decimal(column, value))
                }
            });
            setters.push(quote! {
                /// Set the column when the value is `Some`; `None` leaves it untouched (the
                /// PATCH setter: `changes.set_some(Post::title, params.title)`).
                #[must_use]
                pub fn set_some<C, V>(self, _column: C, value: ::core::option::Option<V>) -> Self
                where
                    C: #p::Column<Model = #model> + #p::Settable,
                    V: ::core::convert::Into<<C as #p::Column>::Type>,
                {
                    match value {
                        ::core::option::Option::None => self,
                        ::core::option::Option::Some(value) => Self(self.0.__set_bind::<C>(
                            #p::SqlType::to_bind(&::core::convert::Into::<<C as #p::Column>::Type>::into(value)),
                        )),
                    }
                }
            });
        }
        let settable_impls: Vec<Tokens> = self
            .fields
            .iter()
            .filter(|f| {
                self.writable
                    && !f.key
                    && !f.lock_version
                    && !f.readonly
                    && matches!(f.kind, FieldKind::Plain)
            })
            .map(|f| {
                let ident = &f.ident;
                if f.spike_plain() {
                    return quote! {};
                }
                quote! {
                    impl #p::Settable for #module::__col::#ident {}
                    impl #p::Assignable for #module::__col::#ident {}
                }
            })
            .chain(self.transients.iter().map(|f| {
                let ident = &f.ident;
                let forced = format!("~~{}", f.ident.unraw());
                quote! {
                    impl #p::Settable for #module::__col::#ident {}
                    impl #p::Virtual for #module::__col::#ident {
                        const FORCED: &'static str = #forced;
                    }
                }
            }))
            .collect();
        let bump = (self.writable && self.fields.iter().any(|f| f.lock_version)).then(|| {
            quote! {
                impl #changes<#p::ManyRows> {
                    /// Also move the lock version up by one, as Rails' counter updates
                    /// (`update_counters`, `increment_counter`) do; `update_all` leaves it
                    /// alone otherwise.
                    #[must_use]
                    pub fn bump_lock_version(self) -> Self {
                        Self(self.0.__bump_lock())
                    }

                    /// Leave the lock version where it is in this `update_all`: Rails' string
                    /// form (`update_all("hits = hits + 1")`) does not move it, its hash form does.
                    #[must_use]
                    pub fn keep_version(self) -> Self {
                        Self(self.0.keep_version())
                    }
                }
            }
        });
        let expect_lock = self
            .fields
            .iter()
            .find(|f| f.lock_version)
            .filter(|_| self.writable)
            .map(|_| {
                quote! {
                    impl #changes<#p::OneRow> {
                        /// Expect the row to hold this lock version, not the one the record was
                        /// read with (Rails `record.lock_version = n; record.save`): the write is
                        /// `Error::Stale` unless the row holds `n`.
                        #[must_use]
                        pub fn expect_lock_version(self, version: i64) -> Self {
                            Self(self.0.__expect_lock(version))
                        }
                    }
                }
            });
        let ctx_enum = self.context_enum_name();
        let context_fn = self.has_rules().then(|| {
            quote! {
                /// Run the rules of this context as well (Rails `save(context: :name)`).
                #[must_use]
                pub fn context(self, context: #ctx_enum) -> Self {
                    Self(self.0.__context(#p::ValidationContext::mask(context)))
                }
            }
        });
        let update_extra = (self.has_rules() || self.callbacks).then(|| {
            quote! {
                #context_fn

                /// Like `validate`, and also the rules that query the database
                /// (`unique`), on `db`.
                pub async fn validate_with<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> #p::Result<()> {
                    self.0.validate_with(db).await
                }
            }
        });
        let update = (self.writable && self.has_key() && (self.has_rules() || self.callbacks))
            .then(|| {
                quote! {
                    impl #changes<#p::OneRow> {
                        #update_extra
                    }
                }
            });
        let change_set = quote! {
            impl<T: ::core::marker::Send + ::core::marker::Sync> #p::ChangeSet for #changes<T> {
                type Model = #model;
                type Rows = T;

                fn __wrap(changes: #p::Changes<#model, T>) -> Self {
                    Self(changes)
                }

                fn __unwrap(self) -> #p::Changes<#model, T> {
                    self.0
                }

                fn __inner(&self) -> &#p::Changes<#model, T> {
                    &self.0
                }
            }

            impl<T> ::core::convert::From<#changes<T>> for #p::Changes<#model, T> {
                fn from(changes: #changes<T>) -> Self {
                    changes.0
                }
            }
        };
        quote! {
            /// The changeset of this model: one setter per column.
            #vis struct #changes<T>(#p::Changes<#model, T>);

            impl<T> ::core::clone::Clone for #changes<T> {
                fn clone(&self) -> Self {
                    Self(::core::clone::Clone::clone(&self.0))
                }
            }

            impl<T> ::core::convert::From<#p::Changes<#model, T>> for #changes<T> {
                fn from(changes: #p::Changes<#model, T>) -> Self {
                    Self(changes)
                }
            }

            impl<T> #changes<T> {
                #(#setters)*
            }

            #(#settable_impls)*

            #change_set

            #expect_lock
            #update

            #bump
        }
    }

    // -- LoadedPost<L> ---------------------------------------------------------

    pub(crate) fn loaded(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let loaded = &self.loaded;
        let loaded_name = loaded.to_string();
        let mut accessors = Vec::new();

        for relation in self.relations {
            let name = &relation.name;
            let has = format_ident!("__has_{}", name.unraw());
            let item = if relation.readonly {
                quote!(#p::Readonly<<W as #module::#has<I>>::Item>)
            } else {
                quote!(<W as #module::#has<I>>::Item)
            };
            let get = quote!(<W as #module::#has<I>>::__get(<L as #p::SameSet<#model>>::same(&self.values)));
            let nullable_key = relation.kind == RelationKind::BelongsTo && {
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", name));
                self.fields.iter().any(|f| {
                    (f.ident == fk || relation.foreign_key_rest.contains(&f.ident)) && f.nullable
                })
            };
            if matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm) {
                let count_name = format_ident!("{}_count", name.unraw());
                let count_has = format_ident!("__count_{}", name.unraw());
                accessors.push(quote! {
                    pub fn #count_name<I, W>(&self) -> i64
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#count_has<I>,
                    {
                        <W as #module::#count_has<I>>::__count(<L as #p::SameSet<#model>>::same(&self.values))
                    }
                });
            }
            let accessor = match relation.kind {
                RelationKind::HasMany | RelationKind::Habtm => quote! {
                    pub fn #name<I, W>(&self) -> &[#item]
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get.as_slice()
                    }
                },
                RelationKind::BelongsTo if !nullable_key => quote! {
                    pub fn #name<I, W>(&self) -> &#item
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get
                    }
                },
                _ => quote! {
                    pub fn #name<I, W>(&self) -> ::core::option::Option<&#item>
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get.as_ref()
                    }
                },
            };
            accessors.push(accessor);
        }
        for field in self.fields {
            if let FieldKind::Morph(_) = &field.kind {
                let name = &field.ident;
                let has = format_ident!("__has_{}", name.unraw());
                accessors.push(quote! {
                    pub fn #name<I, W>(&self) -> <<W as #module::#has<I>>::Item as #p::MorphView>::View<'_>
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                        <W as #module::#has<I>>::Item: #p::MorphView,
                    {
                        #p::MorphView::view(<W as #module::#has<I>>::__get(<L as #p::SameSet<#model>>::same(&self.values)))
                    }
                });
            }
        }

        accessors.push(quote! {
            /// The count a `with_count_as::<A, _, _>(..)` loaded under the marker `A` (D1348).
            pub fn count_as<A, I, W>(&self) -> i64
            where
                L: #p::SameSet<#model, Me = W>,
                W: #p::CountedAs<#model, A, I>,
            {
                <W as #p::CountedAs<#model, A, I>>::__counted(<L as #p::SameSet<#model>>::same(&self.values))
            }
        });

        // Rails `reload` on a strict row: only for a model with a key (a keyless one has no row to read again).
        let reload_impl = self.has_key().then(|| {
            quote! {
            impl<L2: #p::LoadSet<#model>> #loaded<(#p::StrictMark, L2)> {
                    /// Rails `reload`: the row read again. The strict-loading mark stays and what was
                    /// preloaded goes (Rails clears the association cache), so the record comes back
                    /// strict with nothing loaded.
                    pub async fn reload<E: #p::Executor>(
                        &self,
                        db: &E,
                    ) -> #p::Result<#loaded<(#p::StrictMark, ())>> {
                        let fresh = <#model as #p::Record>::reload(&self.model, db).await?;
                        ::core::result::Result::Ok(#loaded { model: fresh, values: ((), ()) })
                    }
                }
            }
        });
        quote! {
            /// A record together with the relations the query loaded. It dereferences
            /// to the record; each loaded relation has an accessor. Name it through
            /// the model's module: `post::With<(post::author,)>`.
            #[doc(hidden)]
            #vis struct #loaded<L: #p::LoadSet<#model>> {
                model: #model,
                values: <L as #p::LoadSet<#model>>::Values,
            }

            impl<L: #p::LoadSet<#model>> ::core::clone::Clone for #loaded<L> {
                fn clone(&self) -> Self {
                    Self {
                        model: ::core::clone::Clone::clone(&self.model),
                        values: ::core::clone::Clone::clone(&self.values),
                    }
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::fmt::Debug for #loaded<L> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.debug_struct(#loaded_name)
                        .field("model", &self.model)
                        .field("loaded", &self.values)
                        .finish()
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::ops::Deref for #loaded<L> {
                type Target = #model;
                fn deref(&self) -> &#model {
                    &self.model
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::borrow::Borrow<#model> for #loaded<L> {
                fn borrow(&self) -> &#model {
                    &self.model
                }
            }

            impl<L: #p::LoadSet<#model>> #p::LazyReads for #loaded<L> {
                type Model = #model;
                fn __model(&self) -> &#model {
                    &self.model
                }
                fn __strict(&self) -> bool {
                    <L as #p::LoadSet<#model>>::strict_in(&self.values)
                }
            }

            const _: () = {
                /// The record's fields, then one field per loaded relation by its name.
                impl<L> #p::serde::Serialize for #loaded<L>
                where
                    L: #p::SerLoaded<#model>,
                {
                    fn serialize<S: #p::serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> ::core::result::Result<S::Ok, S::Error> {
                        <L as #p::SerLoaded<#model>>::__serialize(&self.model, &self.values, serializer)
                    }
                }
            };

            impl<L: #p::LoadSet<#model>> #loaded<L> {
                /// The record without its loaded relations.
                pub fn into_model(self) -> #model {
                    self.model
                }

                /// The record and what was loaded with it: one value per `includes(..)`, nested as
                /// `(first, (second, ()))` in the order loaded (a row, an `Option` or a `Vec`, as
                /// the accessor returns it).
                pub fn into_parts(self) -> (#model, <L as #p::LoadSet<#model>>::Values) {
                    (self.model, self.values)
                }

                /// Whether the record is strict-loading (Rails `strict_loading?`, D1326): it
                /// came from a query marked `strict_loading()` or was marked itself.
                pub fn is_strict_loading(&self) -> bool {
                    <L as #p::LoadSet<#model>>::strict_in(&self.values)
                }

                /// This record marked `strict_loading` (Rails `strict_loading!`, D1326).
                #[must_use]
                pub fn strict_loading(self) -> #loaded<(#p::StrictMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record with strict loading switched off (Rails `strict_loading!(false)`, D2114).
                #[must_use]
                pub fn strict_loading_off(self) -> #loaded<(#p::LooseMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record in `strict_loading!(mode: :n_plus_one_only)` (D1907).
                #[must_use]
                pub fn strict_loading_n_plus_one(self) -> #p::NPlusOneRecord<Self> {
                    #p::NPlusOneRecord(self)
                }

                /// A query over the rows a relation reaches from this record (`Record::related`);
                /// a strict-loading record's query fails with `Error::StrictLoading` and sends
                /// nothing.
                pub fn related<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsIn<R>
                where
                    R: #p::Relation<Source = #model>,
                {
                    #p::related_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                /// [`Self::related`] without the target's default scope.
                pub fn related_unscoped<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsIn<R>
                where
                    R: #p::Relation<Source = #model>,
                {
                    #p::related_unscoped_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                /// [`Self::related`] of a `through` relation.
                pub fn related_through<R>(
                    &self,
                    relation: R,
                ) -> #p::Query<R::Target, R::Scope, #p::LazyLoads<R>>
                where
                    R: #p::ThroughScope<Source = #model, Card = #p::Many>,
                {
                    #p::related_through_of(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }

                #(#accessors)*
            }

            #reload_impl
        }
    }

    // -- polymorphic key and record enums --------------------------------------

    pub(crate) fn morph_enums(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let mut out = Vec::new();
        for field in self.fields {
            let FieldKind::Morph(morph) = &field.kind else {
                continue;
            };
            let key_enum = &morph.key_enum;
            let record_enum = &morph.record_enum;
            let module = &self.module;
            let nested_name = format_ident!("{}Nested", key_enum);
            let loaded_name = format_ident!("{}Loaded", key_enum);
            let key_variants = morph.targets.iter().map(|target| {
                let variant = &target.variant;
                let key_ty = morph.variant_ty(&p, target);
                quote! { #variant(#key_ty) }
            });
            let record_variants = morph.targets.iter().map(|target| {
                let variant = &target.variant;
                let ty = &target.ty;
                quote! { #variant(#ty) }
            });
            let conversions = morph
                .targets
                .iter()
                .filter(|_| !morph.no_from)
                .map(|target| {
                    let variant = &target.variant;
                    let ty = &target.ty;
                    quote! {
                        impl ::core::convert::From<<#ty as #p::Keyed>::Key> for #key_enum {
                            fn from(id: <#ty as #p::Keyed>::Key) -> Self {
                                #key_enum::#variant(id)
                            }
                        }
                    }
                });
            out.push(quote! {
                /// The record a polymorphic reference points at: the model and its key.
                #[derive(Clone, Debug, PartialEq, Eq, Hash)]
                #vis enum #key_enum {
                    #(#key_variants,)*
                }

                /// The loaded form of the reference: one variant per target model.
                #[derive(Clone, Debug, PartialEq)]
                #vis enum #record_enum {
                    #(#record_variants,)*
                }

                #[allow(unused_imports, reason = "a re-export for the caller: a binary that never names the nested or loaded form leaves it unused")]
                #vis use #module::{#nested_name, #loaded_name};

                #(#conversions)*

                impl #p::MorphView for #record_enum {
                    type View<'a> = &'a #record_enum;
                    fn view(&self) -> &#record_enum {
                        self
                    }
                }
            });
        }
        quote! { #(#out)* }
    }
}
