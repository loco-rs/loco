//! `Generator::relation_markers`: each relation's items in the model's module.

use crate::{
    dependent_tokens, format_ident, gen_module::decoy, module_of, quote, quote_spanned, rel_hash,
    singular, snake_case, Error, Expr, Generator, Ident, IdentExt, NestedReject, RelationKind,
    Result, Spanned, Tokens, Type,
};

/// `before_add_in = f` and the like: the points that have one, and the method that runs those of a point.
fn collection_in(
    p: &Tokens,
    model: &Ident,
    target: &Type,
    callbacks: &[(&'static str, Expr)],
) -> Option<Tokens> {
    if callbacks.is_empty() {
        return None;
    }
    let points = callbacks.iter().map(|(point, f)| {
        let point = Ident::new(point, f.span());
        quote!(#p::CollectionPoint::#point as u8)
    });
    let calls = callbacks.iter().map(|(point, f)| {
        let point = Ident::new(point, f.span());
        // `before_add_in = f` or `before_add_in = (f, g)`: run in this order.
        let list: Vec<&Expr> = match f {
            Expr::Tuple(tuple) => tuple.elems.iter().collect(),
            single => vec![single],
        };
        let calls = list
            .into_iter()
            .map(|f| quote!(#f(__owner, __member, __db).await?;));
        quote! {
            if ::core::matches!(__point, #p::CollectionPoint::#point) {
                #(#calls)*
            }
        }
    });
    Some(quote! {
        const POINTS_IN: u8 = 0 #(| #points)*;
        async fn __collection_in<__E: #p::Primary>(
            __point: #p::CollectionPoint,
            __owner: #p::Owner<'_, #model>,
            __member: #p::Member<'_, #target>,
            __db: &__E,
        ) -> #p::Result<()> {
            #(#calls)*
            ::core::result::Result::Ok(())
        }
    })
}

impl Generator<'_> {
    /// The marker, constant and helper items of each relation in the model's module (`mod post`), pushed onto `items` and `decoys`.
    pub(crate) fn relation_markers(
        &self,
        items: &mut Vec<Tokens>,
        decoys: &mut Vec<Tokens>,
        checks: &mut Vec<Tokens>,
    ) -> Result<()> {
        let p = &self.private;
        let model = self.model;
        for relation in self.relations {
            let name = &relation.name;
            let target = &relation.target;
            let relation_name = name.to_string();
            decoys.push(decoy(name));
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
            // `association_primary_key`: the target's key unless a `belongs_to`
            // names `primary_key = ..`; a `through` asks its source link.
            let mut assoc_pk = if relation.kind == RelationKind::BelongsTo
                && relation.through.is_none()
                && let Some(pk) = &relation.primary_key
            {
                quote!(::core::option::Option::Some(#p::RelColumn::new(<#target as #p::Model>::TABLE, #p::column_name(<#target>::#pk))))
            } else {
                quote! {{
                    #[allow(unused_imports)]
                    use #p::ViaNone;
                    #p::KeyProbe::<#target>::KEY_COLUMN
                }}
            };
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
                    #[inline]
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
                // A `#[polymorphic]` source reaches one row, so a `has_one` only needs
                // its `through` to be single (T1).
                let single = (relation.kind == RelationKind::HasOne)
                    .then(|| quote! { #p::check_single(#through); });
                let (last, check, uses, via_chain) = relation.source_type.as_ref().map_or_else(|| {
                    assoc_pk = quote!(#p::association_primary_key_of(#via));
                    (
                        quote!(#p::hops_of(#via)),
                        quote!(#p::check_through::<#target, _, _>(#through, #via); #single),
                        quote! {
                            let mut __uses = #p::uses_inside(#through, __context);
                            __uses.extend(#p::uses_inside(#via, __context));
                            __uses
                        },
                        quote!(__chain.extend(#p::chain_of(#via).into_iter().skip(1));),
                    )
                }, |source_type| (
                        quote!(#p::morph_source_hop::<#source_type, _>(#via)),
                        quote!(#p::check_through_morph::<#target, _, _>(#through, #via); #single),
                        quote!(#p::uses_inside(#through, __context)),
                        quote!(),
                    ));
                nested = quote! {
                    const NESTED_USES: ::core::option::Option<#p::NestedUses> = {
                        #[inline]
                        fn __uses(
                            __outer: ::core::option::Option<#p::UseContext>,
                        ) -> ::std::vec::Vec<#p::AssociationUse> {
                            let __context = __outer.unwrap_or(#p::UseContext::Through {
                                association: #relation_name,
                                model: <#model as #p::Model>::NAME,
                            });
                            #uses
                        }
                        ::core::option::Option::Some(__uses)
                    };
                };
                chain_fn = quote! {
                    #[inline]
                    fn chain() -> ::std::vec::Vec<#p::RelationInfo> {
                        let mut __chain = ::std::vec![#p::RelationInfo::of::<Self>()];
                        #via_chain
                        __chain.extend(#p::chain_of(#through));
                        __chain
                    }
                };
                let last = if relation.source_type.is_some() {
                    // Rails writes the `source_type` test in the `ON` of the join to the through table
                    // (`LEFT JOIN taggings ON taggings.taggable_type = 'Video' AND taggings.tag_id = tags.id`),
                    // so a `LEFT JOIN` / `where.missing` over it does not see the other types' rows.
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
                        #p::chained_hops(__hops)
                    },
                    quote!(#through_ty::source_key(__source)),
                )
            } else if !relation.foreign_key_rest.is_empty()
                && matches!(
                    relation.kind,
                    RelationKind::BelongsTo | RelationKind::HasMany | RelationKind::HasOne
                )
            {
                // A composite link: `foreign_key = (a, b)` names the foreign-key fields in
                // the key order of the table they point at.
                if relation.morph_as.is_some() {
                    return Err(Error::new(
                        name.span(),
                        "`foreign_key = (..)` does not combine with `as`",
                    ));
                }
                #[allow(clippy::expect_used, reason = "filled only after `foreign_key`")]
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
                                #[allow(clippy::expect_used, reason = "checked above")]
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
                                    rel: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                    star: <#target as #p::Model>::STAR_COLUMNS,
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
                    return_composite_belongs.take().unwrap_or_else(|| {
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
                                #[inline]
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
                                    rel: ::core::option::Option::None,
                                    from_col: #first,
                                    to_table: <#target as #p::Model>::TABLE,
                                    model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                    star: <#target as #p::Model>::STAR_COLUMNS,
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
                    })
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
                                    rel: ::core::option::Option::None,
                                from_col: #from_first,
                                to_table: <#target as #p::Model>::TABLE,
                                model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                star: <#target as #p::Model>::STAR_COLUMNS,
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
                        let (key_ty, to_col) = relation.primary_key.as_ref().map_or_else(
                            || {
                                (
                                    quote!(<#target as #p::Keyed>::Key),
                                    quote!(<#target as #p::Keyed>::KEY_COLUMN),
                                )
                            },
                            |pk| {
                                let fty = &field.ty;
                                (quote!(#fty), quote!(#p::column_name(<#target>::#pk)))
                            },
                        );
                        (
                            card,
                            key_ty,
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    rel: ::core::option::Option::None,
                                    from_col: #column,
                                    to_table: <#target as #p::Model>::TABLE,
                                    model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                    star: <#target as #p::Model>::STAR_COLUMNS,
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
                        // from the two table names (`habtm_join_table`), computed once.
                        let join = relation.join_table.as_ref().map_or_else(
                            || {
                                quote! {{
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
                                }}
                            },
                            |join| quote!(#join),
                        );
                        let self_col = relation
                            .habtm_self
                            .as_ref()
                            .map_or_else(|| format!("{}_id", self.key_stem), syn::LitStr::value);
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
                                    rel: ::core::option::Option::None,
                                        from_col: <#model as #p::Keyed>::KEY_COLUMN,
                                        to_table: #join,
                                        model: ::core::option::Option::None,
                                        star: ::core::option::Option::None,
                                        to_col: #self_col,
                                        extra: ::core::option::Option::None,
                                        scope: #p::HopScope::default(),
                                        rest: &[],
                                    },
                                    #p::Hop {
                                        from_table: #join,
                                        key: ::core::option::Option::None,
                                    rel: ::core::option::Option::None,
                                        from_col: #other_col,
                                        to_table: <#target as #p::Model>::TABLE,
                                        model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                        star: <#target as #p::Model>::STAR_COLUMNS,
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
                        let morph_owner = self
                            .sti_base
                            .as_ref()
                            .map_or_else(|| quote!(#model), |base| quote!(#base));
                        if let Some(field) = &relation.morph_as {
                            let name = &relation.name;
                            let text = format!(
                                "`{name}`: `{field}` is a `#[polymorphic(.., id_text)]` reference: its text column cannot be compared with this model's key, so no relation can read it from this side",
                            );
                            let by_column = format!(
                                "`{name}`: `{field}` holds a column of this model (`primary_key = ..` of the `#[polymorphic]` field): name the same column here, `as = {field}, primary_key = ..`",
                            );
                            let named = relation.primary_key.is_some();
                            checks.push(quote! {
                                const _: () = ::core::assert!(!#p::morph_key_is_text(<#target>::#field), #text);
                                const _: () = ::core::assert!(#named || !#p::morph_is_by_column(<#target>::#field), #by_column);
                            });
                            if let Some(pk) = relation
                                .primary_key
                                .as_ref()
                                .filter(|_| self.sti_base.is_none() && self.sti_within.is_empty())
                                .and_then(|pk| self.fields.iter().find(|f| &f.ident == pk))
                            {
                                let column = &pk.column;
                                checks.push(quote! {
                                    const _: () = ::core::assert!(
                                        #p::morph_links_by::<#model, _>(<#target>::#field, #column),
                                        #by_column
                                    );
                                });
                            }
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
                        let hops = relation.morph_as.as_ref().map_or_else(|| {
                            let fk = relation
                                .foreign_key
                                .clone()
                                .unwrap_or_else(|| format_ident!("{}_id", self.key_stem));
                            // The target's column, by its typed constant: a name the target lacks is a
                            // compile error (Rails: `UnknownAttributeError` at the first write), and a
                            // renamed column (`#[column(name = ..)]`) is read by its database name.
                            let column = quote!(#p::foreign_key_column(<#target>::#fk));
                            // A `primary_key = field` link reads that column (a composite-key
                            // owner has no single key column).
                            let from_col = relation
                                .primary_key
                                .as_ref()
                                .and_then(|pk| self.fields.iter().find(|f| &f.ident == pk))
                                .map_or_else(
                                    || quote!(<#model as #p::Keyed>::KEY_COLUMN),
                                    |field| {
                                        let column = &field.column;
                                        quote!(#column)
                                    },
                                );
                            quote! {
                                ::std::vec![#p::Hop {
                                    from_table: <#model as #p::Model>::TABLE,
                                    key: ::core::option::Option::None,
                                    rel: ::core::option::Option::None,
                                    from_col: #from_col,
                                    to_table: <#target as #p::Model>::TABLE,
                                    model: ::core::option::Option::Some(<#target as #p::Model>::NAME),
                                    star: <#target as #p::Model>::STAR_COLUMNS,
                                    to_col: #column,
                                    extra: ::core::option::Option::None,
                                    scope: #p::default_hop_scope::<#target>(),
                                    rest: &[],
                                }]
                            }
                        }, |field| {
                            // `dependent = nullify` clears the reference: its field must be
                            // an optional `#[polymorphic]`.
                            let nullifies = relation
                                .dependent
                                .as_ref()
                                .is_some_and(|d| d == "nullify")
                                .then(|| quote!(#p::require_optional_morph(<#target>::#field);));
                            // An STI subtype reads the reference by the base class name, as Rails'
                            // `polymorphic_name` does (`Dog.toys` asks `owner_type = 'Animal'`).
                            // The reference may name the base or the subtype itself (its stored name is
                            // the base's either way), so the kind is left to inference.
                            let hop = self.family_base().map_or_else(|| quote!(#p::morph_hop::<#model, _>(<#target>::#field)), |base| quote!({
                                    use #p::MorphProbeSub as _;
                                    #p::MorphProbe::<#model, #base, _>::new(<#target>::#field).hop()
                                }));
                            quote! {
                                {
                                    #nullifies
                                    ::std::vec![#hop]
                                }
                            }
                        });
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
            let inverse_name = relation.inverse_of.as_ref().map_or_else(
                || quote!(::core::option::Option::None),
                |inverse| {
                    let inverse = inverse.to_string();
                    quote!(::core::option::Option::Some(#inverse))
                },
            );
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
                .filter(|_| relation.goes_through())
                .map(|through| {
                    quote! {
                        const LINK_SCOPE_MERGE: ::core::option::Option<#p::OwnerScope<Self>> =
                            #p::link_scope_merge::<#through, #target>();
                    }
                });
            let owner_scope = relation.scope_with.as_ref().map(|scope| {
                quote! {
                    const OWNER_SCOPE: ::core::option::Option<#p::OwnerScope<Self>> = {
                        #[inline]
                        fn __owner_scope(
                            __query: #p::Query<#target>,
                            __owner: &#model,
                        ) -> #p::Query<#target> {
                            let __scope: fn(#p::Query<#target>, &#model) -> #p::Query<#target, _> = #scope;
                            #p::requery(__scope(__query, __owner))
                        }
                        ::core::option::Option::Some(__owner_scope)
                    };
                }
            });
            let owner_scoped_const = relation
                .scope_with
                .as_ref()
                .map(|_| quote! { const OWNER_SCOPED: bool = true; });
            let has_scope = (relation.scope.is_some()
                || relation.scope_with.is_some()
                || relation.scope_on.is_some())
            .then(|| quote! { const HAS_SCOPE: bool = true; });
            let through_flag = relation.through.is_some();
            let kind_name = match (relation.kind, relation.through.is_some()) {
                (RelationKind::BelongsTo, _) => "belongs_to",
                (RelationKind::HasOne, _) => "has_one",
                (RelationKind::HasMany, _) => "has_many",
                (RelationKind::Habtm, _) => "has_and_belongs_to_many",
            };
            // Rails `can_find_inverse_of_automatically?`: a `foreign_key` of one column stops the lookup, a
            // composite one does not (it is kept as `query_constraints`).
            let finds_inverse = relation.through.is_none()
                && relation.kind != RelationKind::Habtm
                && relation.morph_as.is_none()
                && !relation.inverse_off
                && (relation.foreign_key.is_none() || !relation.foreign_key_rest.is_empty());
            let invertible = finds_inverse
                && relation.scope.is_none()
                && relation.scope_with.is_none()
                && !relation.readonly;
            // A subtype (`sti(.., within = [Base])`) is stored as its base, which is the morph
            // target: its rows carry no seed of their own type.
            let inv = if relation.morph_as.is_some()
                && relation.through.is_none()
                && self.family_base().is_some()
            {
                quote!(#p::PolymorphicInverse)
            } else if relation.morph_as.is_some() && relation.through.is_none() {
                // An `as =` relation: Rails finds the inverse by itself (the target's polymorphic
                // `belongs_to`), and an `inverse_of` written on it names the same one.
                if let (Some(target_module), Some(field)) = (module_of(target), &relation.morph_as)
                {
                    quote!(#p::PolymorphicSeeded<#target_module::#field>)
                } else {
                    quote!(#p::PolymorphicInverse)
                }
            } else if let Some(inverse) = &relation.inverse_of {
                // `belongs_to :branch, inverse_of: :branch` on `Branch -> Branch`: the relation names itself as its inverse
                // (Rails `InverseOfAssociationRecursiveError`, raised when it is read; here it does not compile).
                if *inverse == relation.name
                    && quote!(#target).to_string() == quote!(#model).to_string()
                {
                    return Err(Error::new(
                        inverse.span(),
                        format!(
                            "Inverse association {inverse} (:{inverse} in {model}) is recursive."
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
            } else if finds_inverse {
                quote!(#p::AutoInverse)
            } else {
                quote!(#p::NoInverse)
            };
            // `strict_loading` on the declaration refuses a lazy `related(..)` (STRICT_LAZY below); the rows
            // a preload reads are not marked (Rails: the option guards the association, not its records); the
            // rows an `eager_load` joins are (`DeclaredStrict`).
            let inv = if relation.strict_loading {
                quote!(#p::DeclaredStrict<#p::Declared<#inv>>)
            } else {
                quote!(#p::Declared<#inv>)
            };
            let strict_lazy = relation.strict_loading;
            let strict_lazy_off = relation.strict_loading_off;
            let opt = |flag: Option<bool>| {
                flag.map_or_else(
                    || quote!(::core::option::Option::None),
                    |flag| quote!(::core::option::Option::Some(#flag)),
                )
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
            let callbacks_in = collection_in(p, model, target, &relation.callbacks_in);
            let deprecated = relation.deprecated;
            let disable_joins = relation.disable_joins;
            let autosave_opt = opt(relation.autosave);
            let validate_opt = opt(relation.validate);
            let size_bound = |bound: &Option<Expr>| {
                bound.as_ref().map_or_else(
                    || quote!(::core::option::Option::None),
                    |expr| quote!(::core::option::Option::Some((#expr) as usize)),
                )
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
            let links = if relation.kind == RelationKind::Habtm {
                Some(quote!(#p::LinkHabtm::<#name>::LINK))
            } else if through_flag {
                // The inherent constant when the relation has writers, else the trait's `None`.
                Some(quote!({
                    #[allow(unused_imports)]
                    use #p::NoLink as _;
                    #p::LinkOf::<#name>::LINK
                }))
            } else {
                None
            };
            let relation_consts: Vec<Tokens> = [
                flag(deprecated, "DEPRECATED"),
                flag(strict_lazy, "STRICT_LAZY"),
                flag(strict_lazy_off, "STRICT_LAZY_OFF"),
                flag(through_flag, "THROUGH"),
                option(
                    links.is_some(),
                    "LINKS",
                    &links.clone().unwrap_or_default(),
                    quote!(#p::LinkFn),
                ),
                flag(invertible, "INVERTIBLE"),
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
            // A `has_many`'s `counter_cache = col` names the owner's count column; only such
            // a relation is `Counted`, so `reset(relation)` of any other is a compile error.
            let active_flag = !relation.counter_inactive;
            let counter_fn = match (
                &relation.counter_cache,
                relation.kind == RelationKind::HasMany,
            ) {
                (Some(column), true) => quote! {
                    const COUNTER_ACTIVE: bool = #active_flag;
                    const COUNTER_CACHE: ::core::option::Option<#p::RelColumn> =
                        ::core::option::Option::Some(#p::RelColumn::new(
                            <#model as #p::Model>::TABLE,
                            #p::counter_column::<#model, _>(<#model>::#column),
                        ));
                },
                (Some(_), false) if relation.kind == RelationKind::BelongsTo && relation.touch => {
                    quote! {
                        const COUNTER_TOUCH: bool = true;
                    }
                }
                _ => quote! {},
            };
            // A `through` read joins the middle table, so a query of the target over it may merge a
            // query of that table (`mary.related_through(Author::comments).merge_joined(..)`).
            let through_scope = match &relation.through {
                Some(through) if relation.goes_through() => quote! {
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
                        #[inline]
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
                            #[inline]
                            fn counter() -> &'static str {
                                <#through as #p::Counted>::counter()
                            }
                            #[inline]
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
            let count_key = matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm)
                .then(|| self.count_key(name))
                .flatten()
                .map(|key| {
                    quote! {
                        const COUNT_KEY: ::core::option::Option<&'static str> =
                            ::core::option::Option::Some(#key);
                    }
                });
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
                    #count_key
                    #counter_fn
                    const ASSOCIATION_PRIMARY_KEY: ::core::option::Option<#p::RelColumn> = #assoc_pk;
                    const SOURCE_PRIMARY_KEY: ::core::option::Option<#p::RelColumn> = {
                        #[allow(unused_imports)]
                        use #p::ViaNone;
                        #p::KeyProbe::<#model>::KEY_COLUMN
                    };
                    #chain_fn
                    #(#callback_consts)*
                    #callbacks_in
                    #[inline]
                    fn hops() -> ::std::vec::Vec<#p::Hop> {
                        #p::keyed_hops::<Self>({ #hops }, #p::decode_key::<Self::Key>)
                    }
                    #[inline]
                    fn source_key(__source: &#model) -> ::core::option::Option<Self::Key> {
                        #source_key
                    }
                    #has_scope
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
                let limit = nested.limit.as_ref().map_or_else(
                    || quote!(::core::option::Option::None),
                    |n| quote!(::core::option::Option::Some((#n) as usize)),
                );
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
                let limit_fn = nested.limit_fn.as_ref().map_or_else(|| quote!(), |f| quote!(const LIMIT_FN: ::core::option::Option<fn() -> usize> = ::core::option::Option::Some(#f);));
                let limit_of = nested.limit_of.as_ref().map_or_else(|| quote!(), |f| quote!(const LIMIT_OF: ::core::option::Option<fn(&#owner_ty) -> usize> = ::core::option::Option::Some(#f);));
                let reject_of = nested.reject_of.as_ref().map_or_else(|| quote!(), |f| quote!(const REJECT_OF: ::core::option::Option<fn(::core::option::Option<&#owner_ty>, &#params) -> bool> = ::core::option::Option::Some(#f);));
                // A new `has_one` replaces the old: `restrict` cannot apply, the old one is set free.
                let replace = dependent_tokens(p, relation.dependent.as_ref(), "Nullify");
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
                let dependent = dependent_tokens(p, relation.dependent.as_ref(), "Restrict");
                let proxy = match (&relation.through, relation.kind) {
                    (Some(through), kind) if kind != RelationKind::Habtm => {
                        // `counter_cache = col` on a `through` names the owner's count column, which
                        // a `dependent` unlink moves.
                        let counter_items = relation.counter_cache.as_ref().map_or_else(|| quote! {}, |cache_col| quote! {
                                #[inline]
                                fn counter() -> ::core::option::Option<&'static str> {
                                    ::core::option::Option::Some(#p::counter_column::<#model, _>(<#model>::#cache_col))
                                }
                            });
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
                            let field =
                                relation
                                    .source
                                    .clone()
                                    .unwrap_or_else(|| match relation.kind {
                                        RelationKind::HasMany => {
                                            format_ident!("{}", singular(&name.unraw().to_string()))
                                        }
                                        _ => name.clone(),
                                    });
                            let hash = rel_hash(&field.unraw().to_string());
                            quote!(#p::MorphVia<<<#through as #p::Relation>::Target as #p::MorphOf<#hash>>::Field>)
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
                                #counter_items
                            }
                        });
                        Some(if kind == RelationKind::HasMany {
                            quote!(#p::ThroughManyOf)
                        } else {
                            quote!(#p::ThroughOneOf)
                        })
                    }
                    (None, RelationKind::HasMany | RelationKind::HasOne) => {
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
                            #[inline]
                            fn __proxy(__owner: &#model) -> Self::Proxy<'_> {
                                #proxy::<'_, #name>::__new(__owner)
                            }
                        }
                    });
                }
            }
            items.push(self.has_trait(name, &card));
            if matches!(relation.kind, RelationKind::HasMany | RelationKind::Habtm) {
                items.push(self.count_trait(name));
            }
        }
        Ok(())
    }
}
