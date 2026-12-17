//! The create shape (`NewPost`) and the params struct.

use crate::*;

impl<'a> Generator<'a> {
    pub(crate) fn new_shape(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let new_shape = &self.new_shape;
        let required = self.required();
        let slots: Vec<Ident> = (0..required.len())
            .map(|i| format_ident!("S{}", i))
            .collect();
        let mut impls = Vec::new();
        let mut wide_impls: Vec<Tokens> = Vec::new();

        for (position, field) in required.iter().enumerate() {
            let ident = &field.ident;
            let ty = &field.ty;
            // Past 32 required columns the state tuple is longer than `SetAt` covers: each setter
            // then gets its own impl on the exact tuple.
            let wide = required.len() > 32;
            let others: Vec<&Ident> = slots
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != position)
                .map(|(_, s)| s)
                .collect();
            let before: Vec<Tokens> = slots
                .iter()
                .enumerate()
                .map(|(i, slot)| {
                    if i == position {
                        quote!(#p::Unset)
                    } else {
                        quote!(#slot)
                    }
                })
                .collect();
            let after: Vec<Tokens> = slots
                .iter()
                .enumerate()
                .map(|(i, slot)| {
                    if i == position {
                        quote!(#p::Set)
                    } else {
                        quote!(#slot)
                    }
                })
                .collect();
            let (out, bound) = if wide {
                (quote!(#new_shape<(#(#after,)*)>), quote!())
            } else {
                (
                    quote!(#new_shape<<__State as #p::SetAt<#position>>::Out>),
                    quote!(where __State: #p::SetAt<#position>),
                )
            };
            let push = match &field.kind {
                FieldKind::Plain => {
                    let column = &field.column;
                    // `belongs_to(recipe: Recipe)` also reads as `.recipe(parent)` on the
                    // create shape, as the relation's name suggests (the setter is `recipe_id`).
                    let alias = self.relations.iter().find_map(|r| {
                        let own = r
                            .foreign_key
                            .clone()
                            .unwrap_or_else(|| format_ident!("{}_id", r.name));
                        let taken = self.fields.iter().any(|f| f.ident == r.name);
                        (r.kind == RelationKind::BelongsTo
                            && r.foreign_key_rest.is_empty()
                            && own == *ident
                            && !taken)
                            .then(|| r.name.clone())
                    });
                    // The setter under its own name, then under each alias name.
                    let setter = |name: &Ident| {
                        codemod_dump(&self.model_name, name, "plain", ident);
                        quote! {
                            pub fn #name(
                                mut self,
                                value: impl #p::Value<#module::__names::#ident, #ty>,
                            ) -> #out
                            #bound
                            {
                                self.__set(
                                    #column,
                                    #p::Value::<#module::__names::#ident, #ty>::into_bind(value),
                                )
                            }
                        }
                    };
                    let main = setter(ident);
                    let alias = alias.map(|name| {
                        let setter = setter(&name);
                        quote!(#[doc(hidden)] #setter)
                    });
                    // `alias_attribute :heading, :title`: the same setter under the alias name.
                    let attr_aliases: Vec<Tokens> = self
                        .aliases
                        .iter()
                        .filter(|(_, target)| target == &field.column)
                        .map(|(name, _)| setter(&format_ident!("{}", name)))
                        .collect();
                    quote! {
                        #main
                        #alias
                        #(#attr_aliases)*
                    }
                }
                FieldKind::Morph(morph) => {
                    let key_enum = &morph.key_enum;
                    let id_columns = morph.key_columns(&field.column);
                    let mask = morph.shared_mask();
                    let split = morph_split(&p, &id_columns, &mask);
                    let type_column = morph.columns(&field.column).0;
                    let arms = morph.targets.iter().map(|target| {
                        let variant = &target.variant;
                        let stored = &target.stored;
                        let bind = morph.bind_of(&p, &quote!(id));
                        quote! { #key_enum::#variant(id) => (#stored, #bind) }
                    });
                    codemod_dump(&self.model_name, ident, "morph", ident);
                    quote! {
                        pub fn #ident(
                            mut self,
                            value: impl ::core::convert::Into<#key_enum>,
                        ) -> #out
                            #bound
                            {
                            let (stored, id) = match ::core::convert::Into::<#key_enum>::into(value) {
                                #(#arms,)*
                            };
                            self.values.push((
                                #type_column,
                                #p::Bind::Text(::std::string::String::from(stored)),
                            ));
                            self.values.extend(#split);
                            #new_shape { values: self.values, state: ::core::marker::PhantomData }
                        }
                    }
                }
            };
            if wide {
                wide_impls.push(quote! {
                    impl<#(#others,)*> #new_shape<(#(#before,)*)> {
                        #push
                    }
                });
            } else {
                impls.push(push);
            }
        }

        let mut optional = Vec::new();
        for field in self.fields.iter().filter(|f| !f.required() && !f.generated) {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = &field.column;
            if let FieldKind::Morph(morph) = &field.kind {
                // An optional `#[polymorphic]`: the key enum, a model key, `Some(..)` or `None`.
                let key_enum = &morph.key_enum;
                let first = &morph.targets[0].ty;
                let null_logical = morph.logical(&p, first);
                let id_columns = morph.key_columns(&field.column);
                let mask = morph.shared_mask();
                let split = morph_split(&p, &id_columns, &mask);
                let own_columns: Vec<&String> = id_columns
                    .iter()
                    .zip(mask.iter().chain(std::iter::repeat(&false)))
                    .filter_map(|(name, shared)| (!shared).then_some(name))
                    .collect();
                let type_column = morph.columns(&field.column).0;
                let arms = morph.targets.iter().map(|target| {
                    let variant = &target.variant;
                    let stored = &target.stored;
                    let bind = morph.bind_of(&p, &quote!(id));
                    quote! { #key_enum::#variant(id) => (#stored, #bind) }
                });
                codemod_dump(&self.model_name, ident, "morph", ident);
                optional.push(quote! {
                    pub fn #ident<W, V: #p::MorphAssign<#key_enum, W>>(mut self, value: V) -> Self {
                        match #p::MorphAssign::<#key_enum, W>::into_morph(value) {
                            ::core::option::Option::Some(key) => {
                                let (stored, id) = match key {
                                    #(#arms,)*
                                };
                                self.values.push((
                                    #type_column,
                                    #p::Bind::Text(::std::string::String::from(stored)),
                                ));
                                self.values.extend(#split);
                            }
                            ::core::option::Option::None => {
                                self.values.push((
                                    #type_column,
                                    #p::Bind::Null(#p::LogicalType::Text),
                                ));
                                for __column in [#(#own_columns),*] {
                                    self.values.push((
                                        __column,
                                        #p::Bind::Null(
                                            #null_logical,
                                        ),
                                    ));
                                }
                            }
                        }
                        self
                    }
                });
                continue;
            }
            for (name, _) in self.aliases.iter().filter(|(_, t)| t == &field.column) {
                let name = format_ident!("{}", name);
                codemod_dump(&self.model_name, &name, "plain", ident);
                if field.nullable {
                    optional.push(quote! {
                        pub fn #name<W, V: #p::Assign<#module::__col::#ident, W>>(mut self, value: V) -> Self {
                            self.values.push((
                                #column,
                                #p::Assign::<#module::__col::#ident, W>::assign_bind(value),
                            ));
                            self
                        }
                    });
                } else {
                    optional.push(quote! {
                        pub fn #name(mut self, value: impl #p::Value<#module::__names::#ident, #ty>) -> Self {
                            self.values.push((
                                #column,
                                #p::Value::<#module::__names::#ident, #ty>::into_bind(value),
                            ));
                            self
                        }
                    });
                }
            }
            codemod_dump(&self.model_name, ident, "plain", ident);
            if field.nullable {
                optional.push(quote! {
                    pub fn #ident<W, V: #p::Assign<#module::__col::#ident, W>>(mut self, value: V) -> Self {
                        self.values.push((
                            #column,
                            #p::Assign::<#module::__col::#ident, W>::assign_bind(value),
                        ));
                        self
                    }
                });
            } else {
                optional.push(quote! {
                    pub fn #ident(mut self, value: impl #p::Value<#module::__names::#ident, #ty>) -> Self {
                        self.values.push((
                            #column,
                            #p::Value::<#module::__names::#ident, #ty>::into_bind(value),
                        ));
                        self
                    }
                });
            }
        }

        for field in self.transients {
            let ident = &field.ident;
            let ty = &field.ty;
            let column = format!("~{}", field.ident.unraw());
            if let Some((precision, scale)) = field.decimal_cast {
                let (precision, scale) = (opt_u32(precision), opt_u32(scale));
                codemod_dump(&self.model_name, ident, "decimal", ident);
                optional.push(quote! {
                    /// `#[transient(decimal(..))]`: cast as Rails' decimal attribute, read by the validations.
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#krate::validate::DecimalInput>) -> Self {
                        let bind = match #krate::validate::DecimalCast::new(#precision, #scale).cast(value) {
                            ::core::option::Option::Some(cast) => #p::SqlType::to_bind(&cast),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        };
                        self.values.push((#column, bind));
                        self
                    }
                });
                continue;
            }
            codemod_dump(&self.model_name, ident, "plain", ident);
            optional.push(quote! {
                /// `#[transient]`: read by the validations, never stored.
                pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                    self.values.push((#column, #p::SqlType::to_bind(&::core::convert::Into::<#ty>::into(value))));
                    self
                }
            });
        }

        let bounds = required
            .iter()
            .zip(&slots)
            .map(|(field, slot)| {
                if field.spike_plain() {
                    let ident = &field.ident;
                    let ty = &field.ty;
                    return quote! { #slot: #p::IsSet<#model, #module::__names::#ident, #ty> };
                }
                let marker = format_ident!("__{}_is_set", field.ident.unraw());
                quote! { #slot: #module::#marker }
            })
            .collect::<Vec<_>>();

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
        let normalizes = self.fields.iter().any(|f| f.normalize.is_some());
        let normalized_values =
            normalizes.then(|| quote! { #p::normalize_binds::<#model>(&mut values); });
        let ctx_enum = self.context_enum_name();
        let context_new = self.has_rules().then(|| {
            quote! {
                /// Run the rules of this context as well (Rails `save(context: :name)`).
                #[must_use]
                pub fn context(mut self, context: #ctx_enum) -> Self {
                    self.values.push((
                        #p::CONTEXT,
                        #p::Bind::I64(#p::ValidationContext::mask(context) as i64),
                    ));
                    self
                }
            }
        });
        let (record_check_in, shape_check_in) = if self.has_rules() {
            (
                quote! {
                    let mask = context.map_or(0, #ctx_enum::__mask_of);
                    #p::valid_record_in(self, mask)
                },
                quote! {
                    let mut values = Self::__generated(self.values.clone());
                    if let ::core::option::Option::Some(name) = context {
                        values.push((#p::CONTEXT, #p::Bind::I64(#ctx_enum::__mask_of(name) as i64)));
                    }
                    #p::validate_new::<#model>(&values)
                },
            )
        } else {
            (
                quote! { let _ = context; #krate::Record::valid(self) },
                quote! { let _ = context; self.check() },
            )
        };
        let validate_children_in = self.has_rules().then(|| {
            quote! {
                /// [`validate_children`](Self::validate_children) in a named context (Rails
                /// `valid?(:name)` with `validates_associated`): the record's rules of the
                /// context, and the children checked in it too.
                pub fn validate_children_in(
                    &self,
                    context: #ctx_enum,
                    children: impl #p::ChildCheck,
                ) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    let name = #p::ValidationContext::context_name(context);
                    let context = ::core::option::Option::Some(name);
                    let mut errors = ::core::result::Result::err({ #shape_check_in })
                        .unwrap_or_default();
                    errors.children_in(children, ::core::option::Option::Some(name));
                    if errors.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(errors)
                    }
                }
            }
        });
        let record_valid = self.has_key().then(|| {
            quote! {
                impl #p::Valid for #model {
                    type Model = #model;
                    fn check(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #krate::Record::valid(self)
                    }
                    fn check_in(&self, context: ::core::option::Option<#p::ContextName>) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                        #record_check_in
                    }
                }
            }
        });
        let validate_with_new = (self.has_rules() || self.callbacks).then(|| {
            quote! {
                /// Like `validate`, and also the rules that query the database
                /// (`unique`), on `db`.
                pub async fn validate_with<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> #p::Result<()> {
                    #p::validate_new_with::<#model, E>(&Self::__generated(self.values.clone()), db).await
                }
            }
        });
        quote! {
            /// The create shape: one setter per column; `create` exists once every
            /// required column is set.
            #[must_use = "a create shape does nothing until `.create(db)` is awaited"]
            #vis struct #new_shape<__State> {
                values: ::std::vec::Vec<(&'static str, #p::Bind)>,
                state: ::core::marker::PhantomData<fn() -> __State>,
            }

            impl<__State> ::core::clone::Clone for #new_shape<__State> {
                fn clone(&self) -> Self {
                    Self { values: self.values.clone(), state: ::core::marker::PhantomData }
                }
            }

            #(#wide_impls)*

            impl<__State> #new_shape<__State> {
                #[inline]
                fn __set<__Out>(mut self, column: &'static str, bind: #p::Bind) -> #new_shape<__Out> {
                    self.values.push((column, bind));
                    #new_shape { values: self.values, state: ::core::marker::PhantomData }
                }

                #(#impls)*

                #(#optional)*

                #context_new

                /// `#[column(generate = path)]`: the columns the caller left unset get their
                /// generated value before anything validates or writes.
                #[allow(unused_mut)]
                fn __generated(
                    mut values: ::std::vec::Vec<(&'static str, #p::Bind)>,
                ) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    #(#generated)*
                    #normalized_values
                    values
                }

                /// Rails `attribute_present?` of an unsaved record (D254).
                #[must_use]
                pub fn present<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    #krate::Attribute::present(&self.attribute(column))
                }

                /// Rails `title?` of an unsaved record (D254).
                #[must_use]
                pub fn predicate<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    #krate::Attribute::predicate(&self.attribute(column))
                }

                /// Every column's value as the draft holds it, in column order (Rails `attributes_for_database` of an
                /// unsaved record): the one set, else the default `new()` holds, else NULL.
                #[must_use]
                pub fn attribute_binds(&self) -> ::std::vec::Vec<#p::Bind> {
                    <#model as #p::Model>::COLUMNS
                        .iter()
                        .map(|__c| {
                            self.values
                                .iter()
                                .rev()
                                .find(|(__n, _)| *__n == __c.name)
                                .map_or(#p::Bind::Null(__c.logical), |(_, __b)| __b.clone())
                        })
                        .collect()
                }

                /// The value the draft holds for a column, as a Rails reader on an unsaved
                /// record answers it; `None` when the column is unset or set to NULL.
                #[must_use]
                pub fn attribute<C: #p::Column<Model = #model>>(
                    &self,
                    _column: C,
                ) -> ::core::option::Option<C::Type> {
                    self.values
                        .iter()
                        .rev()
                        .find(|(__n, _)| *__n == C::NAME)
                        .and_then(|(_, __b)| {
                            // The value as the write will store it (`normalize`, `precision`).
                            let __b = <#model as #p::Model>::__normalize(C::NAME, __b.clone());
                            <C::Type as #p::SqlType>::from_bind(&__b)
                        })
                }

                /// Every column the draft sets, with the value before (NULL: a new record's
                /// was) and the one to write (`topic.changes` of `Topic.new(title: ..)`).
                #[must_use]
                pub fn changes(&self) -> ::std::vec::Vec<#krate::AttributeChange<#model>> {
                    #p::new_record_changes::<#model>(&self.values)
                }

                /// Mark a `#[transient]` attribute changed whatever its value (Rails
                /// `attribute_will_change!` of a virtual attribute of a new record): it is in
                /// `changes`, and nothing of it is written.
                #[must_use]
                pub fn will_change<C: #p::Column<Model = #model> + #p::Virtual>(mut self, _column: C) -> Self {
                    self.values.push((
                        <C as #p::Virtual>::FORCED,
                        #p::Bind::Null(<C::Type as #p::SqlType>::LOGICAL),
                    ));
                    self
                }

                /// Whether the draft sets the column (`will_save_change_to_attribute?` of a
                /// new record).
                #[must_use]
                pub fn will_save_change_to<C: #p::Column<Model = #model>>(&self, column: C) -> bool {
                    self.attribute_change(column).is_some()
                }

                /// The value before (NULL) and the one the draft writes, for a column it sets.
                #[must_use]
                pub fn attribute_change<C: #p::Column<Model = #model>>(
                    &self,
                    _column: C,
                ) -> ::core::option::Option<(
                    ::core::option::Option<C::Type>,
                    ::core::option::Option<C::Type>,
                )> {
                    #p::new_record_change_to::<#model, C>(&self.values)
                }

                /// Whether the draft changes the key of a document column (Rails `color_changed?`).
                #[must_use]
                pub fn will_save_change_to_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> bool {
                    self.attribute_change_key(key).is_some()
                }

                /// The key's value before (the default document's) and after (Rails `color_change`).
                #[must_use]
                pub fn attribute_change_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> ::core::option::Option<(V, V)> {
                    key.__of_changes(&self.changes())
                }

                /// The key's value of a new record before it is set (Rails `color_was`): `None` until the
                /// column is set.
                #[must_use]
                pub fn attribute_was_key<T: ::core::default::Default, V: ::core::cmp::PartialEq>(
                    &self,
                    key: #krate::Key<#model, T, V>,
                ) -> ::core::option::Option<V> {
                    key.__was_of_changes(&self.changes())
                }

                /// Create without running the model's `#[validate]` rules
                /// (Rails `save(validate: false)`).
                pub fn skip_validation(mut self) -> Self {
                    self.values.push((#p::SKIP_VALIDATION, #p::Bind::Bool(true)));
                    self
                }
            }

            impl<#(#slots,)*> #new_shape<(#(#slots,)*)> {
                /// Insert the row and return it as the database stored it.
                pub async fn create<E>(self, db: &E) -> #p::Result<#model>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert::<#model, E>(Self::__generated(self.values), db).await
                }

                /// Like `create`, and the result also holds what the insert changed
                /// (`saved_changes` after `create`).
                pub async fn create_saved<E>(self, db: &E) -> #p::Result<#krate::Saved<#model>>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert_saved::<#model, E>(Self::__generated(self.values), db).await
                }

                /// Whether the row passes the model's `#[validate]` rules, without
                /// writing (Rails `valid?` on a new record).
                pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&Self::__generated(self.values.clone()))
                }

