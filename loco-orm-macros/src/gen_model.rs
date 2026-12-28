//! `Generator::model_impl`: the `Model` impl and the traits around it.

use crate::{
    bind_at_fn, format_ident, opt_u32, quote, Error, Expr, FieldInfo, FieldKind, Generate,
    Generator, Ident, IdentExt, RelationDecl, RelationKind, Stamp, ToTokens, Tokens,
};

impl Generator<'_> {
    /// The `dependent = destroy_async` of one relation, over a `through` or not.
    fn dependent_async(&self, relation: &RelationDecl) -> Tokens {
        let p = &self.private;
        let (module, name) = (&self.module, &relation.name);
        let run = if let Some((_, check)) = &relation.ensuring_owner_was {
            quote!(#p::run_dependent_async_ensuring::<#module::#name, E>(self, db, #check))
        } else {
            quote!(#p::run_dependent_async::<#module::#name, E>(self, db))
        };
        quote! {
            db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
            #run.await?;
        }
    }

    pub(crate) fn model_impl(&self) -> Tokens {
        let krate = &self.krate;
        let p = &self.private;
        let model = self.model;
        let model_name = &self.model_name;
        let table = &self.table;
        let changes = &self.changes_trait;
        let within = &self.sti_within;

        let spike_fields: Vec<_> = self.fields.iter().filter(|f| f.spike_plain()).collect();
        let spike_names: Vec<_> = spike_fields.iter().map(|f| f.column.clone()).collect();
        let spike_entries: Vec<Tokens> = spike_fields
            .iter()
            .map(|f| {
                let ty = &f.ty;
                let null = if f.nullable {
                    quote!(#p::Nullable)
                } else {
                    quote!(#p::NotNull)
                };
                if self.writable && !f.key && !f.lock_version && !f.readonly {
                    let given = f.given();
                    if f.encrypts {
                        quote!(#p::Rw<#ty, #null, #given>)
                    } else {
                        quote!(#p::Rw<#ty, #null>)
                    }
                } else {
                    quote!(#p::Ro<#ty, #null>)
                }
            })
            .collect();
        let spike_groups: Vec<Tokens> = spike_entries
            .chunks(32)
            .map(|group| quote!((#(#group,)*)))
            .collect();
        let mut infos = Vec::new();
        let mut decodes = Vec::new();
        let mut named = Vec::new();
        let mut binds = Vec::new();
        let mut offset = 0usize;
        let mut offsets: Vec<usize> = Vec::new();
        let starts: Vec<usize> = self
            .fields
            .iter()
            .scan(0usize, |at, f| {
                let start = *at;
                *at += f.width();
                Some(start)
            })
            .collect();
        for field in self.fields {
            offsets.push(offset);
            let ident = &field.ident;
            let field_name = ident.unraw().to_string();
            let ty = &field.ty;
            let column = &field.column;
            let nullable = field.nullable;
            let has_default = field.has_default || field.key || field.managed;
            let is_key = field.key || self.composite.iter().any(|f| f.ident == field.ident);
            let readonly_col = field.readonly;
            let generated_col = field.generated;
            match &field.kind {
                FieldKind::Plain => {
                    infos.push(quote! {
                        #p::ColumnInfo::__of(
                            #column,
                            #field_name,
                            [#nullable, #has_default, #is_key, #readonly_col, #generated_col],
                            <#ty as #p::SqlType>::FACTS,
                        )
                    });
                    let post: ::core::option::Option<Tokens> = if field.char_len.is_some() {
                        Some(quote!(#krate::types::trim_char))
                    } else {
                        field.decimal_pq.map(|(precision, scale)| {
                            quote!(#krate::types::cast_decimal::<#precision, #scale>)
                        })
                    };
                    let trimmed = post.is_some();
                    named.push(match (nullable, trimmed) {
                        (true, false) => {
                            quote! { #ident: #p::named_nullable::<#ty>(__get, #model_name, #column)? }
                        }
                        (false, false) => {
                            quote! { #ident: #p::named_required::<#ty>(__get, #model_name, #column)? }
                        }
                        (true, true) => quote! {
                            #ident: #p::named_nullable::<#ty>(__get, #model_name, #column)?
                                .map(#post)
                        },
                        (false, true) => quote! {
                            #ident: #post(
                                #p::named_required::<#ty>(__get, #model_name, #column)?,
                            )
                        },
                    });
                    if nullable {
                        // The discriminator of an STI family stays strict: an unknown class name is
                        // an error (Rails `SubclassNotFound`), not NULL.
                        let reader = if self
                            .sti
                            .is_some_and(|(sti_column, _)| *sti_column == field.ident)
                        {
                            quote!(decode_nullable_strict)
                        } else if self.select_star {
                            quote!(decode_nullable_lenient)
                        } else {
                            quote!(decode_nullable)
                        };
                        decodes.push(if trimmed {
                            quote! {
                                #ident: #p::#reader::<#ty>(row, start + #offset, #model_name, #column)?
                                    .map(#post)
                            }
                        } else {
                            quote! {
                                #ident: #p::#reader::<#ty>(row, start + #offset, #model_name, #column)?
                            }
                        });
                        binds.push(quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                                ::core::option::Option::None => {
                                    #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)
                                }
                            }
                        });
                    } else {
                        decodes.push(if trimmed {
                            quote! {
                                #ident: #post(
                                    #p::decode_required::<#ty>(row, start + #offset, #model_name, #column)?,
                                )
                            }
                        } else {
                            quote! {
                                #ident: #p::decode_required::<#ty>(row, start + #offset, #model_name, #column)?
                            }
                        });
                        binds.push(quote! { #p::SqlType::to_bind(&self.#ident) });
                    }
                }
                FieldKind::Morph(morph) => {
                    let (type_column, id_column) = morph.columns(column);
                    let key_enum = &morph.key_enum;
                    let first = &morph.targets[0].ty;
                    if self.inspect && morph.single_key() {
                        let arms = morph.targets.iter().map(|target| {
                            let (stored, variant, ty) =
                                (&target.stored, &target.variant, &target.ty);
                            quote! {
                                ::core::option::Option::Some(#stored) => #key_enum::#variant(
                                    #p::named_required::<<#ty as #p::Keyed>::Key>(
                                        __get, #model_name, #id_column,
                                    )?,
                                )
                            }
                        });
                        let other = if nullable {
                            quote!(::core::option::Option::None => return ::core::result::Result::Ok(
                                ::core::option::Option::None,
                            ),)
                        } else {
                            quote!()
                        };
                        let (read, ty) = if nullable {
                            (
                                quote!(::core::result::Result::Ok(::core::option::Option::Some(
                                    __key
                                ))),
                                quote!(::core::option::Option<#key_enum>),
                            )
                        } else {
                            (quote!(::core::result::Result::Ok(__key)), quote!(#key_enum))
                        };
                        named.push(quote! {
                            #ident: (|| -> #p::Result<#ty> {
                                let __kind = #p::named_nullable::<::std::string::String>(
                                    __get, #model_name, #type_column,
                                )?;
                                let __key = match __kind.as_deref() {
                                    #(#arms,)*
                                    #other
                                    _ => return ::core::result::Result::Err(#p::Error::Decode {
                                        model: #model_name,
                                        column: ::std::string::String::from(#type_column),
                                        message: ::std::string::String::from("not a declared target"),
                                    }),
                                };
                                #read
                            })()?
                        });
                    }
                    let id_logical = morph.logical(p, first);
                    let id_columns = morph.key_columns(column);
                    // An alias reads the pair its primary stores and owns no column.
                    let alias = field.alias_of.is_some();
                    let offset = field.alias_of.map_or(offset, |primary| offsets[primary]);
                    if !alias {
                        let info = |name: &str, logical: &Tokens| {
                            quote! {
                                #p::ColumnInfo {
                                    name: #name,
                                    field: #field_name,
                                    logical: #logical,
                                    nullable: #nullable,
                                    has_default: false,
                                    primary_key: false,
                                    readonly: #readonly_col,
                                    generated: false,
                                    encryption: ::core::option::Option::None,
                                    changed: ::core::option::Option::None,
                                    inspect: ::core::option::Option::None,
                                    read: #p::ReadColumn::__of(#logical),
                                }
                            }
                        };
                        infos.push(info(&type_column, &quote!(#p::LogicalType::Text)));
                        let mask = morph.shared_mask();
                        for (at, name) in id_columns.iter().enumerate() {
                            if mask.get(at).copied().unwrap_or(false) {
                                continue;
                            }
                            infos.push(info(name, &id_logical));
                        }
                    }
                    let id_offset = offset + 1;
                    let mask = morph.shared_mask();
                    // Key columns that are ordinary fields are read at the field's position.
                    let key_at: Option<Tokens> = mask.iter().any(|s| *s).then(|| {
                        let mut owned = 0usize;
                        let parts: Vec<Tokens> = mask
                            .iter()
                            .enumerate()
                            .map(|(at, shared)| match morph.shared[at] {
                                Some(index) if *shared => {
                                    let position = starts[index];
                                    quote!(start + #position)
                                }
                                _ => {
                                    let position = id_offset + owned;
                                    owned += 1;
                                    quote!(start + #position)
                                }
                            })
                            .collect();
                        quote!(&[#(#parts),*])
                    });
                    let arms =
                        morph.targets.iter().map(|target| {
                            let stored = &target.stored;
                            let variant = &target.variant;
                            let read = key_at.as_ref().map_or_else(|| morph.read_key(
                                p,
                                target,
                                &quote!(start + #id_offset),
                                model_name,
                                &id_column,
                            ), |at| {
                                let ty = &target.ty;
                                quote! {
                                    match #p::decode_key_at::<<#ty as #p::Keyed>::Key>(
                                        row, #at, #model_name, #id_column,
                                    )? {
                                        ::core::option::Option::Some(key) => key,
                                        ::core::option::Option::None => {
                                            return ::core::result::Result::Err(#p::Error::Decode {
                                                model: #model_name,
                                                column: ::std::string::String::from(#id_column),
                                                message: ::std::string::String::from(
                                                    "NULL in a column declared NOT NULL",
                                                ),
                                            });
                                        }
                                    }
                                }
                            });
                            quote! { #stored => #key_enum::#variant(#read) }
                        });
                    let arms: Vec<Tokens> = arms.collect();
                    let unknown = quote! {
                        other => {
                            return ::core::result::Result::Err(#p::Error::Decode {
                                model: #model_name,
                                column: ::std::string::String::from(#type_column),
                                message: ::std::format!("`{}` is not one of the declared targets", other),
                            });
                        }
                    };
                    if nullable {
                        let first_key = morph.column_ty(p, first);
                        let probe = key_at.as_ref().map_or_else(|| quote! {
                                #p::decode_nullable::<#first_key>(
                                    row, start + #id_offset, #model_name, #id_column,
                                )
                            }, |at| quote! {
                                #p::decode_key_at::<#first_key>(row, #at, #model_name, #id_column)
                            });
                        decodes.push(quote! {
                            #ident: {
                                let stored = #p::decode_nullable::<::std::string::String>(
                                    row, start + #offset, #model_name, #type_column,
                                )?;
                                match stored {
                                    ::core::option::Option::None => {
                                        // Both columns are NULL together: a key without a kind
                                        // is a half-set reference.
                                        if #probe.is_ok_and(|id| id.is_some()) {
                                            return ::core::result::Result::Err(#p::Error::Decode {
                                                model: #model_name,
                                                column: ::std::string::String::from(#id_column),
                                                message: ::std::string::String::from(
                                                    "the key is set but the type is NULL",
                                                ),
                                            });
                                        }
                                        ::core::option::Option::None
                                    }
                                    // An empty kind is no reference, whatever the key says (Rails reads
                                    // `sponsorable_type: ""` as nil).
                                    ::core::option::Option::Some(stored) if stored.is_empty() => {
                                        ::core::option::Option::None
                                    }
                                    ::core::option::Option::Some(stored) => {
                                        ::core::option::Option::Some(match stored.as_str() {
                                            #(#arms,)*
                                            #unknown
                                        })
                                    }
                                }
                            }
                        });
                    } else {
                        decodes.push(quote! {
                            #ident: {
                                let stored = #p::decode_required::<::std::string::String>(
                                    row, start + #offset, #model_name, #type_column,
                                )?;
                                match stored.as_str() {
                                    #(#arms,)*
                                    #unknown
                                }
                            }
                        });
                    }
                    let type_arms = morph.targets.iter().map(|target| {
                        let stored = &target.stored;
                        let variant = &target.variant;
                        quote! {
                            #key_enum::#variant(_) => {
                                #p::Bind::Text(::std::string::String::from(#stored))
                            }
                        }
                    });
                    let id_arms: Vec<Tokens> = morph
                        .targets
                        .iter()
                        .map(|target| {
                            let variant = &target.variant;
                            let bind = morph.bind_of(p, &quote!((*id)));
                            quote! { #key_enum::#variant(id) => #bind }
                        })
                        .collect();
                    let composite = !morph.id_columns.is_empty();
                    // A composite key binds as one row: the field's key columns take its parts.
                    let part = |bind: Tokens, at: usize| {
                        if composite {
                            quote!(#p::morph_key_part(#bind, #at))
                        } else {
                            bind
                        }
                    };
                    let id_binds: Vec<_> = (0..id_columns.len())
                        .filter(|at| !mask.get(*at).copied().unwrap_or(false))
                        .map(|at| part(quote! { match __morph { #(#id_arms,)* } }, at))
                        .collect();
                    if alias {
                    } else if nullable {
                        binds.push(quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__morph) => match __morph { #(#type_arms,)* },
                                ::core::option::Option::None => #p::Bind::Null(#p::LogicalType::Text),
                            }
                        });
                        for bind in &id_binds {
                            binds.push(quote! {
                                match &self.#ident {
                                    ::core::option::Option::Some(__morph) => #bind,
                                    ::core::option::Option::None => #p::Bind::Null(
                                        #id_logical,
                                    ),
                                }
                            });
                        }
                    } else {
                        binds.push(quote! { match &self.#ident { #(#type_arms,)* } });
                        for bind in &id_binds {
                            binds.push(quote! {
                                {
                                    let __morph = &self.#ident;
                                    #bind
                                }
                            });
                        }
                    }
                }
            }
            offset += field.width();
        }

        let bind_at = bind_at_fn(p, &binds);
        let static_sql = self.static_sql();
        let has_morph = self
            .fields
            .iter()
            .any(|f| matches!(f.kind, FieldKind::Morph(_)));
        // Only a hierarchy member is a `becomes` target: other models keep the default, which
        // adds no further bound check to an unsupported column type.
        let transient_defaults: Vec<Tokens> = self
            .transients
            .iter()
            .map(|f| {
                let ident = &f.ident;
                match (&f.initial, f.nullable) {
                    (Some(path), true) => quote! { #ident: ::core::option::Option::Some(#path()) },
                    (Some(path), false) => quote! { #ident: #path() },
                    (None, _) => quote! { #ident: ::core::default::Default::default() },
                }
            })
            .collect();
        // `#[model(inspect)]` builds the record its `Inspect` is asked on from a new record's values.
        let from_inspect = self.inspect
            && self.fields.iter().all(|f| match &f.kind {
                FieldKind::Morph(morph) => morph.single_key(),
                FieldKind::Plain => true,
            });
        let from_named =
            (from_inspect || (!has_morph && (self.sti.is_some() || self.wire))).then(|| {
                quote! {
                    #[inline]
                    fn __from_named(
                        __get: &dyn ::core::ops::Fn(&str) -> ::core::option::Option<#p::Bind>,
                    ) -> #p::Result<Self> {
                        ::core::result::Result::Ok(Self { #(#named,)* #(#transient_defaults,)* })
                    }
                }
            });
        let managed = |which: Stamp| {
            let columns = self
                .fields
                .iter()
                .filter(|f| f.stamp == Some(which))
                .map(|f| &f.column);
            quote!(&[#(#columns),*])
        };
        let created_at = managed(Stamp::Created);
        let updated_at = managed(Stamp::Updated);
        // A constant is written only where it differs from the trait's default: every model of an
        // app is expanded again on every rebuild.
        let some_column = |name: &str, field: Option<&FieldInfo>| {
            let name = quote::format_ident!("{name}");
            field.map(|field| {
                let column = &field.column;
                quote! {
                    const #name: ::core::option::Option<&'static str> =
                        ::core::option::Option::Some(#column);
                }
            })
        };
        let lock_version = some_column("LOCK_VERSION", self.fields.iter().find(|f| f.lock_version));
        let soft_delete = some_column("SOFT_DELETE", self.fields.iter().find(|f| f.soft_delete));
        let single_key = some_column("SINGLE_KEY", self.key);

        let composite_keyed = (!self.composite.is_empty()).then(|| {
            let idents: Vec<&Ident> = self.composite.iter().map(|f| &f.ident).collect();
            // A nullable component is an `Option<T>` in the key: a NULL is a value, matched
            // with `IS NULL` (Rails reads and writes `[nil, 5]`).
            let tys: Vec<Tokens> = self
                .composite
                .iter()
                .map(|f| {
                    let ty = &f.ty;
                    if f.nullable { quote!(::core::option::Option<#ty>) } else { quote!(#ty) }
                })
                .collect();
            let columns: Vec<&String> = self.composite.iter().map(|f| &f.column).collect();
            quote! {
                impl #p::Keyed for #model {
                    type Key = #p::CompositeKey<(#(#tys,)*)>;
                    const KEY_COLUMN: &'static str = ::core::panic!(
                        "a composite-key model has no single key column: name a link to it with a tuple, `foreign_key = (a, b)` (an arity mismatch with the key)"
                    );
                    const KEY_COLUMNS: &'static [&'static str] = &[#(#columns),*];
                    #[inline]
                    fn key(&self) -> Self::Key {
                        #p::CompositeKey((#(::core::clone::Clone::clone(&self.#idents),)*))
                    }
                }
            }
        });
        // Rails `query_constraints_list || primary_key`: what `first` and `last` order by.
        let order_key = if self.constraints.is_empty() {
            &self.composite
        } else {
            &self.constraints
        };
        let composite_order = (!order_key.is_empty()).then(|| {
            let columns = order_key.iter().map(|f| &f.column);
            quote!(const COMPOSITE_ORDER: &'static [&'static str] = &[#(#columns),*];)
        });
        let ordered = (self.key.is_some() || !order_key.is_empty() || !self.implicit.is_empty())
            .then(|| quote!(impl #p::Ordered for #model {}));
        let keyed = self.key.map(|key| {
            let key_ident = &key.ident;
            let key_ty = &key.ty;
            let key_column = &key.column;
            quote! {
                impl #p::Keyed for #model {
                    type Key = #key_ty;
                    const KEY_COLUMN: &'static str = #key_column;
                    #[inline]
                    fn key(&self) -> #key_ty {
                        ::core::clone::Clone::clone(&self.#key_ident)
                    }
                }
            }
        });
        let touching = self.touch_parent_items();
        let counting = self.counter_cache_items();
        let dependents = self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind == RelationKind::Habtm {
                    let (module, name) = (&self.module, &relation.name);
                    return Some(quote! {
                        db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                        #p::run_dependent_habtm::<#module::#name, E>(self, db, __force).await?;
                    });
                }
                let how = relation.dependent.as_ref()?;
                if relation.kind == RelationKind::BelongsTo {
                    return None;
                }
                let variant = match how.to_string().as_str() {
                    "delete" => quote!(Delete),
                    "delete_all" => quote!(DeleteAll),
                    "nullify" => quote!(Nullify),
                    "restrict_with_error" => quote!(RestrictWithError),
                    "restrict_with_exception" => quote!(RestrictWithException),
                    _ => quote!(Restrict),
                };
                let module = &self.module;
                let name = &relation.name;
                if *how == "destroy_async" {
                    return Some(self.dependent_async(relation));
                }
                let run = relation.through.as_ref().map_or_else(
                    || quote!(#p::run_dependent::<#module::#name, E>),
                    |through| quote!(#p::run_dependent_through::<#module::#name, #module::#through, E>),
                );
                Some(quote! {
                    db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                    #run(#p::Dependent::#variant, self, db).await?;
                })
            })
            .chain(self.framework.as_ref().map(|root| {
                // Rails `dependent: :purge_later`: a soft delete keeps the files.
                quote! {
                    if __force || <Self as #p::Model>::SOFT_DELETE.is_none() {
                        #root::attachments::__purge_record::<Self, E>(self, db).await?;
                    }
                }
            }))
            .collect::<Vec<_>>();
        let dependents_after = self
            .relations
            .iter()
            .filter_map(|relation| {
                if relation.kind != RelationKind::BelongsTo {
                    return None;
                }
                let how = relation.dependent.as_ref()?;
                if *how == "destroy_async" {
                    return Some(self.dependent_async(relation));
                }
                let variant = if how.to_string().as_str() == "delete" { quote!(Delete) } else { quote!(DeleteAll) };
                let (module, name) = (&self.module, &relation.name);
                Some(quote! {
                    db.__report(&#p::uses_of_type::<#module::#name>(#p::UseContext::Dependent))?;
                    #p::run_dependent::<#module::#name, E>(#p::Dependent::#variant, self, db).await?;
                })
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[polymorphic(.., dependent = delete | destroy_async)]`: delete the target row of whichever class the key names.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                let how = morph.dependent.as_ref()?;
                let (ident, key_enum) = (&field.ident, &morph.key_enum);
                let ensuring = morph.ensuring_owner_was.as_ref().map_or_else(
                    || quote!(::core::option::Option::None),
                    |check| quote!(::core::option::Option::Some(#check)),
                );
                let arms = morph.targets.iter().map(|t| {
                    let (v, ty) = (&t.variant, &t.ty);
                    let key = quote!(::core::clone::Clone::clone(__id));
                    if how == "destroy_async" {
                        quote! { #key_enum::#v(__id) => #p::run_target_async::<Self, #ty, E>(self, #key, #ensuring, db).await? }
                    } else {
                        quote! { #key_enum::#v(__id) => #p::delete_target::<#ty, E>(#key, db).await? }
                    }
                });
                let body = if field.nullable {
                    quote! { if let ::core::option::Option::Some(__key) = &self.#ident { match __key { #(#arms,)* } } }
                } else {
                    quote! { match &self.#ident { #(#arms,)* } }
                };
                Some(body)
            }))
            .collect::<Vec<_>>();
        let depends_after = (!dependents_after.is_empty()).then(|| {
            quote! {
                const DEPENDENTS_AFTER: bool = true;
                #[inline]
                fn __dependents_after<E: #p::Executor>(
                    &self,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#dependents_after)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let module = &self.module;
        let counted_parents: Vec<Tokens> = self
            .relations
            .iter()
            .filter(|relation| relation.kind == RelationKind::BelongsTo)
            .filter_map(|relation| {
                let column = relation.counter_cache.as_ref()?;
                let target = &relation.target;
                let first = relation
                    .foreign_key
                    .clone()
                    .unwrap_or_else(|| format_ident!("{}_id", relation.name));
                let links = std::iter::once(&first)
                    .chain(&relation.foreign_key_rest)
                    .filter_map(|key| self.fields.iter().find(|f| f.ident == *key))
                    .map(|f| &f.column);
                Some(vec![quote! {
                    #p::CountedParent {
                        table: <#target as #p::Model>::TABLE,
                        column: #p::counter_column::<#target, _>(<#target>::#column),
                        link: &[#(#links),*],
                    }
                }])
            })
            .chain(self.fields.iter().filter_map(|field| {
                // `#[polymorphic(.., counter_cache = col)]` moves `col` on every target it can point at.
                let FieldKind::Morph(morph) = &field.kind else {
                    return None;
                };
                let column = morph.counter_cache.as_ref()?;
                let ident = &field.ident;
                Some(
                    morph
                        .targets
                        .iter()
                        .map(|target| {
                            let ty = &target.ty;
                            quote! {
                                #p::CountedParent {
                                    table: <#ty as #p::Model>::TABLE,
                                    column: #p::counter_column::<#ty, _>(<#ty>::#column),
                                    link: <#module::#ident as #p::Morph>::ID_COLUMNS,
                                }
                            }
                        })
                        .collect::<Vec<_>>(),
                )
            }))
            .flatten()
            .collect();
        // `has_many(.., counter_cache = col)` (active): the count columns this model keeps for its
        // children (Rails `_counter_cache_columns`).
        let kept_columns: Vec<_> = self
            .relations
            .iter()
            .filter(|relation| relation.kind == RelationKind::HasMany && !relation.counter_inactive)
            .filter_map(|relation| relation.counter_cache.as_ref())
            .map(|column| quote! { #p::counter_column::<Self, _>(<Self>::#column) })
            .collect();
        let kept_fn = (!kept_columns.is_empty()).then(|| {
            quote! {
                #[inline]
                fn counter_cache_columns() -> ::std::vec::Vec<&'static str> {
                    ::std::vec![#(#kept_columns),*]
                }
            }
        });
        let counted_fn = (!counted_parents.is_empty()).then(|| {
            quote! {
                #[inline]
                fn __counted_parents() -> ::std::vec::Vec<#p::CountedParent> {
                    ::std::vec![#(#counted_parents),*]
                }
            }
        });
        let counts = (!counting.is_empty()).then(|| {
            quote! {
                const COUNTS: bool = true;
                #[inline]
                fn __count_parents<E: #p::Executor>(
                    &self,
                    __old: ::core::option::Option<&Self>,
                    __delta: i8,
                    __merge: bool,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#counting)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let depends = (!dependents.is_empty()).then(|| {
            quote! {
                const DEPENDENTS: bool = true;
                #[inline]
                fn __dependents<E: #p::Executor>(
                    &self,
                    db: &E,
                    __force: bool,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#dependents)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        let write_kind = if self.callbacks
            || !touching.is_empty()
            || !counting.is_empty()
            || !dependents.is_empty()
            || !dependents_after.is_empty()
        {
            quote!(#p::MultiStatement)
        } else {
            quote!(#p::SingleStatement)
        };
        let touches = (!touching.is_empty()).then(|| {
            quote! {
                const TOUCHES: bool = true;
                #[inline]
                fn __touch_parents<E: #p::Executor>(
                    &self,
                    __old: ::core::option::Option<&Self>,
                    __counted: ::core::option::Option<bool>,
                    db: &E,
                ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                    async move {
                        #(#touching)*
                        ::core::result::Result::Ok(())
                    }
                }
            }
        });
        // `belongs_to .. default = f`: before validation, a NULL key takes what `f` names.
        let defaults = {
            let blocks: Vec<Tokens> = self
                .relations
                .iter()
                .filter_map(|r| {
                    let path = r.default.as_ref()?;
                    let column = r
                        .foreign_key
                        .clone()
                        .unwrap_or_else(|| format_ident!("{}_id", r.name.unraw()));
                    Some(quote! {
                        if !::core::matches!(
                            __d.__core.effective(const { #krate::validate::column_name(Self::#column) }),
                            ::core::option::Option::Some(__b) if !::core::matches!(__b, #p::Bind::Null(_))
                        ) {
                            if let ::core::option::Option::Some(__v) = #path(&*__d, __db).await? {
                                __d.set(Self::#column, __v);
                            }
                        }
                    })
                })
                .collect();
            (!blocks.is_empty()).then(|| {
                quote! {
                    const DEFAULTS: bool = true;
                    #[inline]
                    fn __defaults<E: #p::Executor>(
                        __d: &mut #p::Draft<'_, Self>,
                        __db: &E,
                    ) -> impl #p::Future<Output = #p::Result<()>> + ::core::marker::Send {
                        async move {
                            #(#blocks)*
                            ::core::result::Result::Ok(())
                        }
                    }
                }
            })
        };
        let validated = self.validation_items();
        let key_bind = self.key.map(|key| {
            let key_ident = &key.ident;
            let key_column = &key.column;
            quote! {
                #[inline]
                fn __key_bind(&self) -> ::core::option::Option<(&'static [&'static str], #p::Bind)> {
                    ::core::option::Option::Some((&[#key_column], #p::SqlType::to_bind(&self.#key_ident)))
                }
            }
        }).or_else(|| (!self.composite.is_empty()).then(|| {
            let idents: Vec<&Ident> = self.composite.iter().map(|f| &f.ident).collect();
            quote! {
                #[inline]
                fn __key_bind(&self) -> ::core::option::Option<(&'static [&'static str], #p::Bind)> {
                    ::core::option::Option::Some((
                        <Self as #p::Keyed>::KEY_COLUMNS,
                        #p::SqlType::to_bind(&#p::CompositeKey((#(::core::clone::Clone::clone(&self.#idents),)*))),
                    ))
                }
            }
        }));
        let address = (!self.constraints.is_empty()).then(|| {
            let columns: Vec<&String> = self.constraints.iter().map(|f| &f.column).collect();
            let binds: Vec<Tokens> = self
                .constraints
                .iter()
                .map(|f| {
                    let ident = &f.ident;
                    let ty = &f.ty;
                    if f.nullable {
                        quote! {
                            match &self.#ident {
                                ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                                ::core::option::Option::None => {
                                    #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL)
                                }
                            }
                        }
                    } else {
                        quote! { #p::SqlType::to_bind(&self.#ident) }
                    }
                })
                .collect();
            quote! {
                const CONSTRAINTS: &'static [&'static str] = &[#(#columns),*];
                #[inline]
                fn __address(&self) -> ::core::option::Option<::std::vec::Vec<(&'static str, #p::Bind)>> {
                    ::core::option::Option::Some(::std::vec![
                        #((#columns, #binds),)*
                    ])
                }
            }
        });
        let (unfilled, unfilled_types): (Vec<&str>, Vec<&syn::Type>) = self
            .fields
            .iter()
            .filter(|f| matches!(f.generate, Some(Generate::Callback)))
            .map(|f| (f.column.as_str(), &f.ty))
            .unzip();
        // `#[column(generate)]`: still unset when the INSERT is about to be sent is `Blank`.
        let generated_check = (!unfilled.is_empty()).then(|| {
            quote! {
                const GENERATED: bool = true;
                #[inline]
                fn __check_generated(__d: &#p::Draft<'_, Self>) -> #p::Result<()> {
                    let mut __e = #krate::error::ValidationErrors::new();
                    #(
                        if __d.__core.read::<#unfilled_types>(#unfilled).is_none() {
                            __e.add_kind_named(#unfilled, #krate::error::ErrorKind::Blank);
                        }
                    )*
                    if __e.is_empty() {
                        ::core::result::Result::Ok(())
                    } else {
                        ::core::result::Result::Err(#p::Error::Validation(__e))
                    }
                }
            }
        });
        // The hooks the generic create builder (`Build<M>`) reads.
        let build_hooks = self.writable.then(|| {
            let generated = self.generated_values();
            let required = self.fields.iter().filter(|f| f.required()).map(|f| match &f.kind {
                FieldKind::Morph(morph) => morph.columns(&f.column).0,
                FieldKind::Plain => f.column.clone(),
            });
            let context_mask = self.has_rules().then(|| {
                let ctx_enum = self.context_enum_name();
                quote! {
                    #[inline]
                    fn __context_mask(__name: #p::ContextName) -> u64 {
                        #ctx_enum::__mask_of(__name)
                    }
                }
            });
            let decimal_arms: Vec<Tokens> = self
                .transients
                .iter()
                .filter_map(|f| {
                    let (precision, scale) = f.decimal_cast?;
                    let (precision, scale) = (opt_u32(precision), opt_u32(scale));
                    let column = format!("~{}", f.ident.unraw());
                    Some(quote! {
                        #column => #krate::validate::DecimalCast::new(#precision, #scale),
                    })
                })
                .collect();
            let cast_decimal = (!decimal_arms.is_empty()).then(|| {
                quote! {
                    #[inline]
                    fn __cast_decimal(__column: &str, __input: #krate::validate::DecimalInput) -> #p::Bind {
                        match __column {
                            #(#decimal_arms)*
                            _ => #krate::validate::DecimalCast::new(None, None),
                        }
                        .bind(__input)
                    }
                }
            });
            let required_as = self.required_as();
            quote! {
                const REQUIRED: &'static [&'static str] = &[#(#required),*];
                const REQUIRED_AS: &'static [(&'static str, &'static str, bool)] = &[#(#required_as),*];
                #generated
                #context_mask
                #cast_decimal
            }
        });
        let normalizers: Vec<&FieldInfo> = self
            .fields
            .iter()
            .filter(|f| f.normalize.is_some())
            .collect();
        let normalized = (!normalizers.is_empty()).then(|| {
            let arms = normalizers.iter().map(|f| {
                let column = &f.column;
                let ty = &f.ty;
                let path = f.normalize.as_ref();
                let call = if f.normalize_nil {
                    quote!(#path(::core::option::Option::Some(__v)))
                } else {
                    quote!(#path(__v))
                };
                let rebind = if f.nullable {
                    quote! {
                        match #call {
                            ::core::option::Option::Some(__n) => #p::SqlType::to_bind(&__n),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        }
                    }
                } else {
                    quote! { #p::SqlType::to_bind(&#path(__v)) }
                };
                let rebind = match f.decimal_pq {
                    Some((precision, scale)) => {
                        quote! { #krate::types::fit_decimal::<#precision, #scale>(#rebind) }
                    }
                    None => rebind,
                };
                let on_null = if f.normalize_nil {
                    quote! {
                        match #path(::core::option::Option::None) {
                            ::core::option::Option::Some(__n) => #p::SqlType::to_bind(&__n),
                            ::core::option::Option::None => __bind,
                        }
                    }
                } else {
                    quote!(__bind)
                };
                quote! {
                    #column => match <#ty as #p::SqlType>::from_bind(&__bind) {
                        ::core::option::Option::Some(__v) => #rebind,
                        ::core::option::Option::None => #on_null,
                    },
                }
            });
            quote! {
                const NORMALIZES: bool = true;
                #[inline]
                fn __normalize(__column: &str, __bind: #p::Bind) -> #p::Bind {
                    match __column {
                        #(#arms)*
                        _ => __bind,
                    }
                }
            }
        });
        let initial_values = {
            let pairs: Vec<Tokens> = self
                .fields
                .iter()
                .filter_map(|f| {
                    let column = &f.column;
                    let Some(path) = f.initial.as_ref() else {
                        // A new record starts at version 0; a draft that holds it has not changed it.
                        return f.lock_version.then(|| {
                            if f.ty.to_token_stream().to_string().contains("i64") {
                                quote! { (#column, #p::Bind::I64(0)) }
                            } else {
                                quote! { (#column, #p::Bind::I32(0)) }
                            }
                        });
                    };
                    Some(quote! { (#column, #p::SqlType::to_bind(&#path())) })
                })
                .collect();
            (!pairs.is_empty() && self.writable).then(|| {
                quote! {
                    #[inline]
                    fn __initial() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                        ::std::vec![#(#pairs),*]
                    }
                }
            })
        };
        let transient_values = {
            let pairs: Vec<Tokens> = self
                .transients
                .iter()
                .filter_map(|f| {
                    let path = f.initial.as_ref()?;
                    let name = f.ident.unraw().to_string();
                    Some(quote! { (#name, #p::SqlType::to_bind(&#path())) })
                })
                .collect();
            (!pairs.is_empty() && self.writable).then(|| {
                quote! {
                    #[inline]
                    fn __transient_initial() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                        ::std::vec![#(#pairs),*]
                    }
                }
            })
        };
        let set_bind = {
            let arms = self.fields.iter().chain(self.transients.iter()).filter(|f| matches!(f.kind, FieldKind::Plain)).map(|f| {
                let ident = &f.ident;
                let column = &f.column;
                let ty = &f.ty;
                if f.char_len.is_some() {
                    // A record holds a `char` without its padding, as a read gives it.
                    let trimmed = if f.nullable { quote!(__v) } else { quote!(__v.unwrap_or_default()) };
                    quote! {
                        #column => {
                            let __v = <#ty as #p::SqlType>::from_bind(__bind)
                                .map(#krate::types::trim_char);
                            self.#ident = #trimmed;
                        }
                    }
                } else if f.nullable {
                    quote! { #column => { self.#ident = <#ty as #p::SqlType>::from_bind(__bind); } }
                } else {
                    quote! { #column => <#ty as #p::SqlType>::set_field(&mut self.#ident, __bind), }
                }
            });
            let references: Vec<Tokens> = self
                .fields
                .iter()
                .filter_map(|f| self.set_reference(f))
                .collect();
            let references = (!references.is_empty()).then(|| {
                quote! {
                    #[inline]
                    fn __set_references(&mut self, __sets: &[(&'static str, #p::Bind)]) {
                        #(#references)*
                    }
                }
            });
            quote! {
                #[inline]
                fn __set_bind(&mut self, __name: &str, __bind: &#p::Bind) {
                    match __name {
                        #(#arms)*
                        _ => {}
                    }
                }
                #references
            }
        };
        let model = self.model;
        let hooked = self.callback_items();
        let implicit_names = self
            .implicit
            .iter()
            .map(|id| {
                self.fields
                    .iter()
                    .find(|f| f.ident == *id)
                    .map(|f| f.column.clone())
                    .ok_or_else(|| {
                        Error::new(
                            id.span(),
                            "`implicit_order_column` names a field of the model",
                        )
                    })
            })
            .collect::<std::result::Result<Vec<_>, _>>();
        let implicit_names = match implicit_names {
            Ok(cols) => cols,
            Err(e) => return e.to_compile_error(),
        };
        let implicit_order = (!implicit_names.is_empty()).then(
            || quote!(const IMPLICIT_ORDER: &'static [&'static str] = &[#(#implicit_names),*];),
        );
        let switches: Tokens = [
            (
                self.implicit_only,
                quote!(
                    const IMPLICIT_ORDER_ONLY: bool = true;
                ),
            ),
            (
                self.enumerate_columns,
                quote!(
                    const ENUMERATE_COLUMNS: bool = true;
                ),
            ),
            (
                self.select_star,
                quote!(
                    const SELECT_STAR: bool = true;
                ),
            ),
            (
                self.no_record_timestamps,
                quote!(
                    const RECORD_TIMESTAMPS: bool = false;
                ),
            ),
            (
                self.strict_by_default == Some(true),
                quote!(
                    const STRICT_BY_DEFAULT: ::core::option::Option<bool> =
                        ::core::option::Option::Some(true);
                ),
            ),
            (
                self.strict_by_default == Some(false),
                quote!(
                    const STRICT_BY_DEFAULT: ::core::option::Option<bool> =
                        ::core::option::Option::Some(false);
                ),
            ),
        ]
        .into_iter()
        .filter_map(|(on, item)| on.then_some(item))
        .collect();
        // Rails defines `id_value` as an alias of `id` for a table with an `id` column and none named
        // `id_value` (`attribute_methods.rb` `alias_attribute :id_value, :id`).
        let id_value_alias = self.fields.iter().any(|f| f.column == "id")
            && !self.fields.iter().any(|f| f.column == "id_value")
            && !self.aliases.iter().any(|(a, _)| a == "id_value");
        let mut alias_names: Vec<&str> = self.aliases.iter().map(|(a, _)| a.as_str()).collect();
        let mut alias_targets: Vec<&str> = self.aliases.iter().map(|(_, t)| t.as_str()).collect();
        if id_value_alias {
            alias_names.push("id_value");
            alias_targets.push("id");
        }
        let attribute_names: Vec<&str> = self
            .fields
            .iter()
            .chain(self.transients.iter())
            .map(|f| f.column.as_str())
            .collect();
        let filters = self.filter.as_ref().map(|list| {
            // `..expr` splices an iterable of `AttrFilter`s (a parent trait's defaults).
            let pushes = list.iter().map(|item| match item {
                Expr::Range(range)
                    if range.start.is_none()
                        && range.end.is_some()
                        && matches!(range.limits, syn::RangeLimits::HalfOpen(_)) =>
                {
                    let end = range.end.as_ref();
                    quote!(__list.extend(#end);)
                }
                other => quote!(__list.push(#other);),
            });
            quote! {
                #[inline]
                fn __filters() -> ::core::option::Option<&'static [#p::AttrFilter]> {
                    static __FILTERS: ::std::sync::OnceLock<::std::vec::Vec<#p::AttrFilter>> =
                        ::std::sync::OnceLock::new();
                    ::core::option::Option::Some(
                        __FILTERS
                            .get_or_init(|| {
                                let mut __list: ::std::vec::Vec<#p::AttrFilter> =
                                    ::std::vec::Vec::new();
                                #(#pushes)*
                                __list
                            })
                            .as_slice(),
                    )
                }
            }
        });
        let database = self.database.as_deref().map(|name| quote!(#p::Base(#name)));
        let database_const = database.map(|b| quote!(const DATABASE: #p::Base = #b;));
        // The `#[transient]` values, for `inspect` (Rails lists virtual attributes after the
        // columns). Only a model that has one gets the method.
        let transient_binds = (!self.transients.is_empty()).then(|| {
            let pairs = self.transients.iter().map(|f| {
                let ident = &f.ident;
                let ty = &f.ty;
                let name = f.column.as_str();
                if f.nullable {
                    quote! {
                        (#name, match &self.#ident {
                            ::core::option::Option::Some(__value) => #p::SqlType::to_bind(__value),
                            ::core::option::Option::None => #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        })
                    }
                } else {
                    quote! { (#name, #p::SqlType::to_bind(&self.#ident)) }
                }
            });
            let held = self.transients.iter().map(|f| {
                let (ident, ty) = (&f.ident, &f.ty);
                let name = format!("~{}", ident.unraw());
                if f.nullable {
                    quote!(#name => self.#ident.as_ref().map(#p::SqlType::to_bind))
                } else if f.initial.is_some() {
                    quote!(#name => ::core::option::Option::Some(#p::SqlType::to_bind(&self.#ident)))
                } else {
                    quote! {
                        #name => ::core::option::Option::Some(#p::SqlType::to_bind(&self.#ident)).filter(|__held| {
                            *__held != #p::SqlType::to_bind(&<#ty as ::core::default::Default>::default())
                        })
                    }
                }
            });
            quote! {
                #[inline]
                fn __transient_binds(&self) -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    ::std::vec![#(#pairs,)*]
                }
                #[inline]
                fn __transient_held(&self, __name: &str) -> ::core::option::Option<#p::Bind> {
                    match __name {
                        #(#held,)*
                        _ => ::core::option::Option::None,
                    }
                }
            }
        });
        let inspect_hooks = self.inspect.then(|| {
            quote! {
                const OWN_INSPECT: bool = true;
                #[inline]
                fn __inspect_attribute(
                    &self,
                    column: #p::ColumnRef<Self>,
                    shown: ::std::string::String,
                ) -> ::std::string::String {
                    <Self as #p::Inspect>::inspect_attribute(self, column, shown)
                }
                #[inline]
                fn __inspect_override(&self) -> ::core::option::Option<::std::string::String> {
                    <Self as #p::Inspect>::inspect_override(self)
                }
            }
        });
        let integration = self.integration_items();
        let (default_loads_ty, default_loads_val) = {
            let module = &self.module;
            let mut ty = quote!(());
            // Empty list: an empty body already evaluates to `()`, and a literal
            // `()` tail expression trips `clippy::unused_unit` in every model.
            let mut val = quote!();
            for name in self.default_eager.iter().rev() {
                let rest = if val.is_empty() { quote!(()) } else { val };
                ty = quote!((#p::Include<#module::#name, ()>, #ty));
                val = quote!((#p::Include::<#module::#name, ()>::__eager(), #rest));
            }
            for name in self.default_load.iter().rev() {
                let rest = if val.is_empty() { quote!(()) } else { val };
                ty = quote!((#p::Include<#module::#name, ()>, #ty));
                val = quote!((#p::Include::<#module::#name, ()>::new(), #rest));
            }
            if self.strict_by_default == Some(true) {
                ty = quote!((#p::StrictMark, #ty));
                let rest = if val.is_empty() { quote!(()) } else { val };
                val = quote!((#p::StrictMark, #rest));
            }
            (ty, val)
        };
        // `query()` is over the tables the eager relations joined (up to three; more
        // keep the model's own scope).
        let query_scope_ty = if (1..=3).contains(&self.default_eager.len()) {
            let module = &self.module;
            let targets = self
                .default_eager
                .iter()
                .map(|name| quote!(<#module::#name as #p::Relation>::Target));
            quote!(#p::Eagered<#model, (#(#targets,)*)>)
        } else {
            quote!(#model)
        };
        let strict_mode = if self.n_plus_one_strict {
            quote!(#p::ModeNPlusOneDeclared)
        } else if self.n_plus_one {
            quote!(#p::ModeNPlusOne)
        } else {
            quote!(#p::ModeAll)
        };
        let of_fixture = if self.n_plus_one_strict {
            Some(quote!(#p::NPlusOneMark))
        } else {
            (self.strict_by_default == Some(true)).then(|| quote!(#p::LooseMark))
        };
        let loaded = &self.loaded;
        let (of_fixture_ty, of_fixture_val) = of_fixture.map_or_else(
            || (quote!(#model), quote!(row)),
            |mark| {
                (
                    quote!(#loaded<(#mark, ())>),
                    quote!(#loaded { model: row, values: ((), ()) }),
                )
            },
        );
        let destroy_async_batch_size = self.destroy_async_batch_size.map(|size| {
            quote!(const DESTROY_ASYNC_BATCH_SIZE: ::core::option::Option<usize> = ::core::option::Option::Some(#size);)
        });
        let (by_default_ty, by_default_val) = if self.strict_by_default == Some(true) {
            (quote!((#p::StrictMark, L)), quote!(((), __values)))
        } else {
            (quote!(L), quote!(__values))
        };
        let scoped = (!self.scopes.is_empty()).then(|| {
            let all = self
                .scopes
                .iter()
                .map(|(path, _)| quote!(let __q = #p::scoped(#path, __q);));
            let some = self
                .scopes
                .iter()
                .filter(|(_, all_queries)| *all_queries)
                .map(|(path, _)| quote!(let __q = #p::scoped(#path, __q);));
            let has_all = self.scopes.iter().any(|(_, all_queries)| *all_queries);
            quote! {
                const SCOPED: bool = true;
                const ALL_QUERIES: bool = #has_all;
                #[inline]
                fn __default_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    #(#all)*
                    __q
                }
                #[inline]
                fn __all_queries_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    #(#some)*
                    __q
                }
            }
        });
        let unique: Vec<_> = self
            .fields
            .iter()
            .flat_map(|f| f.rules.iter().filter_map(|r| r.unique.as_ref()))
            .collect();
        let unique_rules = (!unique.is_empty()).then(|| {
            let above = &self.sti_within;
            let above = (!above.is_empty()).then(|| {
                quote! {
                    const UNIQUE_RULES_ABOVE: &'static [&'static [#p::UniqueRule]] =
                        &[#(<#above as #p::Model>::UNIQUE_RULES),*];
                }
            });
            quote! {
                const UNIQUE_RULES: &'static [#p::UniqueRule] = &[#(#unique),*];
                #above
            }
        });
        let sti_items = self.sti.map(|(column, kinds)| {
            if kinds.is_empty() {
                // The base of the hierarchy: no condition, and `becomes_as` into it
                // clears the discriminator.
                let ty = self
                    .fields
                    .iter()
                    .find(|f| f.ident == *column)
                    .map(|f| f.ty.clone());
                let column_name = self
                    .fields
                    .iter()
                    .find(|f| f.ident == *column)
                    .map(|f| f.column.clone())
                    .unwrap_or_default();
                let create_default = self.sti_default.as_ref().map(|kind| {
                    quote! {
                        #[inline]
                        fn __sti_create_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                            ::core::option::Option::Some((
                                #column_name,
                                #p::SqlType::to_bind(&#kind),
                            ))
                        }
                    }
                });
                return quote! {
                    const STI_DEFAULTS: bool = true;
                    const INHERITANCE_COLUMN: &'static str = #column_name;
                    #[inline]
                    fn __sti_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                        ::core::option::Option::Some((
                            #column_name,
                            #p::Bind::Null(<#ty as #p::SqlType>::LOGICAL),
                        ))
                    }
                    #create_default
                };
            }
            let own = &kinds[0];
            let base_name = self.family_base().map_or_else(|| quote!(::core::option::Option::None), |base| quote!(::core::option::Option::Some(
                <#base as #p::Model>::NAME
            )));
            let column_name = self
                .fields
                .iter()
                .find(|f| f.ident == *column)
                .map(|f| f.column.clone())
                .unwrap_or_default();
            // Rails writes one kind as `= ?` and several as `IN (?, ..)`.
            let condition = if kinds.len() == 1 {
                quote!(Self::#column.eq(#own))
            } else {
                quote!(Self::#column.in_list([#(#kinds),*]))
            };
            let own_base = self.sti_own_base.then(|| {
                let family = self.sti_within.first().map(|root| {
                    quote! {
                        #[inline]
                        fn __sti_family_name() -> &'static str {
                            <#root as #p::Model>::NAME
                        }
                    }
                });
                quote!(const STI_OWN_BASE: bool = true; #family)
            });
            quote! {
                const STI: bool = true;
                const STI_DEFAULTS: bool = true;
                #own_base
                const INHERITANCE_COLUMN: &'static str = #column_name;
                #[inline]
                fn __sti_scope(__q: #p::Query<Self>) -> #p::Query<Self> {
                    __q.filter(#condition)
                }
                #[inline]
                fn __sti_base_name() -> ::core::option::Option<&'static str> {
                    #base_name
                }
                #[inline]
                fn __sti_default() -> ::core::option::Option<(&'static str, #p::Bind)> {
                    ::core::option::Option::Some((#column_name, #p::SqlType::to_bind(&#own)))
                }
            }
        });
        let join_rows = if self.has_key() {
            quote!(KeyedRows)
        } else if self.join_hooks {
            quote!(HookedRows)
        } else {
            quote!(UnkeyedRows)
        };
        let soft_impl = (self.fields.iter().any(|f| f.soft_delete) && self.has_key())
            .then(|| quote!(impl #p::SoftDelete for #model {}));
        let writable = self.writable.then(|| {
            quote! {
                impl #p::Writable for #model {
                    type New = #krate::Build<#model>;
                }

                impl #p::Joined for #model {
                    type Rows = #p::#join_rows;
                }
            }
        });

        let vis = self.vis;
        let tag = format_ident!("__{}Tag", model.unraw());
        quote! {
            impl #p::FoundRow for #model {
                const MODEL: &'static str = #model_name;
            }

            impl<L: #p::LoadSet<#model>> #p::FoundRow for #loaded<L> {
                const MODEL: &'static str = #model_name;
            }

            impl<L: #p::LoadSet<#model>> #p::LoadedRow for #loaded<L> {
                type Model = #model;
                type Set = L;
                #[inline]
                fn split(self) -> (#model, L::Values) {
                    (self.model, self.values)
                }
            }

            /// Stands for the model where its fields do not matter; as visible as the model.
            #[doc(hidden)]
            #vis struct #tag;

            impl #p::ModelTag for #tag {
                type Model = #model;
            }

            impl #p::FixtureRecord for #of_fixture_ty {
                type Model = #model;
                #[inline]
                fn of_fixture(row: #model) -> Self {
                    #of_fixture_val
                }
            }

            impl #p::Model for #model {
                type __Tag = #tag;
                type Cols = (#(#spike_groups,)*);
                type StrictMode = #strict_mode;
                type OfFixture = #of_fixture_ty;
                const COLUMN_NAMES: &'static [&'static str] = &[#(#spike_names),*];
                const NAME: &'static str = #model_name;
                #unique_rules
                const TABLE: &'static str = #table;
                const COLUMNS: &'static [#p::ColumnInfo] = &[#(#infos,)*];
                const ATTRIBUTES: &'static [&'static str] = &[#(#attribute_names),*];
                const ALIASES: &'static [(&'static str, &'static str)] =
                    &[#((#alias_names, #alias_targets)),*];
                const CREATED_AT: &'static [&'static str] = #created_at;
                const UPDATED_AT: &'static [&'static str] = #updated_at;
                #lock_version
                #soft_delete
                #single_key
                #implicit_order
                #switches
                #composite_order
                #database_const
                #initial_values
                #transient_values
                #integration

                #filters
                #inspect_hooks

                #[inline]
                fn __relation_infos() -> ::std::vec::Vec<#krate::RelationInfo> {
                    #model::relation_infos()
                }
                #[inline]
                fn __scope_names() -> &'static [&'static str] {
                    #[allow(unused_imports)]
                    use #p::ScopeNames as _;
                    #model::__SCOPES
                }

                type Write = #write_kind;
                #scoped
                #sti_items
                #hooked
                #validated
                #defaults
                #generated_check
                #build_hooks
                #normalized
                #set_bind
                #key_bind
                #address
                #touches
                #counts
                #counted_fn
                #kept_fn
                #depends
                #destroy_async_batch_size
                #depends_after
                type Loaded<L: #p::LoadSet<Self>> = #loaded<L>;
                type Changes<T> = #changes<T>;
                type DefaultLoads = #default_loads_ty;
                type QueryScope = #query_scope_ty;
                type ByDefault<L: #p::LoadSet<Self>> = #by_default_ty;

                #[inline]
                fn __by_default<L: #p::LoadSet<Self>>(
                    __values: L::Values,
                ) -> <Self::ByDefault<L> as #p::LoadSet<Self>>::Values {
                    #by_default_val
                }

                #[allow(clippy::unused_unit)]
                #[inline]
                fn __default_loads() -> Self::DefaultLoads {
                    #default_loads_val
                }

                #[inline]
                fn __loaded<L: #p::LoadSet<Self>>(model: Self, values: L::Values) -> #loaded<L> {
                    #loaded { model, values }
                }

                #[inline]
                fn __unloaded<L: #p::LoadSet<Self>>(loaded: #loaded<L>) -> (Self, L::Values) {
                    (loaded.model, loaded.values)
                }

                #[inline]
                fn __from_row(row: &#p::Row, start: usize) -> #p::Result<Self> {
                    ::core::result::Result::Ok(Self { #(#decodes,)* #(#transient_defaults,)* })
                }

                #from_named

                #[inline]
                fn __binds(&self) -> ::std::vec::Vec<#p::Bind> {
                    ::std::vec![#(#binds,)*]
                }

                #bind_at

                #static_sql

                #transient_binds
            }

            #keyed
            #composite_keyed
            #ordered

            #writable
            #soft_impl

            #( impl #p::StiWithin<#within> for #model {} )*
        }
    }
}
