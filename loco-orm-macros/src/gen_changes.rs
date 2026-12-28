//! The changeset setters, the loaded wrapper and the polymorphic key enums.

use crate::model::structure;
use crate::{
    format_ident, quote, quote_spanned, FieldKind, Generator, IdentExt, MorphInfo, RelationKind,
    Tokens,
};

impl Generator<'_> {
    pub(crate) fn changes(&self) -> Tokens {
        let krate = &self.krate;
        let p = &self.private;
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let changes = &self.changes_trait;
        let mut setters = Vec::new();
        if self.writable {
            setters.push(quote! {
                /// Assign a value object to every column it maps (Rails `customer.address = value`).
                #[must_use]
                #[inline]
                pub fn compose<V: #krate::ComposedWrite<#model>>(self, value: &V) -> Self {
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(value)))
                }

                /// Assign nil to an `allow_nil` aggregate: every column it maps becomes NULL
                /// (Rails `customer.address = nil`). No converter runs.
                #[must_use]
                #[inline]
                pub fn compose_none<V: #krate::ComposedNil<#model>>(self) -> Self {
                    Self(self.0.__parts(<V as #krate::ComposedNil<#model>>::nil()))
                }

                /// Assign what the aggregate's converter makes of `input` (Rails `converter:` on
                /// a value that is not the value object).
                #[must_use]
                #[inline]
                pub fn compose_from<V: #krate::Convert<#model, In>, In>(self, input: In) -> Self {
                    let value = <V as #krate::Convert<#model, In>>::convert(input);
                    Self(self.0.__parts(#krate::ComposedWrite::<#model>::decompose(&value)))
                }

                /// [`compose_from`](Self::compose_from) for an `allow_nil` aggregate whose
                /// converter may answer nil: nil writes every mapped column NULL.
                #[must_use]
                #[inline]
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
                /// Set a column: `changes.set(Post::title, "Hello")`; also a polymorphic
                /// reference and its target, or a decimal column and a `DecimalInput`.
                #[must_use]
                #[inline]
                pub fn set<K, V, W>(self, key: K, value: V) -> Self
                where
                    K: #krate::write::ChangeKey<#model, V, W, T>,
                {
                    Self(self.0.set(key, value))
                }
            });
            setters.push(quote! {
                /// Set the column when the value is `Some`; `None` leaves it untouched (the
                /// PATCH setter: `changes.set_some(Post::title, params.title)`).
                #[must_use]
                #[inline]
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
                    impl #p::Settable for #module::#ident {}
                    impl #p::Assignable for #module::#ident {}
                }
            })
            .chain(self.transients.iter().map(|f| {
                let ident = &f.ident;
                let forced = format!("~~{}", f.ident.unraw());
                quote! {
                    impl #p::Settable for #module::#ident {}
                    impl #p::Virtual for #module::#ident {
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
                    #[inline]
                    pub fn bump_lock_version(self) -> Self {
                        Self(self.0.__bump_lock())
                    }

                    /// Leave the lock version where it is in this `update_all`: Rails' string
                    /// form (`update_all("hits = hits + 1")`) does not move it, its hash form does.
                    #[must_use]
                    #[inline]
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
                        /// `Error::Stale` unless the row holds `n`. Another version than the
                        /// record's is a change: it is in `changes()`, and an update that sets
                        /// nothing else is sent.
                        #[must_use]
                        #[inline]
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
                #[inline]
                pub fn context(self, context: #ctx_enum) -> Self {
                    Self(self.0.__context(#p::ValidationContext::mask(context)))
                }
            }
        });
        let run = crate::terminals::run_of(p, &quote!(#p::Result<()>));
        let update = (self.writable && self.has_key() && (self.has_rules() || self.callbacks))
            .then(|| {
                quote! {
                    impl #changes<#p::OneRow> {
                        #context_fn

                        /// Like `validate`, and also the rules that query the database
                        /// (`unique`), on `db`.
                        #[inline]
                        #[track_caller]
                        pub fn validate_with(&self) -> #run {
                            self.0.validate_with()
                        }
                    }
                }
            });
        let change_set = quote! {
            impl<T: ::core::marker::Send + ::core::marker::Sync> #p::ChangeSet for #changes<T> {
                type Model = #model;
                type Rows = T;

                #[inline]
                fn __wrap(changes: #p::Changes<#model, T>) -> Self {
                    Self(changes)
                }

                #[inline]
                fn __unwrap(self) -> #p::Changes<#model, T> {
                    self.0
                }

                #[inline]
                fn __inner(&self) -> &#p::Changes<#model, T> {
                    &self.0
                }
            }

            impl<T> ::core::convert::From<#changes<T>> for #p::Changes<#model, T> {
                #[inline]
                fn from(changes: #changes<T>) -> Self {
                    changes.0
                }
            }
        };
        // Spanned at the name for the reason `structure` gives.
        let item = quote_spanned!(changes.span()=> struct #changes<__T>(#p::Changes<#model, __T>););
        quote! {
            /// The changeset of this model: one setter per column.
            #[allow(dead_code)]
            #vis #item

            impl<T> ::core::clone::Clone for #changes<T> {
                #[inline]
                fn clone(&self) -> Self {
                    Self(::core::clone::Clone::clone(&self.0))
                }
            }

            impl<T> ::core::convert::From<#p::Changes<#model, T>> for #changes<T> {
                #[inline]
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
        let p = &self.private;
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
                    #[inline]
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
                    #[inline]
                    pub fn #name<I, W>(&self) -> &[#item]
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get.as_slice()
                    }
                },
                RelationKind::BelongsTo if !nullable_key => quote! {
                    #[inline]
                    pub fn #name<I, W>(&self) -> &#item
                    where
                        L: #p::SameSet<#model, Me = W>,
                        W: #module::#has<I>,
                    {
                        #get
                    }
                },
                _ => quote! {
                    #[inline]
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
                    #[inline]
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
            /// The count a `with_count_as::<A, _, _>(..)` loaded under the marker `A`.
            #[inline]
            pub fn count_as<A, I, W>(&self) -> i64
            where
                L: #p::SameSet<#model, Me = W>,
                W: #p::CountedAs<#model, A, I>,
            {
                <W as #p::CountedAs<#model, A, I>>::__counted(<L as #p::SameSet<#model>>::same(&self.values))
            }
        });

        // Rails `reload` on a strict row: only for a model with a key (a keyless one has no row to read again).
        // Only a relation that goes through another can be named there.
        let related_through = self.relations.iter().any(super::relation_parse::RelationDecl::goes_through).then(|| quote! {
                /// [`Self::related`] of a `through` relation.
                #[inline]
                pub fn related_through<R>(
                    &self,
                    relation: R,
                ) -> <<L as #p::LoadSet<#model>>::Mode as #p::StrictMode>::Through<R>
                where
                    R: #p::ThroughScope<Source = #model, Card = #p::Many>,
                {
                    #p::related_through_of::<<L as #p::LoadSet<#model>>::Mode, _, _>(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values))
                }
        });
        let kept = quote!(#loaded<(__K, ())>);
        let run = crate::terminals::run_of(p, &quote!(#p::Result<#kept>));
        let reload_impl = self.has_key().then(|| {
            quote! {
                impl<__K: #p::KeptMark<#model>> #kept {
                    /// `model`, read again: marked as before, with nothing loaded.
                    #[inline]
                    fn __reloaded(model: #model) -> Self {
                        Self { model, values: ((), ()) }
                    }
                }

                impl<__K: #p::KeptMark<#model>, L2: #p::LoadSet<#model>> #loaded<(__K, L2)> {
                    /// Rails `reload`: the row read again. The strict-loading mark stays and what was
                    /// preloaded goes (Rails clears the association cache), so the record comes back
                    /// strict with nothing loaded.
                    #[inline]
                    #[track_caller]
                    pub fn reload(&self) -> #run {
                        #p::Strict(&self.model, <#kept>::__reloaded).reload()
                    }
                }
            }
        });
        let wire = self.wire.then(|| {
            quote! {
                impl #p::WireRow for #model {
                    type Model = Self;
                    type Loads = ();
                    fn __parts(&self) -> (&Self, ()) {
                        (self, ())
                    }
                    fn __join(model: Self, _values: ()) -> Self {
                        model
                    }
                }

                impl<L: #p::LoadSet<#model>> #p::WireRow for #loaded<L> {
                    type Model = #model;
                    type Loads = L;
                    fn __parts(&self) -> (&#model, <L as #p::LoadSet<#model>>::Values) {
                        (&self.model, ::core::clone::Clone::clone(&self.values))
                    }
                    fn __join(model: #model, values: <L as #p::LoadSet<#model>>::Values) -> Self {
                        Self { model, values }
                    }
                }
            }
        });
        let item = structure(
            loaded,
            Some(&quote!(L: #p::LoadSet<#model>)),
            &quote!(model: #model, values: <L as #p::LoadSet<#model>>::Values,),
        );
        quote! {
            /// A record together with the relations the query loaded. It dereferences
            /// to the record; each loaded relation has an accessor. Name it through
            /// the model's module: `post::With<(post::author,)>`.
            #[doc(hidden)]
            #[allow(dead_code)]
            #vis #item

            impl<L: #p::LoadSet<#model>> ::core::clone::Clone for #loaded<L> {
                #[inline]
                fn clone(&self) -> Self {
                    Self {
                        model: ::core::clone::Clone::clone(&self.model),
                        values: ::core::clone::Clone::clone(&self.values),
                    }
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::fmt::Debug for #loaded<L> {
                #[inline]
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.debug_struct(#loaded_name)
                        .field("model", &self.model)
                        .field("loaded", &self.values)
                        .finish()
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::ops::Deref for #loaded<L> {
                type Target = #model;
                #[inline]
                fn deref(&self) -> &#model {
                    &self.model
                }
            }

            impl<L: #p::LoadSet<#model>> ::core::borrow::Borrow<#model> for #loaded<L> {
                #[inline]
                fn borrow(&self) -> &#model {
                    &self.model
                }
            }

            #wire

            impl<L: #p::LoadSet<#model>> #p::LazyReads for #loaded<L> {
                type Model = #model;
                type Mode = <L as #p::LoadSet<#model>>::Mode;
                #[inline]
                fn __model(&self) -> &#model {
                    &self.model
                }
                #[inline]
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
                    #[inline]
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
                #[inline]
                pub fn into_model(self) -> #model {
                    self.model
                }

                /// The record and what was loaded with it: one value per `includes(..)`, nested as
                /// `(first, (second, ()))` in the order loaded (a row, an `Option` or a `Vec`, as
                /// the accessor returns it).
                #[inline]
                pub fn into_parts(self) -> (#model, <L as #p::LoadSet<#model>>::Values) {
                    (self.model, self.values)
                }

                /// Whether the record is strict-loading (Rails `strict_loading?`): it
                /// came from a query marked `strict_loading()` or was marked itself.
                #[inline]
                pub fn is_strict_loading(&self) -> bool {
                    <<L as #p::LoadSet<#model>>::Mode as #p::StrictMode>::MARKED
                        || <L as #p::LoadSet<#model>>::strict_in(&self.values)
                }

                /// Rails `strict_loading_all?`: the mode of the record is `:all`.
                #[must_use]
                #[inline]
                pub const fn is_strict_loading_all(&self) -> bool {
                    !<<L as #p::LoadSet<#model>>::Mode as #p::StrictMode>::N_PLUS_ONE
                }

                /// Rails `strict_loading_n_plus_one_only?`: a record in that mode, or the row of a
                /// `belongs_to` or `has_one` that such a record read, came back in it.
                #[must_use]
                #[inline]
                pub const fn is_strict_loading_n_plus_one_only(&self) -> bool {
                    <<L as #p::LoadSet<#model>>::Mode as #p::StrictMode>::N_PLUS_ONE
                }

                /// This record marked `strict_loading` (Rails `strict_loading!`).
                #[must_use]
                #[inline]
                pub fn strict_loading(self) -> #loaded<(#p::StrictMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record with strict loading switched off (Rails `strict_loading!(false)`).
                #[must_use]
                #[inline]
                pub fn strict_loading_off(self) -> #loaded<(#p::LooseMark, L)> {
                    #loaded { model: self.model, values: ((), self.values) }
                }

                /// This record in `strict_loading!(mode: :n_plus_one_only)`.
                #[must_use]
                #[inline]
                pub fn strict_loading_n_plus_one(self) -> #p::NPlusOneRecord<Self> {
                    #p::NPlusOneRecord(self)
                }

                /// A query over the rows a relation reaches from this record (`Record::related`);
                /// a strict-loading record's query fails with `Error::StrictLoading` and sends
                /// nothing.
                #[inline]
                pub fn related<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsOf<R, <L as #p::LoadSet<#model>>::Mode>
                where
                    R: #p::Relation<Source = #model>,
                {
                    <R::Card as #p::Cardinality>::rows_of::<R, <L as #p::LoadSet<#model>>::Mode>(#p::related_of::<<L as #p::LoadSet<#model>>::Mode, _, _>(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values)))
                }

                /// The writer proxy of an association (`Record::assoc`). On a strict-loading record
                /// what would load the target is `Error::StrictLoading`.
                #[inline]
                pub fn assoc<R>(&self, _relation: R) -> R::Proxy<'_>
                where
                    R: #p::Assoc<Source = #model>,
                {
                    #p::Strictly::strictly(
                        R::__proxy(&self.model),
                        <L as #p::LoadSet<#model>>::strict_in(&self.values),
                    )
                }

                /// [`Self::related`] without the target's default scope.
                #[inline]
                pub fn related_unscoped<R>(&self, relation: R) -> <R::Card as #p::Cardinality>::RowsOf<R, <L as #p::LoadSet<#model>>::Mode>
                where
                    R: #p::Relation<Source = #model>,
                {
                    <R::Card as #p::Cardinality>::rows_of::<R, <L as #p::LoadSet<#model>>::Mode>(#p::related_unscoped_of::<<L as #p::LoadSet<#model>>::Mode, _, _>(&self.model, relation, <L as #p::LoadSet<#model>>::strict_in(&self.values)))
                }

                #related_through

                #(#accessors)*
            }

            #reload_impl
        }
    }

    // -- polymorphic key and record enums --------------------------------------

    pub(crate) fn morph_enums(&self) -> Tokens {
        let krate = &self.krate;
        let p = &self.private;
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
                let key_ty = MorphInfo::variant_ty(p, target);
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
                            #[inline]
                            fn from(id: <#ty as #p::Keyed>::Key) -> Self {
                                #key_enum::#variant(id)
                            }
                        }
                    }
                });
            // `eq(&author)`, `any_of([&author])` and `set(field, &author)`: what the reference holds of the record.
            let from_records = morph.targets.iter().map(|target| {
                let variant = &target.variant;
                let ty = &target.ty;
                let held = target.primary_key.as_ref().map_or_else(
                    || quote!(#p::Keyed::key(__record)),
                    |column| quote!(::std::string::ToString::to_string(&__record.#column)),
                );
                quote! {
                    impl ::core::convert::From<&#ty> for #key_enum {
                        #[inline]
                        fn from(__record: &#ty) -> Self {
                            #key_enum::#variant(#held)
                        }
                    }
                }
            });
            // Serde as `{"type": "Book", "id": 1}`, so a model holding the reference can derive
            // `Serialize`/`Deserialize`. The bounds are higher-ranked: a target key without serde
            // leaves the impl absent rather than failing the model.
            let key_tys: Vec<Tokens> = morph
                .targets
                .iter()
                .map(|t| MorphInfo::variant_ty(p, t))
                .collect();
            let serde_crate = format!("{}::__private::serde", krate.to_string().replace(' ', ""));
            let ser_bound = key_tys
                .iter()
                .map(|t| format!("for<'__s> {t}: {serde_crate}::Serialize"))
                .collect::<Vec<_>>()
                .join(", ");
            let de_bound = key_tys
                .iter()
                .map(|t| format!("{t}: {serde_crate}::Deserialize<'de>"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push(quote! {
                /// The record a polymorphic reference points at: the model and its key.
                #[derive(Clone, Debug, PartialEq, Eq, Hash, #p::serde::Serialize, #p::serde::Deserialize)]
                #[serde(crate = #serde_crate, tag = "type", content = "id", bound(serialize = #ser_bound, deserialize = #de_bound))]
                #vis enum #key_enum {
                    #(#key_variants,)*
                }

                /// The loaded form of the reference: one variant per target model.
                #[derive(Clone, Debug, PartialEq)]
                #vis enum #record_enum {
                    #(#record_variants,)*
                }

                #[allow(unused_imports, reason = "re-export; may be unused")]
                #vis use #module::{#nested_name, #loaded_name};

                #(#conversions)*
                #(#from_records)*

                impl #p::MorphView for #record_enum {
                    type View<'a> = &'a #record_enum;
                    #[inline]
                    fn view(&self) -> &#record_enum {
                        self
                    }
                }
            });
        }
        quote! { #(#out)* }
    }
}
