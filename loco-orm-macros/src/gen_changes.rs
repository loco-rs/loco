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
                    impl #p::Willable for #module::__col::#ident {}
                    impl #module::__virtual for #module::__col::#ident {
                        const FORCED: &'static str = #forced;
                    }
                }
            }))
            .collect();
        let update_all = self.writable.then(|| {
            quote! {
                impl ::core::convert::From<#changes<#p::ManyRows>> for #p::Changes<#model, #p::ManyRows> {
                    fn from(changes: #changes<#p::ManyRows>) -> Self {
                        changes.0
                    }
                }

                impl #changes<#p::ManyRows> {
                    /// One `UPDATE … WHERE`; returns the number of rows written.
                    /// `SET key = <expr>` on every row of the query (Rails
                    /// `update_all("id = id + 1")`): a single-column key.
                    #[must_use]
                    pub fn rekey_with<X: #p::IntoExpr>(self, expr: X) -> Self {
                        Self(self.0.rekey_with(expr))
                    }

                    pub async fn update_all<E>(self, db: &E) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_all(db).await
                    }

                    /// `touch_all`: the managed `updated_at` columns to `time` or the clock,
                    /// in one `UPDATE … WHERE`.
                    pub async fn touch_all<E>(
                        self,
                        time: ::core::option::Option<#p::Timestamp>,
                        db: &E,
                    ) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.touch_all(time, db).await
                    }

                    /// `touch_all(:created_at, time:)`: the named timestamp columns too.
                    pub async fn touch_all_columns<E, C>(
                        self,
                        columns: C,
                        time: ::core::option::Option<#p::Timestamp>,
                        db: &E,
                    ) -> #p::Result<u64>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                        C: #p::StampColumns<#model>,
                    {
                        self.0.touch_all_columns(columns, time, db).await
                    }

                }
            }
        });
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
        let no_touch = self.writable.then(|| {
            quote! {
                impl<T> #changes<T> {
                    /// Do not move `updated_at` (nor touch the parents) with this write
                    /// (Rails `save(touch: false)`).
                    #[must_use]
                    pub fn no_touch(self) -> Self {
                        Self(self.0.__no_touch())
                    }
                }

                impl #changes<#p::ManyRows> {
                    /// Also stamp every `#[timestamp(updated)]` column in this `update_all`
                    /// (Rails `update_columns(.., touch: true)`); `update_all` alone is a bare UPDATE.
                    #[must_use]
                    pub fn touch(self) -> Self {
                        Self(self.0.touch())
                    }
                }
            }
        });
        let update = (self.writable && self.has_key()).then(|| {
            quote! {
                impl ::core::convert::From<#changes<#p::OneRow>> for #p::Changes<#model, #p::OneRow> {
                    fn from(changes: #changes<#p::OneRow>) -> Self {
                        changes.0
                    }
                }

                #expect_lock

                impl #changes<#p::OneRow> {
                    /// Write the columns whose value differs and return the stored row.
                    pub async fn update<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update(db).await
                    }

                    /// `update` from inside a callback hook (`Callbacks::after_write`), on the
                    /// hook's own executor (the transaction the write runs in). It skips the
                    /// `Suits<M::Write>` check, so call it only from a hook.
                    pub async fn update_in_hook<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + ::core::marker::Sync,
                    {
                        self.0.update_in_hook(db).await
                    }

                    /// Like `update`, and the result also holds what the write changed
                    /// (`saved_changes`).
                    pub async fn update_saved<E>(self, db: &E) -> #p::Result<#krate::Saved<#model>>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_saved(db).await
                    }

                    /// Rails `update_columns` / `update_column`: write exactly the assigned columns
                    /// with one `UPDATE`; no validation, callbacks, `updated_at` or lock bump.
                    pub async fn update_columns<E>(self, db: &E) -> #p::Result<#model>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.update_columns(db).await
                    }

                    /// The columns this changeset would change (`changed`).
                    pub fn changed(&self) -> ::std::vec::Vec<#krate::ColumnRef<#model>> {
                        self.0.changed()
                    }

                    /// Whether it would change anything (Rails `has_changes_to_save?`, alias `changed?`).
                    pub fn has_changes_to_save(&self) -> bool {
                        self.0.has_changes_to_save()
                    }

                    /// Every change with the stored value and the one to write (`changes`).
                    pub fn changes(&self) -> ::std::vec::Vec<#krate::AttributeChange<#model>> {
                        self.0.changes()
                    }

                    /// Whether it changes the column (`will_save_change_to_attribute?`).
                    pub fn will_save_change_to<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                        self.0.will_save_change_to(column)
                    }

                    /// The stored value and the one to write for a changed column.
                    pub fn attribute_change<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<(
                        ::core::option::Option<C::Type>,
                        ::core::option::Option<C::Type>,
                    )> {
                        self.0.attribute_change(column)
                    }

                    /// Whether it changes the key of a document column (`color_changed?`).
                    pub fn will_save_change_to_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> bool {
                        self.0.will_save_change_to_key(key)
                    }

                    /// The key's value before and after (`color_change`).
                    pub fn attribute_change_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> ::core::option::Option<(V, V)> {
                        self.0.attribute_change_key(key)
                    }

                    /// The key's value in the stored document (`color_was`); `None` when the column is unchanged.
                    pub fn attribute_was_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                        &self,
                        key: #krate::Key<#model, T, V>,
                    ) -> ::core::option::Option<V> {
                        self.0.attribute_was_key(key)
                    }

                    /// The value the record holds now (`attribute_was`).
                    pub fn attribute_was<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<C::Type> {
                        self.0.attribute_was(column)
                    }

                    /// The aggregate as the record holds it once written (Rails `customer.address`
                    /// after assigning it).
                    pub fn composed<V: #krate::Composed<#model>>(&self) -> ::core::option::Option<V> {
                        self.0.__composed::<V>()
                    }

                    /// The value the column holds once written (the one set, else stored).
                    pub fn attribute<C: #p::Column<Model = #model>>(
                        &self,
                        column: C,
                    ) -> ::core::option::Option<C::Type> {
                        self.0.attribute(column)
                    }

                    /// Drop the pending change of a column (`restore_attribute!`).
                    #[must_use]
                    pub fn restore<C: #p::Column<Model = #model>>(self, column: C) -> Self {
                        Self(self.0.restore(column))
                    }

                    /// Mark the column changed whatever its value (`attribute_will_change!`).
                    #[must_use]
                    pub fn will_change<C: #p::Column<Model = #model> + #p::Willable>(self, column: C) -> Self {
                        Self(self.0.will_change(column))
                    }

                    /// Keep the column's value in memory and drop its pending write
                    /// (`clear_attribute_change`).
                    #[must_use]
                    pub fn clear_change<C: #p::Column<Model = #model>>(self, column: C) -> Self {
                        Self(self.0.clear_change(column))
                    }

                    /// Keep every value in memory and drop all pending writes
                    /// (`clear_changes_information`).
                    #[must_use]
                    pub fn clear_changes(self) -> Self {
                        Self(self.0.clear_changes())
                    }

                    /// Drop every pending change (`restore_attributes`).
                    #[must_use]
                    pub fn restore_all(self) -> Self {
                        Self(self.0.restore_all())
                    }

                    /// `touch` of the record: the stamps are written, this changeset's pending
                    /// changes are not and stay pending.
                    pub async fn touch_saved<E>(&self, db: &E) -> #p::Result<#krate::Saved<#model>>
                    where
                        E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                    {
                        self.0.touch_saved(db).await
                    }

                    /// Assign the record's key (`person.id = 42`): the statement is
                    /// `UPDATE .. SET key = <new> WHERE key = <stored>`.
                    #[must_use]
                    pub fn rekey(self, key: impl ::core::convert::Into<<#model as #p::Keyed>::Key>) -> Self {
                        Self(self.0.rekey(key))
                    }

                    /// Carry a key change into the rows of a `has_one` / `has_many` in the same
                    /// save: `UPDATE child SET fk = <new> WHERE fk = <old>` after the owner's.
                    #[must_use]
                    pub fn cascade<R: #p::Relation<Source = #model> + #p::Owns>(self, relation: R) -> Self {
                        Self(self.0.cascade(relation))
                    }

                    /// Whether it changes the relation's link (`parent_changed?`).
                    pub fn association_changed<R: #p::Relation<Source = #model>>(&self, relation: R) -> bool {
                        self.0.association_changed(relation)
                    }

                    /// [`association_changed`](Self::association_changed) as Rails' method call: a
                    /// deprecated association reports `parent_changed?` to `db`.
                    pub fn association_changed_on<R: #p::Relation<Source = #model>, E: #p::Executor>(
                        &self,
                        relation: R,
                        db: &E,
                    ) -> #p::Result<bool> {
                        self.0.association_changed_on(relation, db)
                    }

                    /// Whether it changes the polymorphic reference `field` (`author_changed?`).
                    pub fn morph_changed<P: #p::Morph<Model = #model>>(&self, field: P) -> bool {
                        self.0.morph_changed(field)
                    }

                    /// Skip the `#[validate]` rules for this update (`save(validate: false)`).
                    #[must_use]
                    pub fn skip_validation(self) -> Self {
                        Self(self.0.skip_validation())
                    }

                    /// Add the scope of a `Scoped` made with `scoping_all_queries` to this update's `WHERE`
                    /// (Rails `scoping(all_queries: true)` reaches the record's own `UPDATE`).
                    #[must_use]
                    pub fn within<S, L: ::core::clone::Clone>(self, scoped: &#krate::Scoped<#model, S, L>) -> Self {
                        Self(self.0.within(scoped))
                    }

                    /// Check the `#[validate]` rules on the columns set (`valid?`), sending
                    /// nothing.
                    pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        self.0.validate()
                    }

                    #update_extra
                }
            }
        });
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

            #update
            #no_touch

            #update_all

            #bump
        }
    }

    // -- LoadedPost<L> ---------------------------------------------------------

    pub(crate) fn loaded(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let serde_crate = format!("{}::__private::serde", krate.to_string().replace(' ', ""));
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
                use #p::serde::ser::SerializeMap as _;

                struct __Relations<'a, L: #module::__ser_set>(&'a <L as #p::LoadSet<#model>>::Values);

                impl<L: #module::__ser_set> #p::serde::Serialize for __Relations<'_, L> {
                    fn serialize<S: #p::serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> ::core::result::Result<S::Ok, S::Error> {
                        let mut map = serializer.serialize_map(::core::option::Option::None)?;
                        <L as #module::__ser_set>::__ser(self.0, &mut map)?;
                        map.end()
                    }
                }

                #[derive(#p::serde::Serialize)]
                #[serde(crate = #serde_crate)]
                struct __Flat<'a, M, R> {
                    #[serde(flatten)]
                    model: &'a M,
                    #[serde(flatten)]
                    relations: R,
                }

                /// The record's fields, then one field per loaded relation by its name.
                impl<L> #p::serde::Serialize for #loaded<L>
                where
                    L: #p::LoadSet<#model> + #module::__ser_set,
                    for<'__a> __Flat<'__a, #model, __Relations<'__a, L>>: #p::serde::Serialize,
                {
                    fn serialize<S: #p::serde::Serializer>(
                        &self,
                        serializer: S,
                    ) -> ::core::result::Result<S::Ok, S::Error> {
                        #p::serde::Serialize::serialize(
                            &__Flat { model: &self.model, relations: __Relations::<L>(&self.values) },
                            serializer,
                        )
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