                #validate_with_new

                #validate_children_in

                /// `validate` and the children this record would be saved with, checked against
                /// their relations' `validate` and `size(..)` (`valid?` with
                /// `validates_associated` / `validates_size_of`).
                pub fn validate_children(
                    &self,
                    children: impl #p::ChildCheck,
                ) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    let mut errors = self.validate().err().unwrap_or_default();
                    errors.children(children);
                    if errors.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(errors)
                    }
                }

                /// Insert the row without reading it back: the number of rows
                /// inserted, which is 1.
                pub async fn insert<E>(self, db: &E) -> #p::Result<u64>
                where
                    #(#bounds,)*
                    E: #p::Executor + #p::Suits<<#model as #p::Model>::Write>,
                {
                    #p::insert_only::<#model, E>(Self::__generated(self.values), db).await
                }
            }

            impl<#(#slots,)*> #p::NewRow<#model> for #new_shape<(#(#slots,)*)>
            where
                #(#bounds,)*
            {
                fn __values(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::__generated(self.values)
                }
            }

            impl<#(#slots,)*> #p::Valid for #new_shape<(#(#slots,)*)>
            where
                #(#bounds,)*
            {
                type Model = #model;
                fn check(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&Self::__generated(self.values.clone()))
                }
                fn check_in(&self, context: ::core::option::Option<#p::ContextName>) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #shape_check_in
                }
            }

            #record_valid

            impl<__State> #p::PartialRow<#model> for #new_shape<__State> {
                fn __partial(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::__generated(self.values)
                }
            }
        }
    }

    /// `NewPost`: one public field per insertable column, the plain-struct form of the create
    /// shape (`Post::create(NewPost { title, ..Default::default() }, db)`). A column the insert
    /// needs is `T`; a nullable, defaulted, generated or `#[param(skip)]` one is `Option<T>`.
    pub(crate) fn new_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let (vis, model, draft) = (self.vis, self.model, &self.new_shape);
        let name = format_ident!("New{}", self.model_name);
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
                binds.push(
                    quote!(#p::put(&mut __v, #column, ::core::option::Option::Some(&self.#ident));),
                );
                bounds.push(quote!(#ty: ::core::default::Default));
            } else {
                fields.push(quote!(pub #ident: ::core::option::Option<#ty>,));
                reads.push(match field.param_skip {
                    true => quote!(#ident: ::core::option::Option::None,),
                    false => quote!(#ident: __m.opt(#key)?,),
                });
                binds.push(quote!(#p::put(&mut __v, #column, self.#ident.as_ref());));
            }
            if !field.param_skip {
                de_bounds.push(ty);
            }
        }
        let de = self.de_impl(&name, &reads, &de_bounds);
        quote! {
            /// The columns of a new row (Rails `Post.new(title: ..)`): `Post::create(NewPost { .. }, db)`,
            /// or deserialized from request params. `validate` checks the model's rules without the database.
            #[allow(dead_code)]
            #vis struct #name { #(#fields)* }
            #de
            impl ::core::default::Default for #name where #(for<'__d> #bounds,)* {
                fn default() -> Self {
                    Self { #(#idents: ::core::default::Default::default(),)* }
                }
            }
            impl #name {
                fn __binds(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut __v = ::std::vec::Vec::new();
                    #(#binds)*
                    __v
                }
                /// Whether the row passes the model's `#[validate]` rules, without writing
                /// (Rails `valid?` on a new record). Uniqueness is checked by `create`.
                pub fn validate(&self) -> ::core::result::Result<(), #krate::error::ValidationErrors> {
                    #p::validate_new::<#model>(&#draft::<()>::__generated(self.__binds()))
                }
            }
            impl #p::NewRow<#model> for #name {
                fn __values(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    #draft::<()>::__generated(self.__binds())
                }
            }
            impl #p::PartialRow<#model> for #name {
                fn __partial(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    #draft::<()>::__generated(self.__binds())
                }
            }
            impl #p::NewRecord<#model> for #name {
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
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        quote! {
            impl<'de> #p::serde::Deserialize<'de> for #name where #(for<'__d> #types: #p::serde::de::DeserializeOwned,)* {
                fn deserialize<__D: #p::serde::Deserializer<'de>>(__d: __D) -> ::core::result::Result<Self, __D::Error> {
                    let mut __m = #p::DeMap::read(__d)?;
                    ::core::result::Result::Ok(Self { #(#reads)* })
                }
            }
        }
    }

    /// `PostChanges`: one `Option` per settable column, the plain-struct form of an update
    /// (`post.update(PostChanges { title: Some(..), ..Default::default() }, db)`). `None` leaves
    /// the column alone; a nullable column is `Option<Option<T>>`, so `Some(None)` writes NULL.
    pub(crate) fn changes_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let (vis, model) = (self.vis, self.model);
        let name = format_ident!("{}Changes", self.model_name);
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
            let (ty_full, read, put) = match null {
                true => (
                    quote!(::core::option::Option<#ty>),
                    quote!(__m.given(#key)?),
                    quote!(#p::put_null),
                ),
                false => (quote!(#ty), quote!(__m.opt(#key)?), quote!(#p::put)),
            };
            fields.push(quote!(pub #ident: ::core::option::Option<#ty_full>,));
            reads.push(match field.param_skip {
                true => quote!(#ident: ::core::option::Option::None,),
                false => quote!(#ident: #read,),
            });
            sets.push(quote!(#put(&mut __v, #column, self.#ident.as_ref());));
            if !field.param_skip {
                bounds.push(ty);
            }
        }
        let de = self.de_impl(&name, &reads, &bounds);
        quote! {
            /// The columns an update sets (Rails `post.update(title: ..)`): `post.update(PostChanges { .. }, db)`,
            /// or deserialized from PATCH params. A `None` field is left as it is.
            #[allow(dead_code)]
            #[derive(::core::default::Default)]
            #vis struct #name { #(#fields)* }
            #de
            impl #p::ChangeRow<#model> for #name {
                fn __sets(self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut __v = ::std::vec::Vec::new();
                    #(#sets)*
                    __v
                }
            }
        }
    }

    // -- PostParams ------------------------------------------------------------

    /// `<Model>Params`: the serde shape one nested record arrives in (D124).
    pub(crate) fn params_struct(&self) -> Tokens {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let root_text = krate.to_string().replace(' ', "");
        let serde_crate = format!("{root_text}::__private::serde");
        let nested_nullable = format!("{root_text}::__private::nested_nullable");
        let nested_key = format!("{root_text}::__private::nested_key");
        let nested_flag = format!("{root_text}::__private::nested_flag");
        let vis = self.vis;
        let model = self.model;
        let name = format_ident!("{}Params", self.model_name);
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
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(::core::option::Option::Some(value.into()));
                        self
                    }
                });
                if transient {
                    assigns.push(quote! {
                        if let ::core::option::Option::Some(v) = &params.#ident {
                            record.#ident = v.clone();
                        }
                    });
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
                    pub fn #ident(mut self, value: impl ::core::convert::Into<#ty>) -> Self {
                        self.#ident = ::core::option::Option::Some(value.into());
                        self
                    }
                });
                if transient {
                    assigns.push(quote! {
                        if let ::core::option::Option::Some(v) = &params.#ident {
                            record.#ident = v.clone();
                        }
                    });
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
                fn __validate_children(
                    params: &Self::Params,
                    errors: &mut #p::ValidationErrors,
                ) {
                    #(#child_checks)*
                }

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
        quote! {
            /// One nested record as it arrives from a form or JSON: its `id` (an existing
            /// record), `_destroy`, and the columns to set. Unknown keys are an error.
            #[derive(::core::clone::Clone, ::core::fmt::Debug, ::core::default::Default, ::core::cmp::PartialEq, #p::serde::Deserialize)]
            #[serde(crate = #serde_crate, deny_unknown_fields)]
            #vis struct #name {
                #[serde(default, deserialize_with = #nested_key)]
                pub id: ::core::option::Option<#key_ty>,
                #[serde(default, rename = "_destroy", deserialize_with = #nested_flag)]
                pub destroy: ::core::option::Option<bool>,
                #(#fields)*
                #(#child_fields)*
            }

            impl #name {
                /// An empty record: `new()` adds a record, `.id(..)` names an existing one.
                #[must_use]
                pub fn new() -> Self {
                    ::core::default::Default::default()
                }

                /// The existing record these attributes are for.
                #[must_use]
                pub fn id(mut self, id: impl ::core::convert::Into<#key_ty>) -> Self {
                    self.id = ::core::option::Option::Some(id.into());
                    self
                }

                /// Mark the record for destruction (`_destroy`).
                #[must_use]
                pub fn destroy(mut self) -> Self {
                    self.destroy = ::core::option::Option::Some(true);
                    self
                }

                #(#setters)*
                #(#child_setters)*
            }

            impl #p::NestedParams for #name {
                fn __id(&self) -> ::core::option::Option<#p::Bind> {
                    self.id.as_ref().map(#p::SqlType::to_bind)
                }

                fn __destroy(&self) -> bool {
                    self.destroy.unwrap_or(false)
                }

                fn __values(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    let mut out = ::std::vec::Vec::new();
                    #(#values)*
                    out
                }
            }

            impl #p::NestedModel for #model {
                type Params = #name;
                #children_fn

                fn __assign_transients(params: &Self::Params, record: &mut Self) {
                    let _ = (&params, &record);
                    #(#assigns)*
                }
            }
        }
    }

    // -- PostChanges -----------------------------------------------------------
}
