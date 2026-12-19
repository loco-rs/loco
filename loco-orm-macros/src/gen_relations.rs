//! `Generator::relation_markers`: each relation's items in the model's module.

use crate::*;

impl<'a> Generator<'a> {
    /// The marker, constant and helper items of each relation in the model's module (`mod post`), pushed onto `items` and `decoys`.
    pub(crate) fn relation_markers(
        &self,
        items: &mut Vec<Tokens>,
        decoys: &mut Vec<Tokens>,
        checks: &mut Vec<Tokens>,
    ) -> Result<()> {
        let krate = &self.krate;
        let p = quote!(#krate::__private);
        let model = self.model;
        for relation in self.relations {
            let name = &relation.name;
            let target = &relation.target;
            let relation_name = name.to_string();
            decoys.push(quote! { pub enum #name {} });
            {
                let hash = rel_hash(&name.unraw().to_string());
                items.push(quote! {
                    impl #p::RelOf<#hash> for #model {
                        type Rel = #name;
                    }
                });
            }
            let mut nested = quote!();
            let mut link_items = quote!();
            let mut chain_fn = quote!();
            // `association_primary_key` (HB, D218): the target's key unless a `belongs_to`
            // names `primary_key = ..`; a `through` asks its source link.
            let mut assoc_pk = quote! {{
                #[allow(unused_imports)]
                use #p::{KeyProbe, ViaKeyed, ViaNone};
                (&KeyProbe::<#target>::new()).key_column()
            }};
            if relation.kind == RelationKind::BelongsTo
                && relation.through.is_none()
                && let Some(pk) = &relation.primary_key
            {
                assoc_pk = quote!(::core::option::Option::Some(#p::RelColumn::new(<#target as #p::Model>::TABLE, #p::column_name(<#target>::#pk))));
            }
            let (card, key, hops, source_key) = if let Some(through) = &relation.through {
                let hop_card = if relation.kind == RelationKind::HasMany {
                    quote!(#p::Many)
                } else {
                    quote!(#p::OptionalOne)
                };
                let source_name = relation
                    .source
                    .clone()
                    .unwrap_or_else(|| match relation.kind {
                        RelationKind::HasMany => {
                            format_ident!("{}", singular(&name.unraw().to_string()))
                        }
                        _ => name.clone(),
                    });
                let through_ty = quote!(<#through as #p::Relation>);
                link_items = quote! {
                    const LINK_OWNER_SCOPED: bool = #through_ty::OWNER_SCOPED;
                    fn link_owner_scope_ast(
                        __owner: &#model,
                    ) -> #p::LinkScope {
                        if #through_ty::OWNER_SCOPED {
                            #p::link_scope_ast::<#through>(__owner)
                        } else {
                            ::core::option::Option::None
                        }
                    }
                };
                let via = quote!(<#through_ty::Target>::#source_name);
                let (last, check) = if let Some(source_type) = &relation.source_type {
                    // A `#[polymorphic]` source reaches one row, so a `has_one` only needs
                    // its `through` to be single (T1).
                    let single = (relation.kind == RelationKind::HasOne)
                        .then(|| quote! { #p::check_single(#through); });
                    (
                        quote!(#p::morph_source_hop::<#source_type, _>(#via)),
                        quote!(#p::check_through_morph::<#target, _, _>(#through, #via); #single),
                    )
                } else {
                    let single = (relation.kind == RelationKind::HasOne).then(|| {
                        quote! { #p::check_single(#through); }
                    });
                    (
                        quote!(#p::hops_of(#via)),
                        quote!(#p::check_through::<#target, _, _>(#through, #via); #single),
                    )
                };
                nested = if relation.source_type.is_some() {
                    quote! {
                        fn nested_uses(
                            __outer: ::core::option::Option<#p::UseContext>,
                        ) -> ::std::vec::Vec<#p::AssociationUse> {
                            let __context = __outer.unwrap_or(#p::UseContext::Through {
                                association: #relation_name,
                                model: <#model as #p::Model>::NAME,
                            });
                            #p::uses_inside(#through, __context)
                        }
                    }
                } else {
                    quote! {
                        fn nested_uses(
                            __outer: ::core::option::Option<#p::UseContext>,
                        ) -> ::std::vec::Vec<#p::AssociationUse> {
                            let __context = __outer.unwrap_or(#p::UseContext::Through {
                                association: #relation_name,
                                model: <#model as #p::Model>::NAME,
                            });
                            let mut __uses = #p::uses_inside(#through, __context);
                            __uses.extend(#p::uses_inside(#via, __context));
                            __uses
                        }
                    }
                };
                if relation.source_type.is_none() {
                    assoc_pk = quote!(#p::association_primary_key_of(#via));
                }
                chain_fn = if relation.source_type.is_none() {
                    quote! {
                        fn chain() -> ::std::vec::Vec<#p::RelationInfo> {
                            let mut __chain = ::std::vec![#p::RelationInfo::of::<Self>()];
                            __chain.extend(#p::chain_of(#via).into_iter().skip(1));
                            __chain.extend(#p::chain_of(#through));
                            __chain
                        }
                    }
                } else {
                    quote! {
                        fn chain() -> ::std::vec::Vec<#p::RelationInfo> {
                            let mut __chain = ::std::vec![#p::RelationInfo::of::<Self>()];
                            __chain.extend(#p::chain_of(#through));
                            __chain
                        }
                    }
                };
                let last = if relation.source_type.is_some() {
                    // Rails writes the `source_type` test in the `ON` of the join to the through table
                    // (`LEFT JOIN taggings ON taggings.taggable_type = 'Video' AND taggings.tag_id = tags.id`),
                    // so a `LEFT JOIN` / `where.missing` over it does not see the other types' rows (D1929).
                    quote! {
                        let mut __source = #last;
                        if let ::core::option::Option::Some(__prev) = __hops.last_mut() {
                            if __prev.extra.is_none()
                                && __source.extra.is_some_and(|e| e.0 == __source.from_table && e.0 == __prev.to_table)
                            {
                                __prev.extra = __source.extra.take();
                            }
                        }
                        __hops.push(__source);
                    }
                } else {
                    quote!(__hops.extend(#last);)
                };
                checks.push(check);
                (
                    hop_card,
                    quote!(#through_ty::Key),
                    quote! {
                        let mut __hops = #through_ty::hops();
                        #last
                        __hops
                    },
                    quote!(#through_ty::source_key(__source)),
                )
            } else if !relation.foreign_key_rest.is_empty()
                && matches!(
                    relation.kind,
                    RelationKind::BelongsTo | RelationKind::HasMany | RelationKind::HasOne
                )
            {
                // A composite link (D206): `foreign_key = (a, b)` names the foreign-key fields in
                // the key order of the table they point at.
                if relation.morph_as.is_some() {
                    return Err(Error::new(
                        name.span(),
                        "`foreign_key = (..)` does not combine with `as`",
                    ));
                }
                // reason: `parse_relation` fills `foreign_key_rest` only after `foreign_key`.
                let mut fks = vec![relation
                    .foreign_key
                    .clone()
                    .expect("a composite link has a first field")];
                fks.extend(relation.foreign_key_rest.iter().cloned());
                let n = fks.len();
                let arity = |what: &str, columns: Tokens| {
                    let message = format!(
                        "`{relation_name}`: the foreign key names {n} fields, but {what} has a different number of key columns"
                    );
                    quote! {
                        const _: () = ::core::assert!(#columns.len() == #n, #message);
                    }
                };
                if relation.kind == RelationKind::BelongsTo {
                    let mut return_composite_belongs = None;
                    let mut columns = Vec::new();
                    let mut nullable = false;
                    for fk in &fks {
                        let Some(field) = self.fields.iter().find(|f| &f.ident == fk) else {
                            return Err(Error::new(
                                fk.span(),
                                format!("`belongs_to({relation_name}: ..)` needs a field `{fk}` on this struct: add `pub {fk}: Id<Parent>` (`Option<Id<Parent>>` when the link is optional)"),
                            ));
                        };
                        nullable |= field.nullable;
                        columns.push(field.column.clone());
                    }
                    if let Some(pk) = &relation.primary_key {
                        // The target side is named, not its key: `primary_key = (a, b)` are
                        // columns of the target, matched in order with the foreign-key fields.
                        let mut pks = vec![pk.clone()];
                        pks.extend(relation.primary_key_rest.iter().cloned());
                        if pks.len() != n {
                            return Err(Error::new(
                                pk.span(),
                                "`primary_key` and `foreign_key` name a different number of fields",
                            ));
                        }
                        let card = if nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let types: Vec<_> = fks
                            .iter()
                            .map(|fk| {
                                // reason: the loop above returned an error for any `fk` that is not a field.
                                let f = self
                                    .fields
                                    .iter()
                                    .find(|f| &f.ident == fk)
                                    .expect("checked above");
                                f.ty.clone()
                            })
                            .collect();
                        let first = &columns[0];
                        let to_first = pks[0].unraw().to_string();
                        let rest = columns[1..].iter().zip(&pks[1..]).map(|(c, t)| {
                            let t = t.unraw().to_string();
                            quote!((#c, #t))
                        });
                        let parts = fks
                            .iter()
                            .zip(&types)
                            .map(|(f, ty)| quote!(#p::KeyField::<#ty>::key_option(&__source.#f)?));
                        let key_ty = quote!(#p::CompositeKey<(#(#types,)*)>);
                        return_composite_belongs = Some((
                            card,
                            key_ty,
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #to_first,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: {
                                        const REST: &[(&str, &str)] = &[#(#rest),*];
                                        REST
                                    },
                                }]
                            },
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        ));
                    }
                    if let Some(done) = return_composite_belongs.take() {
                        done
                    } else {
                        checks.push(arity(
                            "the target",
                            quote!(<#target as #p::Keyed>::KEY_COLUMNS),
                        ));
                        let card = if nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let rest = columns[1..].iter().enumerate().map(|(i, c)| {
                            let i = i + 1;
                            quote!((#c, <#target as #p::Keyed>::KEY_COLUMNS[#i]))
                        });
                        let first = &columns[0];
                        // One typed read per foreign-key field: the target's key component is the
                        // type asked for, so a field that cannot hold it is named, with both types.
                        let parts = fks.iter().enumerate().map(|(i, fk)| {
                        let message = format!(
                            "`belongs_to({relation_name}: ..)`: foreign key column `{fk}` is `{{Self}}`, \
                             but component {i} of the key of the target is `{{__T}}`"
                        );
                        let label = format!("`{fk}` cannot hold `{{__T}}`");
                        let span = fk.span();
                        let read = quote_spanned! { span =>
                            __Component::<<<#target as #p::Keyed>::Key as #p::KeyComponent<#i>>::Part>::part(&__source.#fk)?
                        };
                        quote! {{
                            #[diagnostic::on_unimplemented(message = #message, label = #label)]
                            trait __Component<__T> {
                                fn part(&self) -> ::core::option::Option<__T>;
                            }
                            impl<__T, __F: #p::KeyField<__T>> __Component<__T> for __F {
                                fn part(&self) -> ::core::option::Option<__T> {
                                    #p::KeyField::<__T>::key_option(self)
                                }
                            }
                            #read
                        }}
                    });
                        (
                            card,
                            quote!(<#target as #p::Keyed>::Key),
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: <#target as #p::Keyed>::KEY_COLUMNS[0],
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: {
                                        const REST: &[(&str, &str)] = &[#(#rest),*];
                                        REST
                                    },
                                }]
                            },
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        )
                    }
                } else {
                    let card = if relation.kind == RelationKind::HasMany {
                        quote!(#p::Many)
                    } else {
                        quote!(#p::OptionalOne)
                    };
                    // The owner's side: its key, or the `primary_key = (..)` fields.
                    let (from_first, from_rest, key_ty, source_key) = if let Some(pk) =
                        &relation.primary_key
                    {
                        let mut pks = vec![pk.clone()];
                        pks.extend(relation.primary_key_rest.iter().cloned());
                        if pks.len() != n {
                            return Err(Error::new(
                                pk.span(),
                                "`primary_key` and `foreign_key` name a different number of fields",
                            ));
                        }
                        let mut columns = Vec::new();
                        let mut types = Vec::new();
                        for f in &pks {
                            let Some(field) = self.fields.iter().find(|x| &x.ident == f) else {
                                return Err(Error::new(
                                    f.span(),
                                    format!(
                                        "`primary_key = {f}` needs a field `{f}` on this model"
                                    ),
                                ));
                            };
                            columns.push(field.column.clone());
                            types.push(field.ty.clone());
                        }
                        let first = columns[0].clone();
                        let rest: Vec<Tokens> = columns[1..].iter().map(|c| quote!(#c)).collect();
                        let parts = pks
                            .iter()
                            .zip(&types)
                            .map(|(f, ty)| quote!(#p::KeyField::<#ty>::key_option(&__source.#f)?));
                        (
                            quote!(#first),
                            rest,
                            quote!(#p::CompositeKey<(#(#types,)*)>),
                            quote!((|| ::core::option::Option::Some(#p::CompositeKey((#(#parts,)*))))()),
                        )
                    } else {
                        checks.push(arity(
                            "this model",
                            quote!(<#model as #p::Keyed>::KEY_COLUMNS),
                        ));
                        let rest: Vec<Tokens> = (1..n)
                            .map(|i| quote!(<#model as #p::Keyed>::KEY_COLUMNS[#i]))
                            .collect();
                        (
                            quote!(<#model as #p::Keyed>::KEY_COLUMNS[0]),
                            rest,
                            quote!(<#model as #p::Keyed>::Key),
                            quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                        )
                    };
                    let rest = fks[1..].iter().zip(&from_rest).map(|(fk, from)| {
                        let to = fk.unraw().to_string();
                        quote!((#from, #to))
                    });
                    let first_to = fks[0].unraw().to_string();
                    (
                        card,
                        key_ty,
                        quote! {
                            ::std::vec![#p::Hop {
                                from_table: <#model as #p::Model>::TABLE,
                                key: ::core::option::Option::None,
                                from_col: #from_first,
                                to_table: <#target as #p::Model>::TABLE,
                                to_col: #first_to,
                                extra: ::core::option::Option::None,
                                scope: #p::default_hop_scope::<#target>(),
                                rest: {
                                    const REST: &[(&str, &str)] = &[#(#rest),*];
                                    REST
                                },
                            }]
                        },
                        source_key,
                    )
                }
            } else {
                match relation.kind {
                    RelationKind::BelongsTo => {
                        let fk = relation
                            .foreign_key
                            .clone()
                            .unwrap_or_else(|| format_ident!("{}_id", name));
                        let Some(field) = self.fields.iter().find(|f| f.ident == fk) else {
                            return Err(Error::new(
                                name.span(),
                                format!("`belongs_to({relation_name}: ..)` needs a field `{fk}` on this struct: add `pub {fk}: Id<Parent>` (`Option<Id<Parent>>` when the link is optional)"),
                            ));
                        };
                        let column = &field.column;
                        let card = if field.nullable {
                            quote!(#p::OptionalOne)
                        } else {
                            quote!(#p::One)
                        };
                        let (key_ty, to_col) = match &relation.primary_key {
                            Some(pk) => {
                                let fty = &field.ty;
                                (quote!(#fty), quote!(#p::column_name(<#target>::#pk)))
                            }
                            None => (
                                quote!(<#target as #p::Keyed>::Key),
                                quote!(<#target as #p::Keyed>::KEY_COLUMN),
                            ),
                        };
                        (
                            card,
                            key_ty,
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #column,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #to_col,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: &[],
                                }]
                            },
                            quote!(#p::KeyField::<Self::Key>::key_option(&__source.#fk)),
                        )
                    }
                    RelationKind::Habtm => {
                        // `join_table = ".."` names the table; omitted, it is the name Rails derives
                        // from the two table names (`habtm_join_table`, HB D218), computed once.
                        let join = match &relation.join_table {
                            Some(join) => quote!(#join),
                            None => quote! {{
                                static __JOIN: ::std::sync::OnceLock<&'static str> =
                                    ::std::sync::OnceLock::new();
                                *__JOIN.get_or_init(|| {
                                    ::std::boxed::Box::leak(
                                        #p::habtm_join_table(
                                            <#model as #p::Model>::TABLE,
                                            <#target as #p::Model>::TABLE,
                                        )
                                        .into_boxed_str(),
                                    )
                                })
                            }},
                        };
                        let self_col = relation.habtm_self.as_ref().map_or_else(
                            || format!("{}_id", self.module.unraw()),
                            syn::LitStr::value,
                        );
                        let other_col = relation.habtm_other.as_ref().map_or_else(
                            || {
                                let last = match target {
                                    Type::Path(path) => {
                                        path.path.segments.last().map(|s| s.ident.to_string())
                                    }
                                    _ => None,
                                };
                                format!("{}_id", snake_case(&last.unwrap_or_default()))
                            },
                            syn::LitStr::value,
                        );
                        items.push(quote! {
                            impl #p::Habtm for #name {}
                        });
                        (
                            quote!(#p::Many),
                            quote!(<#model as #p::Keyed>::Key),
                            quote! {
                                ::std::vec![
                                    #p::Hop {
                                        from_table: <#model as #p::Model>::TABLE,
                                        key: ::core::option::Option::None,
                                        from_col: <#model as #p::Keyed>::KEY_COLUMN,
                                        to_table: #join,
                                        to_col: #self_col,
                                        extra: ::core::option::Option::None,
                                        scope: #p::HopScope::default(),
                                        rest: &[],
                                    },
                                    #p::Hop {
                                        from_table: #join,
                                        key: ::core::option::Option::None,
                                        from_col: #other_col,
                                        to_table: <#target as #p::Model>::TABLE,
                                        to_col: <#target as #p::Keyed>::KEY_COLUMN,
                                        extra: ::core::option::Option::None,
                                        scope: #p::default_hop_scope::<#target>(),
                                        rest: &[],
                                    },
                                ]
                            },
                            quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                        )
                    }
                    RelationKind::HasMany | RelationKind::HasOne => {
                        let card = if relation.kind == RelationKind::HasMany {
                            quote!(#p::Many)
                        } else {
                            quote!(#p::OptionalOne)
                        };
                        // A subtype's polymorphic name is its base's (Rails `polymorphic_name`).
                        let morph_owner = match &self.sti_base {
                            Some(base) => quote!(#base),
                            None => quote!(#model),
                        };
                        if let Some(field) = &relation.morph_as {
                            for (stated, getter, what) in [
                                (&relation.morph_type, quote!(morph_type_column), "kind"),
                                (&relation.morph_key, quote!(morph_id_column), "key"),
                            ] {
                                if let Some(column) = stated {
                                    let text = column.unraw().to_string();
                                    let message = format!(
                                        "`{}`: `{column}` is not the {what} column the `#[polymorphic]` field `{field}` stores",
                                        relation.name,
                                    );
                                    checks.push(quote! {
                                        const _: () = ::core::assert!(
                                            #p::same_str(#p::#getter::<#morph_owner, _>(<#target>::#field), #text),
                                            #message
                                        );
                                    });
                                }
                            }
                        }
                        let hops = if let Some(field) = &relation.morph_as {
                            // `dependent = nullify` clears the reference: its field must be
                            // an optional `#[polymorphic]` (D207).
                            let nullifies = relation
                                .dependent
                                .as_ref()
                                .is_some_and(|d| d == "nullify")
                                .then(|| quote!(#p::require_optional_morph(<#target>::#field);));
                            // An STI subtype reads the reference by the base class name, as Rails'
                            // `polymorphic_name` does (`Dog.toys` asks `owner_type = 'Animal'`).
                            // The reference may name the base or the subtype itself (its stored name is
                            // the base's either way), so the kind is left to inference.
                            let hop = match self.sti_within.first() {
                                Some(base) => quote!({
                                    use #p::MorphProbeSub as _;
                                    #p::MorphProbe::<#model, #base, _>::new(<#target>::#field).hop()
                                }),
                                None => quote!(#p::morph_hop::<#model, _>(<#target>::#field)),
                            };
                            quote! {
                                {
                                    #nullifies
                                    ::std::vec![#hop]
                                }
                            }
                        } else {
                            let fk = relation
                                .foreign_key
                                .clone()
                                .unwrap_or_else(|| format_ident!("{}_id", self.module));
                            // The target's column, by its typed constant: a name the target lacks is a
                            // compile error (Rails: `UnknownAttributeError` at the first write), and a
                            // renamed column (`#[column(name = ..)]`) is read by its database name.
                            let column = quote!(#p::foreign_key_column(<#target>::#fk));
                            // A `primary_key = field` link reads that column (a composite-key
                            // owner has no single key column).
                            let from_col = match relation
                                .primary_key
                                .as_ref()
                                .and_then(|pk| self.fields.iter().find(|f| &f.ident == pk))
                            {
                                Some(field) => {
                                    let column = &field.column;
                                    quote!(#column)
                                }
                                None => quote!(<#model as #p::Keyed>::KEY_COLUMN),
                            };
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    from_col: #from_col,
                                    to_table: <#target as #p::Model>::TABLE,
                                    to_col: #column,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: &[],
                                }]
                            }
                        };
                        if let Some(pk) = &relation.primary_key {
                            // `as` keeps its type test; the id side reads the `primary_key` field.
                            let Some(field) = self.fields.iter().find(|f| &f.ident == pk) else {
                                return Err(Error::new(
                                    pk.span(),
                                    format!(
                                        "`primary_key = {pk}` needs a field `{pk}` on this model"
                                    ),
                                ));
                            };
                            let (fty, col) = (&field.ty, &field.column);
                            let hops = quote! {{
                                let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                                __hops[0].from_col = #col;
                                __hops
                            }};
                            (
                                card,
                                quote!(#fty),
                                hops,
                                quote!(#p::KeyField::<Self::Key>::key_option(&__source.#pk)),
                            )
                        } else {
                            (
                                card,
                                quote!(<#model as #p::Keyed>::Key),
                                hops,
                                quote!(::core::option::Option::Some(#p::Keyed::key(__source))),
                            )
                        }
                    }
                }
            };
            let card = if relation.readonly {
                quote!(#p::Frozen<#card>)
            } else {
                card
            };
            let inverse_name = match &relation.inverse_of {
                Some(inverse) => {
                    let inverse = inverse.to_string();
                    quote!(::core::option::Option::Some(#inverse))
                }
                None => quote!(::core::option::Option::None),
            };
            let hops = match &relation.scope {
                Some(scope) => quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::scope_last::<#target, _, _>(&mut __hops, #scope, #inverse_name);
                        __hops
                    }
                },
                None => hops,
            };
            let hops = match &relation.scope_on {
                Some(scope) => quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::scope_link(&mut __hops, #scope);
                        __hops
                    }
                },
                None => hops,
            };
            let hops = if relation.kind == RelationKind::HasOne && relation.through.is_none() {
                quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::first_last(&mut __hops);
                        __hops
                    }
                }
            } else {
                hops
            };
            let hops = if relation.scope_with.is_some() {
                quote! {
                    {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        #p::owner_only_last(&mut __hops);
                        __hops
                    }
                }
            } else {
                hops
            };
            let through_merge = relation
                .through
                .as_ref()
                .filter(|_| !relation.disable_joins)
                .map(|through| {
                    quote! {
                        fn link_scope_merge(
                            __query: #p::Query<#target>,
                            __owner: &#model,
                        ) -> #p::Query<#target> {
                            #p::through_owner_scope::<#through, #target>(__query, __owner)
                        }
                    }
                });
            let owner_scope = relation.scope_with.as_ref().map(|scope| {
                quote! {
                    fn owner_scope(
                        __query: #p::Query<#target>,
                        __owner: &#model,
                    ) -> #p::Query<#target> {
                        let __scope: fn(#p::Query<#target>, &#model) -> #p::Query<#target, _> = #scope;
                        #p::requery(__scope(__query, __owner))
                    }
                }
            });
            let owner_scoped_const = relation
                .scope_with
                .as_ref()
                .map(|_| quote! { const OWNER_SCOPED: bool = true; });
            let through_flag = relation.through.is_some();
            let kind_name = match (relation.kind, relation.through.is_some()) {
                (RelationKind::BelongsTo, _) => "belongs_to",
                (RelationKind::HasOne, _) => "has_one",
                (RelationKind::HasMany, _) => "has_many",
                (RelationKind::Habtm, _) => "has_and_belongs_to_many",
            };
            // A subtype (`sti(.., within = [Base])`) is stored as its base, which is the morph
            // target: its rows carry no seed of their own type.
            let inv = if relation.morph_as.is_some()
                && relation.through.is_none()
                && !self.sti_within.is_empty()
            {
                quote!(#p::PolymorphicInverse)
            } else if relation.morph_as.is_some() && relation.through.is_none() {
                // An `as =` relation: Rails finds the inverse by itself (the target's polymorphic
                // `belongs_to`), and an `inverse_of` written on it names the same one (D264).
                match (module_of(target), &relation.morph_as) {
                    (Some(target_module), Some(field)) => {
                        quote!(#p::PolymorphicSeeded<#target_module::#field>)
                    }
                    _ => quote!(#p::PolymorphicInverse),
                }
            } else if let Some(inverse) = &relation.inverse_of {
                // `belongs_to :branch, inverse_of: :branch` on `Branch -> Branch`: the relation names itself as its inverse
                // (Rails `InverseOfAssociationRecursiveError`, raised when it is read; here it does not compile, D2808).
                if *inverse == relation.name
                    && quote!(#target).to_string() == quote!(#model).to_string()
                {
                    return Err(Error::new(
                        inverse.span(),
                        format!(
                            "Inverse association {} (:{} in {}) is recursive.",
                            inverse, inverse, model
                        ),
                    ));
                }
                let Some(target_module) = module_of(target) else {
                    return Err(Error::new(
                        inverse.span(),
                        "`inverse_of` needs the target written as a plain model path",
                    ));
                };
                checks.push(quote! {
                    #p::check_inverse::<#name, #target_module::#inverse>();
                });
                if relation.through.is_some() {
                    quote!(#p::InfoInverseOf<#target_module::#inverse>)
                } else {
                    quote!(#p::InverseOf<#target_module::#inverse>)
                }
            } else {
                quote!(#p::NoInverse)
            };
            // `strict_loading` on the declaration refuses a lazy `related(..)` (STRICT_LAZY below); the rows
            // a preload reads are not marked (Rails: the option guards the association, not its records); the
            // rows an `eager_load` joins are (`DeclaredStrict`, D2807).
            let inv = if relation.strict_loading {
                quote!(#p::DeclaredStrict<#p::Declared<#inv>>)
            } else {
                quote!(#p::Declared<#inv>)
            };
            let strict_lazy = relation.strict_loading;
            let strict_lazy_off = relation.strict_loading_off;
            let opt = |flag: Option<bool>| match flag {
                Some(flag) => quote!(::core::option::Option::Some(#flag)),
                None => quote!(::core::option::Option::None),
            };
            let callback_consts: Vec<Tokens> = relation
                .callbacks
                .iter()
                .map(|(which, f)| {
                    let which = Ident::new(which, f.span());
                    // `before_add = f` or `before_add = (f, g)`: run in this order.
                    let list: Vec<&Expr> = match f {
                        Expr::Tuple(tuple) => tuple.elems.iter().collect(),
                        single => vec![single],
                    };
                    quote! {
                        const #which: &'static [fn(
                            #p::Owner<'_, #model>,
                            #p::Member<'_, #target>,
                        ) -> #p::Result<()>] = &[#(#list),*];
                    }
                })
                .collect();
            let deprecated = relation.deprecated;
            let disable_joins = relation.disable_joins;
            let autosave_opt = opt(relation.autosave);
            let validate_opt = opt(relation.validate);
            let size_bound = |bound: &Option<Expr>| match bound {
                Some(expr) => quote!(::core::option::Option::Some((#expr) as usize)),
                None => quote!(::core::option::Option::None),
            };
            let presence_flag = relation.presence;
            let (size_min, size_max) = match &relation.size {
                Some((min, max)) => (size_bound(min), size_bound(max)),
                None if presence_flag => (
                    quote!(::core::option::Option::Some(1usize)),
                    size_bound(&None),
                ),
                None => (size_bound(&None), size_bound(&None)),
            };
            // The trait's defaults are `false` / `None`: only what differs is written out.
            let flag = |on: bool, name: &str| {
                on.then(|| {
                    let name = ::quote::format_ident!("{}", name);
                    quote!(const #name: bool = true;)
                })
            };
            let option = |on: bool, name: &str, value: &Tokens, ty: Tokens| {
                on.then(|| {
                    let name = ::quote::format_ident!("{}", name);
                    quote!(const #name: ::core::option::Option<#ty> = #value;)
                })
            };
            let relation_consts: Vec<Tokens> = [
                flag(deprecated, "DEPRECATED"),
                flag(strict_lazy, "STRICT_LAZY"),
                flag(strict_lazy_off, "STRICT_LAZY_OFF"),
                flag(through_flag, "THROUGH"),
                flag(disable_joins, "DISABLE_JOINS"),
                option(
                    relation.autosave.is_some(),
                    "AUTOSAVE",
                    &autosave_opt,
                    quote!(bool),
                ),
                option(
                    relation.validate.is_some(),
                    "VALIDATE",
                    &validate_opt,
                    quote!(bool),
                ),
                option(
                    relation.size.is_some() || presence_flag,
                    "SIZE_MIN",
                    &size_min,
                    quote!(usize),
                ),
                option(
                    relation.size.is_some() || presence_flag,
                    "SIZE_MAX",
                    &size_max,
                    quote!(usize),
                ),
                flag(presence_flag, "PRESENCE"),
            ]
            .into_iter()
            .flatten()
            .collect();
            // D165: a `has_many`'s `counter_cache = col` names the owner's count column; only such
            // a relation is `Counted`, so `reset(relation)` of any other is a compile error.
            let active_flag = !relation.counter_inactive;
            let counter_fn = match (
                &relation.counter_cache,
                relation.kind == RelationKind::HasMany,
            ) {
                (Some(column), true) => quote! {
                    const COUNTER_ACTIVE: bool = #active_flag;
                    fn counter_cache() -> ::core::option::Option<#p::RelColumn> {
                        ::core::option::Option::Some(#p::RelColumn::new(
                            <#model as #p::Model>::TABLE,
                            #p::counter_column::<#model, _>(<#model>::#column),
                        ))
                    }
                },
                (Some(_), false) if relation.kind == RelationKind::BelongsTo && relation.touch => {
                    quote! {
                        const COUNTER_TOUCH: bool = true;
                    }
                }
                _ => quote! {},
            };
            // A `through` read joins the middle table, so a query of the target over it may merge a
            // query of that table (`mary.related_through(Author::comments).merge_joined(..)`, D547).
            let through_scope = match (&relation.through, relation.disable_joins) {
                (Some(through), false) => quote! {
                    impl #p::ThroughScope for #name {
                        type Scope = (#target, <#through as #p::Relation>::Target);
                    }
                },
                _ => quote! {},
            };
            let active = !relation.counter_inactive;
            let counted = match (
                &relation.counter_cache,
                relation.kind == RelationKind::HasMany,
            ) {
                (Some(column), true) => quote! {
                    impl #p::Counted for #name {
                        const ACTIVE: bool = #active;
                        fn counter() -> &'static str {
                            #p::counter_column::<#model, _>(<#model>::#column)
                        }
                    }
                },
                // `has_many :tags, through: :post_tags`, the through association counted: the reset
                // counts that association's rows and writes its counter column (Rails `reset_counters`).
                (None, true)
                    if relation.through.as_ref().is_some_and(|through| {
                        self.relations.iter().any(|r| {
                            &r.name == through
                                && r.counter_cache.is_some()
                                && r.kind == RelationKind::HasMany
                        })
                    }) =>
                {
                    let through = relation.through.as_ref();
                    quote! {
                        impl #p::Counted for #name {
                            const ACTIVE: bool = <#through as #p::Counted>::ACTIVE;
                            fn counter() -> &'static str {
                                <#through as #p::Counted>::counter()
                            }
                            fn live_count<E: #p::Executor>(
                                key: &Self::Key,
                                db: &E,
                            ) -> impl ::core::future::Future<Output = #p::Result<i64>> + ::core::marker::Send {
                                <#through as #p::Counted>::live_count(key, db)
                            }
                        }
                    }
                }
                _ => quote! {},
            };
            items.push(quote! {
                #[derive(Clone, Copy, Debug)]
                pub struct #name;
                impl #p::Relation for #name {
                    type Source = #model;
                    type Target = #target;
                    type Card = #card;
                    type Key = #key;
                    type Inv = #inv;
                    const NAME: &'static str = #relation_name;
                    const KIND: &'static str = #kind_name;
                    #(#relation_consts)*
                    #counter_fn
                    fn association_primary_key() -> ::core::option::Option<#p::RelColumn> {
                        #assoc_pk
                    }
                    fn source_primary_key() -> ::core::option::Option<#p::RelColumn> {
                        #[allow(unused_imports)]
                        use #p::{KeyProbe, ViaKeyed, ViaNone};
                        (&KeyProbe::<#model>::new()).key_column()
                    }
                    #chain_fn
                    #(#callback_consts)*
                    fn hops() -> ::std::vec::Vec<#p::Hop> {
                        let mut __hops: ::std::vec::Vec<#p::Hop> = { #hops };
                        for __hop in &mut __hops {
                            if __hop.key.is_none() {
                                __hop.key = ::core::option::Option::Some(#p::decode_key::<Self::Key>);
                            }
                        }
                        __hops
                    }
                    fn source_key(__source: &#model) -> ::core::option::Option<Self::Key> {
                        #source_key
                    }
                    #owner_scoped_const
                    #owner_scope
                    #through_merge
                    #link_items
                    #nested
                }
                #counted
                #through_scope
            });
            if let Some(nested) = &relation.nested {
                let allow = nested.allow_destroy;
                let only = nested.update_only;
                let index = nested.index_errors;
                let limit = match &nested.limit {
                    Some(n) => quote!(::core::option::Option::Some((#n) as usize)),
                    None => quote!(::core::option::Option::None),
                };
                let params = quote!(<#target as #p::NestedModel>::Params);
                let reject = match &nested.reject {
                    None => quote!(::core::option::Option::None),
                    Some(NestedReject::AllBlank) => {
                        quote!(::core::option::Option::Some(<#params as #p::NestedParams>::__blank as fn(&#params) -> bool))
                    }
                    Some(NestedReject::Empty) => {
                        quote!(::core::option::Option::Some(<#params as #p::NestedParams>::__empty as fn(&#params) -> bool))
                    }
                    Some(NestedReject::With(f)) => {
                        quote!(::core::option::Option::Some(#f as fn(&#params) -> bool))
                    }
                };
                let owner_ty = quote!(<#name as #p::Relation>::Source);
                let limit_fn = match &nested.limit_fn {
                    Some(f) => {
                        quote!(const LIMIT_FN: ::core::option::Option<fn() -> usize> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                let limit_of = match &nested.limit_of {
                    Some(f) => {
                        quote!(const LIMIT_OF: ::core::option::Option<fn(&#owner_ty) -> usize> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                let reject_of = match &nested.reject_of {
                    Some(f) => {
                        quote!(const REJECT_OF: ::core::option::Option<fn(::core::option::Option<&#owner_ty>, &#params) -> bool> = ::core::option::Option::Some(#f);)
                    }
                    None => quote!(),
                };
                // A new `has_one` replaces the old: `restrict` cannot apply, the old one is set free.
                let replace = dependent_tokens(&p, relation.dependent.as_ref(), "Nullify");
                items.push(quote! {
                    impl #p::NestedRel for #name {
                        const REPLACE: ::core::option::Option<#p::Dependent> = #replace;
                        const ALLOW_DESTROY: bool = #allow;
                        const UPDATE_ONLY: bool = #only;
                        const INDEX_ERRORS: bool = #index;
                        const LIMIT: ::core::option::Option<usize> = #limit;
                        const REJECT: ::core::option::Option<fn(&#params) -> bool> = #reject;
                        #limit_fn
                        #limit_of
                        #reject_of
                    }
                });
            }
            {
                let dependent = dependent_tokens(&p, relation.dependent.as_ref(), "Restrict");
                let proxy = match (&relation.through, relation.kind) {
                    (Some(through), kind) if kind != RelationKind::Habtm => {
                        // `counter_cache = col` on a `through` names the owner's count column, which
                        // a `dependent` unlink moves (HT, D202).
                        let counter = match &relation.counter_cache {
                            Some(column) => quote! {
                                fn counter() -> ::core::option::Option<&'static str> {
                                    ::core::option::Option::Some(#p::counter_column::<#model, _>(<#model>::#column))
                                }
                            },
                            None => quote! {},
                        };
                        let source_const =
                            if relation.source_type.is_some() {
                                quote! {}
                            } else {
                                let source_name = relation.source.clone().unwrap_or_else(|| {
                                    match relation.kind {
                                        RelationKind::HasMany => {
                                            format_ident!("{}", singular(&name.unraw().to_string()))
                                        }
                                        _ => name.clone(),
                                    }
                                });
                                let text = source_name.unraw().to_string();
                                quote! { const SOURCE_NAME: &'static str = #text; }
                            };
                        let via = if relation.source_type.is_some() {
                            quote!(#p::MorphVia)
                        } else {
                            let source_name =
                                relation
                                    .source
                                    .clone()
                                    .unwrap_or_else(|| match relation.kind {
                                        RelationKind::HasMany => {
                                            format_ident!("{}", singular(&name.unraw().to_string()))
                                        }
                                        _ => name.clone(),
                                    });
                            let hash = rel_hash(&source_name.unraw().to_string());
                            quote!(<<#through as #p::Relation>::Target as #p::RelOf<#hash>>::Rel)
                        };
                        items.push(quote! {
                            // A `through` used as the `source` of another is nested: its writers
                            // compile and answer `Error::Unsupported` (Rails'
                            // `ThroughNestedAssociationsAreReadonly`).
                            impl #p::ThroughSource for #name {}
                            impl #p::ThroughJoin for #name {
                                type Via = #via;
                                type Join = <#through as #p::Relation>::Target;
                                type JoinRel = #through;
                                const JOIN_NAME: &'static str = <#through as #p::Relation>::NAME;
                                #source_const
                                const DEPENDENT: ::core::option::Option<#p::Dependent> = #dependent;
                                #counter
                            }
                        });
                        Some(if kind == RelationKind::HasMany {
                            quote!(#p::ThroughManyOf)
                        } else {
                            quote!(#p::ThroughOneOf)
                        })
                    }
                    (None, RelationKind::HasMany) | (None, RelationKind::HasOne) => {
                        items.push(quote! {
                            impl #p::Owns for #name {
                                const DEPENDENT: ::core::option::Option<#p::Dependent> = #dependent;
                            }
                        });
                        Some(if relation.kind == RelationKind::HasMany {
                            quote!(#p::HasManyOf)
                        } else {
                            quote!(#p::HasOneOf)
                        })
                    }
                    (None, RelationKind::BelongsTo) => {
                        items.push(quote! {
                            impl #p::Parent for #name {}
                            impl #p::ThroughSource for #name {}
                        });
                        Some(quote!(#p::BelongsToOf))
                    }
                    (None, RelationKind::Habtm) => Some(quote!(#p::HabtmOf)),
                    _ => None,
                };
                if let Some(proxy) = proxy {
                    items.push(quote! {
                        impl #p::Assoc for #name {
                            type Proxy<'__a> = #proxy<'__a, #name>;
                            fn __proxy(__owner: &#model) -> Self::Proxy<'_> {
                                #proxy::<'_, #name>::__new(__owner)
                            }
                        }
                    });
                }
            }
            items.push(self.has_trait(
                name,
                &quote!(#p::Include<#name, N>),
                &quote!(N: #p::LoadSet<#target>, T: #p::LoadSet<#model>),
                &quote!(N: #p::LoadSet<#target>),
                &card,
                &quote!(#p::Reached<#name, N>),
            ));
            if matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm) {
                items.push(self.count_trait(name));
            }
            if matches!(
                relation.kind,
                RelationKind::BelongsTo | RelationKind::HasOne
            ) && relation.through.is_none()
            {
                // The slot an `inverse_of` on the other side fills.
                items.push(self.seeded_trait(name, target, &card));
            }
        }
        Ok(())
    }
}
