//! Pieces of the `Model` impl (callbacks, validation, counter caches, touches) and the relation traits of the model module.

use crate::{
    composite_fk_key, format_ident, quote, quote_spanned, FieldInfo, FieldKind, Generator, Ident,
    IdentExt, RelationKind, Spanned, Tokens, Type,
};

impl Generator<'_> {
    /// The `#[model(callbacks)]` hooks: the chain the application's `Callbacks` implementation runs on each write.
    pub(crate) fn callback_items(&self) -> Option<Tokens> {
        let p = &self.private;
        let model = self.model;
        self.callbacks.then(|| {
            quote! {
                const HOOKED: bool = true;
                #[inline]
                fn __chain() -> ::core::option::Option<&'static #p::Chain<Self>> {
                    static CHAIN: ::std::sync::OnceLock<#p::Chain<#model>> = ::std::sync::OnceLock::new();
                    ::core::option::Option::Some(CHAIN.get_or_init(|| {
                        let mut chain = #p::Chain::new();
                        <Self as #p::Callbacks>::callbacks(&mut chain);
                        chain
                    }))
                }
                #[inline]
                fn __before_create(new: &mut #p::Draft<'_, Self>) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_create(new)
                }
                #[inline]
                fn __before_update(changes: &mut #p::Draft<'_, Self>) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_update(changes)
                }
                #[inline]
                fn __before_write_in<E: #p::Primary>(
                    draft: &mut #p::Draft<'_, Self>,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_save_in(draft, op, db)
                }
                #[inline]
                fn __before_delete(&self) -> #p::Result<()> {
                    <Self as #p::Callbacks>::before_destroy(self)
                }
                #[inline]
                fn __before_delete_in<E: #p::Primary>(
                    &self,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_destroy_in(self, db)
                }
                #[inline]
                fn __after_write<E: #p::Executor>(
                    &self,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_write(self, op, db)
                }
                #[inline]
                fn __after_write_in<E: #p::Primary + #p::Lockable>(
                    &self,
                    op: #p::Op,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_write_in(self, op, db)
                }
                #[inline]
                fn __before_commit_in(
                    &self,
                    op: #p::Op,
                    db: &#p::Transaction<'_>,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::before_commit_in(self, op, db)
                }
                #[inline]
                fn __after_commit_in(
                    &self,
                    op: #p::Op,
                    db: &#p::Db,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    <Self as #p::Callbacks>::after_commit_in(self, op, db)
                }
                #[inline]
                fn __before_commit(&self, op: #p::Op) -> #p::Result<()> {
                    if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__before_committed(self, op)?;
                    }
                    ::core::result::Result::Ok(())
                }
                #[inline]
                fn __after_commit(&self, op: #p::Op, in_order: bool) -> #p::Result<()> {
                    if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__committed(self, op, in_order)?;
                    }
                    <Self as #p::Callbacks>::after_commit(self, op);
                    ::core::result::Result::Ok(())
                }
                #[inline]
                fn __after_rollback(&self, op: #p::Op, in_order: bool) -> #p::Result<()> {
                    let chained = if let ::core::option::Option::Some(chain) = <Self as #p::Model>::__chain() {
                        chain.__rolled_back(self, op, in_order)
                    } else {
                        ::core::result::Result::Ok(())
                    };
                    <Self as #p::Callbacks>::after_rollback(self, op);
                    chained
                }
            }
        })
    }

    /// `Model::REQUIRED_AS`: a key column of a `belongs_to` is reported as the parent that `must exist`, a
    /// digest column as its password. A column of several relations goes with the one it is the whole key of.
    pub(crate) fn required_as(&self) -> Vec<Tokens> {
        let parents = |whole: bool| {
            self.relations
                .iter()
                .filter(|r| r.kind == RelationKind::BelongsTo)
                .filter(move |r| r.foreign_key_rest.is_empty() == whole)
        };
        self.fields
            .iter()
            .filter(|f| f.required())
            .filter_map(|f| {
                if let FieldKind::Morph(morph) = &f.kind {
                    let name = f.ident.unraw().to_string();
                    let (column, _) = morph.columns(&name);
                    return Some(quote!((#column, #name, true)));
                }
                let column = &f.column;
                if let Some(decl) = self.secure.iter().find(|decl| decl.digest() == f.ident) {
                    let name = decl.attribute.to_string();
                    return Some(quote!((#column, #name, false)));
                }
                let relation = parents(true).chain(parents(false)).find(|r| {
                    let key = r
                        .foreign_key
                        .clone()
                        .unwrap_or_else(|| format_ident!("{}_id", r.name.unraw()));
                    key == f.ident || r.foreign_key_rest.contains(&f.ident)
                })?;
                let name = relation.name.to_string();
                Some(quote!((#column, #name, true)))
            })
            .collect()
    }

    /// `#[polymorphic(.., required)]`: the check that the row the field's reference names exists.
    fn morph_required(&self, field: &FieldInfo) -> Option<Tokens> {
        let krate = &self.krate;
        let p = &self.private;
        let FieldKind::Morph(morph) = &field.kind else {
            return None;
        };
        let always_flag = morph.required?;
        let (type_column, key_column) = morph.columns(&field.ident.unraw().to_string());
        let name = field.ident.unraw().to_string();
        let arms = morph.targets.iter().map(|target| {
            let (ty, stored) = (&target.ty, &target.stored);
            quote! {
                #stored => #p::parent_missing::<Self, #ty, _>(
                    __d,
                    __db,
                    &[#key_column],
                    &[#type_column],
                    #always_flag,
                    ::core::option::Option::None,
                )
                .await?,
            }
        });
        Some(quote! {
            let __missing = match __d.__effective(#type_column) {
                ::core::option::Option::Some(#p::Bind::Text(__kind)) => match __kind.as_str() {
                    #(#arms)*
                    _ => true,
                },
                _ => true,
            };
            if __missing {
                __e.add_kind_named(#name, #krate::error::ErrorKind::Required);
            }
        })
    }

    /// `Model::__validate` and its query-time half, from the fields' `#[validate(..)]` rules; `None` for a model without rules.
    pub(crate) fn validation_items(&self) -> Option<Tokens> {
        let krate = &self.krate;
        let p = &self.private;
        self.has_rules().then(|| {
            let ctx_enum = self.context_enum_name();
            let blocks_of = |query: bool| -> Vec<Tokens> {
                self.fields
                    .iter()
                    .chain(self.transients.iter())
                    .filter(|f| f.rules.iter().any(|r| r.query == query))
                    .map(|f| {
                        let ident = &f.ident;
                        // `confirmation` also runs when the write sets only the confirmation: its block
                        // is entered for either, and each other rule keeps its own gate.
                        let also: Vec<&Ident> =
                            f.rules.iter().filter_map(|r| r.also.as_ref()).collect();
                        let rules = f.rules.iter().filter(|r| r.query == query).map(|r| {
                            let stmt = r.in_context(p, &ctx_enum);
                            if !also.is_empty() && r.also.is_none() && !query {
                                quote! { if __d.__applies(Self::#ident) { #stmt } }
                            } else {
                                stmt
                            }
                        });
                        // A query rule gates itself: `unique` also looks at its scope columns
                        // and at an unchanged NULL.
                        let applies = if query {
                            quote!(true)
                        } else {
                            quote!(__d.__applies(Self::#ident) #(|| __d.__applies(Self::#also))*)
                        };
                        quote! {
                            if #applies {
                                let __value = __d.get(Self::#ident);
                                let __v = __value.as_ref();
                                let _ = __v;
                                #(#rules)*
                            }
                        }
                    })
                    .collect()
            };
            // Every rule of a field in declaration order, the sync ones gated by `__applies` and the query ones
            // gating themselves: the order Rails lists errors in. A `#[polymorphic(.., required)]` check stands
            // at its field.
            let ordered_field_blocks: Vec<Tokens> = self
                .fields
                .iter()
                .chain(self.transients.iter())
                .map(|f| {
                    let morph = self.morph_required(f);
                    if f.rules.is_empty() {
                        return quote!(#morph);
                    }
                    let ident = &f.ident;
                    let rules = f.rules.iter().map(|r| {
                        let body = r.in_context(p, &ctx_enum);
                        if r.query {
                            body
                        } else {
                            let also = r.also.iter();
                            quote! { if __d.__applies(Self::#ident) #(|| __d.__applies(Self::#also))* { #body } }
                        }
                    });
                    quote! {
                        #morph
                        {
                            let __value = __d.get(Self::#ident);
                            let __v = __value.as_ref();
                            let _ = __v;
                            #(#rules)*
                        }
                    }
                })
                .collect();
            let rule_infos: Vec<Tokens> = self
                .fields
                .iter()
                .flat_map(|f| f.rules.iter().map(move |r| (&f.column, r)))
                .map(|(column, rule)| {
                    let name = &rule.name;
                    let options = rule
                        .options
                        .iter()
                        .map(|(option, value)| quote!((#option, #value)));
                    quote!(#krate::validate::RuleInfo { column: #column, rule: #name, options: &[#(#options),*] })
                })
                .collect();
            let mut sync_blocks = blocks_of(false);
            let sync_field_blocks = sync_blocks.len();
            // Model-level validators: after the field rules, in the order written.
            for check in &self.validators {
                let with = &check.with;
                // Not of the expression's span: written inside a macro, that one does not see it.
                let seen = quote!(&__v);
                let call_validator = quote_spanned! { with.span() =>
                    #p::ModelValidator::<Self>::validate(&#with, #seen);
                };
                let mut gates = Vec::new();
                if !check.contexts.is_empty() {
                    let masks = check
                        .contexts
                        .iter()
                        .map(|c| quote!(| #p::ValidationContext::mask(#ctx_enum::#c)));
                    gates.push(quote!(__d.__in_context(0u64 #(#masks)*)));
                }
                for (negate, value) in &check.gates {
                    match crate::rule_options::conditions(&quote!(#krate), value) {
                        Ok(calls) if *negate => {
                            gates.extend(calls.iter().map(|call| quote!(!#call)));
                        }
                        Ok(calls) => gates.extend(calls),
                        Err(error) => gates.push(error.to_compile_error()),
                    }
                }
                let call = quote! {
                    {
                        let __v = #p::Validator::new(__d);
                        #call_validator
                        __v.finish(__e);
                    }
                };
                sync_blocks.push(if gates.is_empty() {
                    call
                } else {
                    quote! { if #(#gates)&&* #call }
                });
            }
            sync_blocks.extend(self.secure_rules());
            // `belongs_to .. required`: the parent exists, checked with the other query rules. The attributes
            // stand above the fields, as Rails' `belongs_to` lines stand above its `validates`.
            let mut parent_blocks: Vec<Tokens> = Vec::new();
            for r in self.relations.iter().filter(|r| r.required.is_some()) {
                let always = r.required == Some(true);
                let target = &r.target;
                let name = r.name.to_string();
                // The implicit key of `belongs_to(org: Org)` is `org_id`, as everywhere else it is read.
                let mut columns: Vec<Ident> = vec![r
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", r.name.unraw()))];
                columns.extend(r.foreign_key_rest.iter().cloned());
                let scope = r.scope.as_ref().map_or_else(
                    || quote! { ::core::option::Option::None },
                    |scope| {
                        quote! { ::core::option::Option::Some({
                            let __s: fn(#p::Query<#target>) -> #p::Query<#target> = #scope;
                            __s
                        }) }
                    },
                );
                parent_blocks.push(quote! {
                    if #p::parent_missing::<Self, #target, _>(
                        __d,
                        __db,
                        &[#(#krate::validate::column_name(Self::#columns)),*],
                        &[],
                        #always,
                        #scope,
                    )
                    .await?
                    {
                        __e.add_kind_named(#name, #krate::error::ErrorKind::Required);
                    }
                });
            }
            let query_blocks: Vec<Tokens> = parent_blocks
                .iter()
                .cloned()
                .chain(blocks_of(true))
                .chain(self.fields.iter().filter_map(|f| self.morph_required(f)))
                .collect();
            // The parent checks, the field rules in declaration order, then the model-level validators.
            let ordered_blocks: Vec<Tokens> = parent_blocks
                .iter()
                .chain(ordered_field_blocks.iter())
                .chain(sync_blocks[sync_field_blocks..].iter())
                .cloned()
                .collect();
            let queries = (!query_blocks.is_empty()).then(|| {
                quote! {
                    #[inline]
                    fn __validate_ordered<E: #p::Executor>(
                        __d: &#p::Draft<'_, Self>,
                        __db: &E,
                        __e: &mut #krate::error::ValidationErrors,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#ordered_blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                    const QUERY_RULES: bool = true;
                    #[inline]
                    fn __validate_queries<E: #p::Executor>(
                        __d: &#p::Draft<'_, Self>,
                        __db: &E,
                        __e: &mut #krate::error::ValidationErrors,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#query_blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                }
            });
            let present: Vec<String> = self
                .relations
                .iter()
                .filter(|r| r.presence)
                .map(|r| r.name.to_string())
                .collect();
            let required_one: Vec<String> = self
                .relations
                .iter()
                .filter(|r| r.required_one)
                .map(|r| r.name.to_string())
                .collect();
            quote! {
                const VALIDATED: bool = true;
                const PRESENT_RELATIONS: &'static [&'static str] = &[#(#present),*];
                const REQUIRED_RELATIONS: &'static [&'static str] = &[#(#required_one),*];
                const RULES: &'static [#krate::validate::RuleInfo] = &[#(#rule_infos),*];
                #[inline]
                fn __validate(
                    __d: &#p::Draft<'_, Self>,
                    __e: &mut #krate::error::ValidationErrors,
                ) {
                    #(#sync_blocks)*
                }
                #queries
            }
        })
    }

    /// The `counter_cache` arms of the record's `belongs_to` relations: the parent counters a write moves (`Model::__count_parents`).
    pub(crate) fn counter_cache_items(&self) -> Vec<Tokens> {
        let p = &self.private;
        self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind != RelationKind::BelongsTo {
                    return None;
                }
                let column = relation.counter_cache.as_ref()?;
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let target = &relation.target;
                let touch_cols = if relation.touch {
                    relation.touch_column.as_ref().map_or_else(|| quote! { &[] }, |col| quote! { &[#p::column_name(<#target>::#col)] })
                } else {
                    quote! { &[] }
                };
                let merged = relation.touch;
                if !relation.foreign_key_rest.is_empty() {
                    let new = composite_fk_key(p, relation, &quote!(self));
                    let was = composite_fk_key(p, relation, &quote!(__old));
                    return Some(quote! {
                        {
                            let __column = #p::counter_column::<#target, _>(<#target>::#column);
                            let __new = #new;
                            match (__delta, __old) {
                                (0, ::core::option::Option::Some(__old)) => {
                                    let __was = #was;
                                    if __was != __new {
                                        #p::count_parent::<#target, _>(__column, __was, -1, db).await?;
                                        #p::count_parent::<#target, _>(__column, __new, 1, db).await?;
                                    }
                                }
                                (0, ::core::option::Option::None) => {}
                                (__sign, _) => {
                                    #p::count_parent::<#target, _>(__column, __new, i64::from(__sign), db).await?;
                                }
                            }
                        }
                    });
                }
                if let Some(pk) = &relation.primary_key {
                    let fty = self.fields.iter().find(|f| f.ident == fk).map(|f| f.ty.clone())?;
                    return Some(quote! {
                        {
                            let __column = #p::counter_column::<#target, _>(<#target>::#column);
                            let __key = #p::column_name(<#target>::#pk);
                            let __new = #p::KeyField::<#fty>::key_option(&self.#fk);
                            let __count_on = |__k: ::core::option::Option<#fty>, __d: i64| async move {
                                if __merge && #merged {
                                    #p::count_parent_on_touch::<#target, #fty, _>(__column, __key, __k, __d, #touch_cols, db).await
                                } else {
                                    #p::count_parent_on::<#target, #fty, _>(__column, __key, __k, __d, db).await
                                }
                            };
                            match (__delta, __old) {
                                (0, ::core::option::Option::Some(__old)) => {
                                    let __was = #p::KeyField::<#fty>::key_option(&__old.#fk);
                                    if __was != __new {
                                        __count_on(__was, -1).await?;
                                        __count_on(__new, 1).await?;
                                    }
                                }
                                (0, ::core::option::Option::None) => {}
                                (__sign, _) => {
                                    __count_on(__new, i64::from(__sign)).await?;
                                }
                            }
                        }
                    });
                }
                Some(quote! {
                    {
                        let __column = #p::counter_column::<#target, _>(<#target>::#column);
                        let __new = #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk);
                        let __count = |__k: ::core::option::Option<<#target as #p::Keyed>::Key>, __d: i64| async move {
                            if __merge && #merged {
                                #p::count_parent_touch::<#target, _>(__column, __k, __d, #touch_cols, db).await
                            } else {
                                #p::count_parent::<#target, _>(__column, __k, __d, db).await
                            }
                        };
                        match (__delta, __old) {
                            (0, ::core::option::Option::Some(__old)) => {
                                let __was = #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&__old.#fk);
                                if __was != __new {
                                    __count(__was, -1).await?;
                                    __count(__new, 1).await?;
                                }
                            }
                            (0, ::core::option::Option::None) => {}
                            (__sign, _) => {
                                __count(__new, i64::from(__sign)).await?;
                            }
                        }
                    }
                })
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[polymorphic(.., counter_cache = col)]`: the count column every target shares.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                let column = morph.counter_cache.as_ref()?;
                let ident = &field.ident;
                let key_enum = &morph.key_enum;
                let morph_touch = morph.touch;
                let touch_columns = &morph.touch_columns;
                let arms = |delta: Tokens| {
                    morph
                        .targets
                        .iter()
                        .map(|target| {
                            let (variant, ty) = (&target.variant, &target.ty);
                            quote! {
                                #key_enum::#variant(__id) => {
                                    if __merge && #morph_touch {
                                        #p::count_parent_touch::<#ty, _>(
                                            #p::counter_column::<#ty, _>(<#ty>::#column),
                                            ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                            #delta,
                                            &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                            db,
                                        )
                                        .await?;
                                    } else {
                                        #p::count_parent::<#ty, _>(
                                            #p::counter_column::<#ty, _>(<#ty>::#column),
                                            ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                            #delta,
                                            db,
                                        )
                                        .await?;
                                    }
                                }
                            }
                        })
                        .collect::<Vec<_>>()
                };
                let (down, up, signed) = (arms(quote!(-1)), arms(quote!(1)), arms(quote!(i64::from(__sign))));
                let (current, previous) = if field.nullable {
                    (quote!(self.#ident.as_ref()), quote!(__old.#ident.as_ref()))
                } else {
                    (
                        quote!(::core::option::Option::Some(&self.#ident)),
                        quote!(::core::option::Option::Some(&__old.#ident)),
                    )
                };
                Some(quote! {
                    match (__delta, __old) {
                        (0, ::core::option::Option::Some(__old)) => {
                            if __old.#ident != self.#ident {
                                if let ::core::option::Option::Some(__was) = #previous {
                                    match __was {
                                        #(#down)*
                                    }
                                }
                                if let ::core::option::Option::Some(__now) = #current {
                                    match __now {
                                        #(#up)*
                                    }
                                }
                            }
                        }
                        (0, ::core::option::Option::None) => {}
                        (__sign, _) => {
                            if let ::core::option::Option::Some(__now) = #current {
                                match __now {
                                    #(#signed)*
                                }
                            }
                        }
                    }
                })
            }))
            .collect::<Vec<_>>()
    }

    /// The `touch` arms of the record's `belongs_to` relations: the parents a write stamps (`Model::__touch_parents`).
    pub(crate) fn touch_parent_items(&self) -> Vec<Tokens> {
        let p = &self.private;
        self
            .relations
            .iter()
            .filter(|r| r.touch)
            .map(|relation| {
                // A relation with `touch` and `counter_cache`: the counter `UPDATE` carries
                // the stamp, so this touch runs only for a write that moves no counter.
                let merged = relation.kind == RelationKind::BelongsTo
                    && relation.counter_cache.is_some()
                    && relation.foreign_key_rest.is_empty();
                let fk_of = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let moved = if !merged {
                    quote!(false)
                } else if let Some(fty) = relation
                    .primary_key
                    .as_ref()
                    .and_then(|_| self.fields.iter().find(|f| f.ident == fk_of).map(|f| f.ty.clone()))
                {
                    quote! {
                        __old.is_some_and(|old| {
                            #p::KeyField::<#fty>::key_option(&old.#fk_of) != #p::KeyField::<#fty>::key_option(&self.#fk_of)
                        })
                    }
                } else {
                    let target = &relation.target;
                    quote! {
                        __old.is_some_and(|old| {
                            #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&old.#fk_of)
                                != #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk_of)
                        })
                    }
                };
                let body = (|| -> Tokens {
                if relation.kind != RelationKind::BelongsTo {
                    let (module, rname) = (&self.module, &relation.name);
                    return quote! {
                        db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                        #p::touch_children::<#module::#rname, _>(self, db).await?;
                    };
                }
                let fk = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let target = &relation.target;
                let (module, rname) = (&self.module, &relation.name);
                if !relation.foreign_key_rest.is_empty() {
                    let new = composite_fk_key(p, relation, &quote!(self));
                    let old = composite_fk_key(p, relation, &quote!(old));
                    return quote! {
                        db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                        #p::touch_parent::<#target, _>(
                            #p::touch_condition::<#module::#rname>(self),
                            #new,
                            __old.and_then(|old| #old),
                            db,
                        )
                        .await?;
                    };
                }
                if let Some(pk) = &relation.primary_key {
                    let fty = self.fields.iter().find(|f| f.ident == fk).map(|f| f.ty.clone());
                    if let Some(fty) = fty {
                        return quote! {
                            db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                            #p::touch_parent_on::<#target, #fty, _>(
                                #p::column_name(<#target>::#pk),
                                #p::touch_condition::<#module::#rname>(self),
                                #p::KeyField::<#fty>::key_option(&self.#fk),
                                __old.and_then(|old| #p::KeyField::<#fty>::key_option(&old.#fk)),
                                db,
                            )
                            .await?;
                        };
                    }
                }
                let named = relation.touch_column.as_ref().map(|col| {
                    quote! { &[#p::column_name(<#target>::#col)] }
                });
                let named = named.unwrap_or_else(|| quote! { &[] });
                quote! {
                    db.__report(&#p::uses_of_type::<#module::#rname>(#p::UseContext::Touch))?;
                    #p::touch_parent_cols::<#target, _>(
                        #named,
                        #p::touch_condition::<#module::#rname>(self),
                        #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&self.#fk),
                        __old.and_then(|old| {
                            #p::KeyField::<<#target as #p::Keyed>::Key>::key_option(&old.#fk)
                        }),
                        db,
                    )
                    .await?;
                }
                })();
                if merged {
                    quote! { if !(__counted || #moved) { #body } }
                } else {
                    body
                }
            })
            .chain(self.fields.iter().filter_map(|field| {
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                if !morph.touch {
                    return None;
                }
                let ident = &field.ident;
                let key_enum = &morph.key_enum;
                // The reference as `Option<&Key>` of this row and of the stored one.
                let (current, previous) = if field.nullable {
                    (quote!(self.#ident.as_ref()), quote!(__old.and_then(|old| old.#ident.as_ref())))
                } else {
                    (
                        quote!(::core::option::Option::Some(&self.#ident)),
                        quote!(__old.map(|old| &old.#ident)),
                    )
                };
                let touch_columns = &morph.touch_columns;
                let touched = morph.targets.iter().map(|target| {
                    let (variant, ty) = (&target.variant, &target.ty);
                    quote! {
                        ::core::option::Option::Some(#key_enum::#variant(__id)) => {
                            let __was = match __previous {
                                ::core::option::Option::Some(#key_enum::#variant(__was)) => {
                                    ::core::option::Option::Some(::core::clone::Clone::clone(__was))
                                }
                                _ => ::core::option::Option::None,
                            };
                            #p::touch_parent_cols::<#ty, _>(
                                &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                ::core::option::Option::None,
                                ::core::option::Option::Some(::core::clone::Clone::clone(__id)),
                                __was,
                                db,
                            )
                            .await?;
                        }
                    }
                });
                let moved = morph.targets.iter().map(|target| {
                    let (variant, ty) = (&target.variant, &target.ty);
                    quote! {
                        ::core::option::Option::Some(#key_enum::#variant(__was))
                            if !::core::matches!(__current, ::core::option::Option::Some(#key_enum::#variant(_))) =>
                        {
                            #p::touch_parent_cols::<#ty, _>(
                                &[#(#p::column_name(<#ty>::#touch_columns)),*],
                                ::core::option::Option::None,
                                ::core::option::Option::None,
                                ::core::option::Option::Some(::core::clone::Clone::clone(__was)),
                                db,
                            )
                            .await?;
                        }
                    }
                });
                let body = quote! {
                    {
                        let __current = #current;
                        let __previous = #previous;
                        match __current {
                            #(#touched)*
                            _ => {}
                        }
                        match __previous {
                            #(#moved)*
                            _ => {}
                        }
                    }
                };
                Some(if morph.counter_cache.is_some() {
                    quote! {
                        if !(__counted || __old.is_some_and(|old| old.#ident != self.#ident)) { #body }
                    }
                } else {
                    body
                })
            }))
            .collect::<Vec<_>>()
    }

    // -- mod post: markers ------------------------------------------------

    /// The accessor trait of `Query::with_count(Model::name)`: implemented for load lists that
    /// hold the count of the relation, and the serialized `<name>_count` field.
    pub(crate) fn count_trait(&self, name: &Ident) -> Tokens {
        let p = &self.private;
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let has = format_ident!("__count_{}", name.unraw());
        let message = format!(
            "the count of `{module}::{}` is not loaded; add `.with_count({model_name}::{})` to the query",
            name.unraw(),
            name.unraw(),
        );
        let label = format!("`{}` was not counted with `.with_count(..)`", name.unraw());
        let key = format!("{}_count", name.unraw());
        // A model with a column of that name already serializes it (a counter cache).
        let taken = self.fields.iter().any(|f| f.ident.unraw() == key);
        let serialize = quote! {
            #[inline]
            fn __ser<S: #p::serde::ser::SerializeMap>(
                __value: &<Self as #p::Load<#model>>::Value,
                map: &mut S,
            ) -> ::core::result::Result<(), S::Error> {
                // An alias (`with_count_as`) names its own key; the default is the
                // relation's `<name>_count`, unless a column of that name is there already.
                if !<A as #p::CountName>::ALIASED && #taken {
                    return ::core::result::Result::Ok(());
                }
                map.serialize_entry(<A as #p::CountName>::key(#key), __value)
            }
        };
        quote! {
            impl<A: #p::CountName> #p::SerHead<#model> for #p::WithCount<#name, A> {
                #serialize
            }

            #[doc(hidden)]
            #[diagnostic::on_unimplemented(message = #message, label = #label)]
            pub trait #has<I>: #p::LoadSet<#model> {
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64;
            }

            impl<T> #has<#p::Here> for (#p::WithCount<#name, ()>, T)
            where
                T: #p::LoadSet<#model>,
            {
                #[inline]
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64 {
                    __values.0
                }
            }

            #[diagnostic::do_not_recommend]
            impl<I, H, T> #has<#p::There<I>> for (H, T)
            where
                H: #p::Load<#model>,
                T: #has<I>,
            {
                #[inline]
                fn __count(__values: &<Self as #p::LoadSet<#model>>::Values) -> i64 {
                    <T as #has<I>>::__count(&__values.1)
                }
            }
        }
    }

    /// The accessor for a relation that was filled from the other side (`inverse_of`).
    pub(crate) fn seeded_trait(&self, name: &Ident, target: &Type, card: &Tokens) -> Tokens {
        let p = &self.private;
        let has = format_ident!("__has_{}", name.unraw());
        let model = self.model;
        quote! {
            impl<T> #has<#p::Here> for (#p::Seeded<#name>, T)
            where
                T: #p::LoadSet<#model>,
            {
                type Item = #target;
                #[inline]
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                    &__values.0
                }
            }
        }
    }

    /// The trait behind one loaded-relation accessor: implemented for load lists that
    /// contain the relation, wherever it sits in the list.
    pub(crate) fn has_trait(
        &self,
        name: &Ident,
        head: &Tokens,
        head_bounds: &Tokens,
        loader_bounds: &Tokens,
        card: &Tokens,
        item: &Tokens,
    ) -> Tokens {
        let p = &self.private;
        let model = self.model;
        let model_name = &self.model_name;
        let module = &self.module;
        let has = format_ident!("__has_{}", name.unraw());
        let message = format!(
            "relation `{module}::{}` is not loaded; add `.includes({model_name}::{})` to the query",
            name.unraw(),
            name.unraw(),
        );
        let label = format!("`{}` was not asked for with `.includes(..)`", name.unraw());
        let is_include = head.to_string().contains("Include");
        let (generics, loader_generics) = if is_include {
            (quote!(<N, T>), quote!(<N>))
        } else {
            (quote!(<T>), quote!())
        };
        let relation_text = name.unraw().to_string();
        let loader_where = if loader_bounds.is_empty() {
            quote!()
        } else {
            quote!(#loader_bounds,)
        };
        let ser_include = |ty: Tokens| {
            quote! {
                impl #loader_generics #p::SerHead<#model> for #ty
                where
                    #loader_where
                    #head: #p::Load<#model>,
                    <#head as #p::Load<#model>>::Value: #p::serde::Serialize,
                {
                    #[inline]
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        __value: &<Self as #p::Load<#model>>::Value,
                        __map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        __map.serialize_entry(#relation_text, __value)
                    }
                }
            }
        };
        let has_here = |ty: Tokens| {
            quote! {
                impl #generics #has<#p::Here> for (#ty, T)
                where
                    #head_bounds
                {
                    type Item = #item;
                    #[inline]
                    fn __get(
                        __values: &<Self as #p::LoadSet<#model>>::Values,
                    ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                        &__values.0
                    }
                }
            }
        };
        // A relation is a field named after it. A polymorphic reference's record enum is
        // not written (its loader is not generic, so it has no bound to wait on).
        let ser_head = if is_include {
            ser_include(quote!(#head))
        } else {
            quote! {
                impl #p::SerHead<#model> for #head {
                    #[inline]
                    fn __ser<S: #p::serde::ser::SerializeMap>(
                        _value: &<Self as #p::Load<#model>>::Value,
                        _map: &mut S,
                    ) -> ::core::result::Result<(), S::Error> {
                        ::core::result::Result::Ok(())
                    }
                }
            }
        };
        // The same relation joined into a parent's `eager_load` reads like an include.
        let nested_impls = is_include.then(|| has_here(quote!(#p::JoinedNested<#head>)));
        let head_here = has_here(quote!(#head));
        quote! {
            #ser_head

            #nested_impls

            #[doc(hidden)]
            #[diagnostic::on_unimplemented(message = #message, label = #label)]
            pub trait #has<I>: #p::LoadSet<#model> {
                type Item: ::core::clone::Clone + ::core::fmt::Debug + ::core::marker::Send + ::core::marker::Sync + 'static;
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item>;
            }

            #head_here

            #[diagnostic::do_not_recommend]
            impl<I, H, T> #has<#p::There<I>> for (H, T)
            where
                H: #p::Load<#model>,
                T: #has<I>,
            {
                type Item = <T as #has<I>>::Item;
                #[inline]
                fn __get(
                    __values: &<Self as #p::LoadSet<#model>>::Values,
                ) -> &<#card as #p::Cardinality>::Wrap<Self::Item> {
                    <T as #has<I>>::__get(&__values.1)
                }
            }
        }
    }
}
