//! Delegated readers and the column and relation constants on the model.

use crate::{
    format_ident, pluralize, quote, snake_case, type_text, Error, FieldKind, Generator, Ident,
    IdentExt, PasswordCost, RelationKind, Result, Spanned, ToTokens, Tokens, Type,
};

impl Generator<'_> {
    /// `#[delegated_type(role(A, B), over = field)]`: the class enum of a morph field and, per
    /// declaration, the types, class, name, scopes, predicates, accessors and builder.
    pub(crate) fn delegated_items(&self) -> Result<Tokens> {
        if self.delegated.is_empty() {
            return Ok(Tokens::new());
        }
        let krate = &self.krate;
        let p = &self.private;
        let vis = self.vis;
        let model = self.model;
        let module = &self.module;
        let mut enums = Vec::new();
        let mut methods = Vec::new();
        let mut infos = Vec::new();
        let mut done: Vec<&Ident> = Vec::new();
        for decl in self.delegated {
            let Some((field, morph)) = self.fields.iter().find_map(|f| match &f.kind {
                FieldKind::Morph(m) if f.ident == decl.over => Some((f, m)),
                _ => None,
            }) else {
                return Err(Error::new(
                    decl.over.span(),
                    format!(
                        "`#[delegated_type({})]` reads the `#[polymorphic]` field `{}`, which this struct does not have",
                        decl.role, decl.over
                    ),
                ));
            };
            let key_enum = &morph.key_enum;
            let class = format_ident!("{}Class", key_enum);
            let built = format_ident!("{}Built", key_enum);
            let ident = &field.ident;
            let nullable = field.nullable;
            if !done.contains(&&decl.over) {
                done.push(&decl.over);
                let variants: Vec<&Ident> = morph.targets.iter().map(|t| &t.variant).collect();
                let stored: Vec<&String> = morph.targets.iter().map(|t| &t.stored).collect();
                let singular: Vec<String> = morph
                    .targets
                    .iter()
                    .map(|t| snake_case(&t.stored.replace("::", "")))
                    .collect();
                let predicates = variants.iter().zip(&singular).map(|(v, one)| {
                    let name = format_ident!("is_{}", one);
                    quote! {
                        /// Whether this is the class (Rails `entryable_name.message?`).
                        #[must_use]
                        #[inline]
                        pub const fn #name(self) -> bool {
                            matches!(self, #class::#v)
                        }
                    }
                });
                let built_variants = morph.targets.iter().map(|t| {
                    let v = &t.variant;
                    let ty = &t.ty;
                    quote! { #v(<#ty as #p::Blank>::Shape) }
                });
                let built_arms = variants
                    .iter()
                    .map(|v| quote! { #built::#v(_) => #class::#v });
                let blank_arms = morph.targets.iter().map(|t| {
                    let v = &t.variant;
                    let ty = &t.ty;
                    quote! { #class::#v => #built::#v(<#ty as #p::Blank>::blank()) }
                });
                enums.push(quote! {
                    /// The delegate classes of a polymorphic reference: Rails' `entryable_class`,
                    /// as a closed set.
                    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
                    #vis enum #class {
                        #(#variants,)*
                    }

                    impl #class {
                        /// Every class, in declaration order.
                        pub const ALL: &'static [#class] = &[#(#class::#variants,)*];

                        /// The class name as the type column stores it (Rails `class.name`).
                        #[must_use]
                        #[inline]
                        pub const fn name(self) -> &'static str {
                            match self { #(#class::#variants => #stored,)* }
                        }

                        /// The singular model name (Rails `model_name.singular`).
                        #[must_use]
                        #[inline]
                        pub const fn singular(self) -> &'static str {
                            match self { #(#class::#variants => #singular,)* }
                        }

                        /// The class a type column holds, or `None` for a name outside the set.
                        #[must_use]
                        #[inline]
                        pub fn from_stored(stored: &str) -> ::core::option::Option<#class> {
                            match stored {
                                #(#stored => ::core::option::Option::Some(#class::#variants),)*
                                _ => ::core::option::Option::None,
                            }
                        }

                        #(#predicates)*

                        /// Build the delegate of this class: its create shape with nothing set.
                        #[must_use]
                        #[inline]
                        pub fn build(self) -> #built {
                            match self { #(#blank_arms,)* }
                        }
                    }

                    /// A delegate built for a class (Rails `build_entryable`): its empty create shape.
                    #vis enum #built {
                        #(#built_variants,)*
                    }

                    impl #built {
                        /// The class this delegate was built as.
                        #[must_use]
                        #[inline]
                        pub fn class(&self) -> #class {
                            match self { #(#built_arms,)* }
                        }
                    }
                });
            }
            let role = &decl.role;
            let types_fn = format_ident!("{}_types", role);
            let class_fn = format_ident!("{}_class", role);
            let name_fn = format_ident!("{}_name", role);
            let build_fn = format_ident!("build_{}", role);
            let mut type_variants = Vec::new();
            for path in &decl.types {
                let Some(last) = path.segments.last() else {
                    return Err(Error::new(path.span(), "expected a delegate model"));
                };
                let Some(target) = morph.targets.iter().find(|t| t.variant == last.ident) else {
                    return Err(Error::new(
                        path.span(),
                        format!(
                            "`{}` is not a target of `#[polymorphic]` on `{}`: a delegated type reads a closed set the morph field declares",
                            last.ident, decl.over
                        ),
                    ));
                };
                type_variants.push(target);
            }
            let variants: Vec<&Ident> = type_variants.iter().map(|t| &t.variant).collect();
            let class_arms: Vec<Tokens> = morph
                .targets
                .iter()
                .map(|t| {
                    let v = &t.variant;
                    quote! { #key_enum::#v(_) => #class::#v }
                })
                .collect();
            let (class_body, class_ty) = if nullable {
                (
                    quote! {
                        match &self.#ident {
                            ::core::option::Option::Some(__key) => {
                                ::core::option::Option::Some(match __key { #(#class_arms,)* })
                            }
                            ::core::option::Option::None => ::core::option::Option::None,
                        }
                    },
                    quote!(::core::option::Option<#class>),
                )
            } else {
                (
                    quote! { match &self.#ident { #(#class_arms,)* } },
                    quote!(#class),
                )
            };
            let key_of = if nullable {
                quote!(self.#ident.as_ref())
            } else {
                quote!(::core::option::Option::Some(&self.#ident))
            };
            let mut per_type = Vec::new();
            for target in &type_variants {
                let v = &target.variant;
                let ty = &target.ty;
                let one = snake_case(&target.stored.replace("::", ""));
                let many = pluralize(&one);
                let scope = format_ident!("{}", many);
                let predicate = format_ident!("is_{}", one);
                let id_fn = format_ident!("{}_id", one);
                let load_fn = format_ident!("{}", one);
                per_type.push(quote! {
                    /// The rows whose delegate is of this class (Rails scope `Entry.messages`).
                    #[must_use]
                    #[inline]
                    pub fn #scope() -> #p::Query<#model> {
                        <#model as #p::Model>::filter(Self::#ident.is_a::<#ty>())
                    }

                    /// Whether the delegate is of this class (Rails `message?`).
                    #[must_use]
                    #[inline]
                    pub fn #predicate(&self) -> bool {
                        matches!(#key_of, ::core::option::Option::Some(#key_enum::#v(_)))
                    }

                    /// The delegate's key when it is of this class, else `None` (Rails `message_id`).
                    #[must_use]
                    #[inline]
                    pub fn #id_fn(&self) -> ::core::option::Option<<#ty as #p::Keyed>::Key> {
                        match #key_of {
                            ::core::option::Option::Some(#key_enum::#v(__id)) => {
                                ::core::option::Option::Some(::core::clone::Clone::clone(__id))
                            }
                            _ => ::core::option::Option::None,
                        }
                    }

                    /// Load the delegate when it is of this class, else `None` (Rails `message`).
                    /// Explicit: it sends one statement.
                    #[inline]
                    pub async fn #load_fn<__E: #p::Executor>(
                        &self,
                        __db: &__E,
                    ) -> #p::Result<::core::option::Option<#ty>> {
                        match #key_of {
                            ::core::option::Option::Some(#key_enum::#v(__id)) => {
                                <#ty as #p::Keyed>::__in_find(::core::clone::Clone::clone(__id), __db)
                                    .await
                                    .map(::core::option::Option::Some)
                            }
                            _ => ::core::result::Result::Ok(::core::option::Option::None),
                        }
                    }
                });
            }
            let names: Vec<String> = type_variants.iter().map(|t| t.stored.clone()).collect();
            let role_text = role.to_string();
            methods.push(quote! {
                /// The typed set of delegate classes (Rails `entryable_types`).
                #[must_use]
                #[inline]
                pub const fn #types_fn() -> &'static [#class] {
                    &[#(#class::#variants,)*]
                }

                /// The class of the delegate (Rails `entryable_class`): any class the
                /// column holds, not only this declaration's types.
                #[must_use]
                #[inline]
                pub fn #class_fn(&self) -> #class_ty {
                    #class_body
                }

                /// The class as a name (Rails `entryable_name`): `singular()` is the name
                /// and `is_message()` the inquirer.
                #[must_use]
                #[inline]
                pub fn #name_fn(&self) -> #class_ty {
                    self.#class_fn()
                }

                /// Build a delegate of a class (Rails `build_entryable`).
                #[must_use]
                #[inline]
                pub fn #build_fn(class: #class) -> #built {
                    class.build()
                }

                #(#per_type)*
            });
            infos.push(quote! {
                #krate::DelegatedInfo {
                    role: #role_text,
                    types: &[#(#names),*],
                    foreign_type: <#module::#ident as #p::Morph>::TYPE_COLUMN,
                    foreign_key: <#module::#ident as #p::Morph>::ID_COLUMN,
                }
            });
        }
        let block = crate::terminals::in_place(
            krate,
            quote! {
                #[allow(non_upper_case_globals)]
                impl #model {
                    /// The `#[delegated_type]` declarations of this model.
                    pub const DELEGATED: &'static [#krate::DelegatedInfo] = &[#(#infos),*];

                    #(#methods)*
                }
            },
        );
        Ok(quote! {
            #(#enums)*

            #block
        })
    }

    // -- Post::title constants ---------------------------------------------

    pub(crate) fn consts(&self) -> Tokens {
        let model = self.model;
        let module = &self.module;
        let krate = &self.krate;
        let p = &self.private;
        // A column is as visible as its field.
        let public: syn::Visibility = syn::parse_quote!(pub);
        let names = self
            .fields
            .iter()
            .chain(self.transients)
            .map(|f| (&f.vis, &f.ident))
            .chain(self.relations.iter().map(|r| (&public, &r.name)));
        let transient_names: Vec<String> = self
            .transients
            .iter()
            .map(|f| f.ident.unraw().to_string())
            .collect();
        let transient_types = self.transients.iter().map(|f| &f.ty);
        let attribute_names = (!transient_names.is_empty()).then(|| {
            quote! {
                /// The column names, then the attributes no column backs (`#[transient]`): Rails
                /// `attribute_names`.
                #[must_use]
                #[inline]
                pub fn attribute_names() -> ::std::vec::Vec<&'static str> {
                    let mut names: ::std::vec::Vec<&'static str> =
                        <#model as #p::Model>::COLUMNS.iter().map(|c| c.name).collect();
                    names.extend_from_slice(&[#(#transient_names),*]);
                    names
                }

                /// Rails `attribute_types`: every attribute (the columns, then the `#[transient]` ones) with its
                /// logical type; a transient's is that of its field.
                #[must_use]
                #[inline]
                pub fn attribute_types() -> ::std::vec::Vec<(&'static str, #p::LogicalType)> {
                    let mut types: ::std::vec::Vec<(&'static str, #p::LogicalType)> =
                        <#model as #p::Model>::COLUMNS.iter().map(|c| (c.name, c.logical)).collect();
                    types.extend([#((#transient_names, <#transient_types as #p::SqlType>::LOGICAL)),*]);
                    types
                }

                /// Rails `attribute_defaults`: every attribute with the value a new record starts with (NULL for
                /// one nothing initializes).
                #[must_use]
                #[inline]
                pub fn attribute_defaults() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    Self::attribute_types()
                        .into_iter()
                        .map(|(name, logical)| {
                            let initial = Self::column_defaults()
                                .into_iter()
                                .find(|(n, _)| *n == name)
                                .map(|(_, bind)| bind);
                            (name, initial.unwrap_or(#p::Bind::Null(logical)))
                        })
                        .collect()
                }
            }
        });
        let mut taken: ::std::collections::HashSet<String> = self
            .fields
            .iter()
            .map(|f| &f.ident)
            .chain(self.transients.iter().map(|f| &f.ident))
            .chain(self.relations.iter().map(|r| &r.name))
            .map(|i| i.unraw().to_string())
            .collect();
        let mut consts: Vec<Tokens> = names
            .map(|(vis, name)| {
                quote! { #vis const #name: #module::#name = #module::#name; }
            })
            .collect();
        // `alias_attribute :heading, :title`: a second const of the same column, so a
        // condition, an order, a select or a group by the alias is the column.
        for (alias, target) in &self.aliases {
            let Some(field) = self.fields.iter().find(|f| f.column == *target) else {
                continue;
            };
            if taken.contains(alias) {
                continue;
            }
            taken.insert(alias.clone());
            let (vis, own) = (&field.vis, &field.ident);
            let alias = format_ident!("{}", alias);
            consts.push(quote! { #vis const #alias: #module::#own = #module::#own; });
        }
        // A `has_many` on the parent that names no `foreign_key` looks for `<parent>_id` on this
        // model (Rails' `User.has_many :documents` reads `documents.user_id`). When this model's
        // own `belongs_to(owner: User)` keeps the key under another name (`owner_id`), that
        // conventional name is an alias of the same column, so the link resolves without a
        // `foreign_key = owner_id` on the parent. Never over a name this model already has.
        for relation in self
            .relations
            .iter()
            .filter(|r| r.kind == RelationKind::BelongsTo && r.foreign_key_rest.is_empty())
        {
            let Type::Path(target) = &relation.target else {
                continue;
            };
            let Some(last) = target.path.segments.last() else {
                continue;
            };
            let alias = format!("{}_id", snake_case(&last.ident.to_string()));
            // Two `belongs_to` of the same parent are ambiguous: the parent must name its key.
            let same = self
                .relations
                .iter()
                .filter(|r| r.kind == RelationKind::BelongsTo && r.target == relation.target)
                .count();
            if same > 1 {
                continue;
            }
            let own = relation
                .foreign_key
                .clone()
                .unwrap_or_else(|| format_ident!("{}_id", relation.name));
            let Some(field) = self.fields.iter().find(|f| f.ident == own) else {
                continue;
            };
            if own.unraw() == alias || taken.contains(&alias) {
                continue;
            }
            let vis = &field.vis;
            taken.insert(alias.clone());
            let alias = format_ident!("{}", alias);
            consts.push(quote! { #vis const #alias: #module::#own = #module::#own; });
        }
        let stored_attrs = self
            .fields
            .iter()
            .filter(|f| !f.stored.is_empty() || f.stored_from.is_some())
            .map(|f| {
                let name = f.ident.to_string();
                let keys = &f.stored;
                f.stored_from.as_ref().map_or_else(|| quote! { (#name, &[#(#keys),*] as &'static [&'static str]) }, |parent| quote! {{
                        static KEYS: ::std::sync::OnceLock<::std::vec::Vec<&'static str>> = ::std::sync::OnceLock::new();
                        let all = KEYS.get_or_init(|| {
                            let mut all: ::std::vec::Vec<&'static str> = <#parent>::stored_attributes()
                                .into_iter()
                                .find(|(column, _)| *column == #name)
                                .map(|(_, parent_keys)| parent_keys.to_vec())
                                .unwrap_or_default();
                            all.extend([#(#keys),*]);
                            all
                        });
                        (#name, all.as_slice())
                    }})
            });
        let store_checks = self
            .fields
            .iter()
            .filter(|f| !f.stored.is_empty())
            .map(|f| {
                let ty = &f.ty;
                quote! { needs_store::<#ty>(); }
            })
            .collect::<Vec<_>>();
        let relation_infos = self.relations.iter().map(|r| {
            let name = &r.name;
            quote! { #krate::RelationInfo::__facts(Self::#name) }
        });
        let init = self.callbacks.then(|| {
            quote! {
                if let ::core::option::Option::Some(chain) = <#model as #p::Model>::__chain() {
                    chain.__initialized(::core::option::Option::None);
                }
            }
        });
        let initial_tokens = self.fields.iter().filter_map(|f| {
            let column = &f.column;
            if let Some(path) = &f.initial {
                return Some(quote! { (#column, #p::SqlType::to_bind(&#path())) });
            }
            // A new record starts at version 0 (Rails `column_defaults["lock_version"]`).
            if f.lock_version {
                let wide = f.ty.to_token_stream().to_string().contains("i64");
                return Some(if wide {
                    quote! { (#column, #p::Bind::I64(0)) }
                } else {
                    quote! { (#column, #p::Bind::I32(0)) }
                });
            }
            if !f.secure_initialize {
                return None;
            }
            let length = f.secure_token?;
            Some(quote! { (#column, #p::SqlType::to_bind(&#p::secure_token::<#length>())) })
        });
        let transient_initial = self.transients.iter().filter_map(|f| {
            let path = f.initial.as_ref()?;
            let column = format!("~{}", f.ident.unraw());
            Some(quote! { (#column, #p::SqlType::to_bind(&#path())) })
        });
        let initial_tokens: Vec<Tokens> = initial_tokens.chain(transient_initial).collect();
        let create = self.writable.then(|| {
            quote! {
                /// What `new()` holds already (`#[column(initial = f)]`): the attribute defaults, each
                /// function called again (Rails `column_defaults` with its procs).
                #[inline]
                pub fn column_defaults() -> ::std::vec::Vec<(&'static str, #p::Bind)> {
                    ::std::vec![#(#initial_tokens),*]
                }

                /// A new record that starts from another record's attributes (Rails `dup` /
                /// `clone` of a stored record): every column but the key, the managed
                /// timestamps and the lock version (a copy starts at the default) is copied, so the draft holds what the record holds and is dirty
                /// in each column that differs from a fresh `new()`.
                #[must_use]
                #[inline]
                pub fn new_from(record: &#model) -> #krate::Build<#model> {
                    #init
                    // Start from what `new()` holds, so a column the copy leaves out (the lock
                    // version) keeps its default instead of going missing.
                    #krate::Build::__start(#p::__new_from_values(record, Self::column_defaults()))
                }

                /// A new record: `.set(column, value)` each column, then `.create()`.
                #[inline]
                pub fn new() -> #krate::Build<#model> {
                    #init
                    #krate::Build::__start(Self::column_defaults())
                }

                /// A bulk insert of finished create shapes: `.run()` sends them in
                /// as few statements as possible and returns the number inserted.
                #[inline]
                pub fn insert_all<R>(rows: R) -> #p::InsertMany<#model>
                where
                    R: ::core::iter::IntoIterator,
                    R::Item: #p::NewRow<#model>,
                {
                    #p::InsertMany::__of_model(rows)
                }

                /// Insert one row, or on a unique-key conflict do something else:
                /// `.on_conflict(cols)` then `.update_all()`, `.update(cols)`, `.set(..)`
                /// or `.ignore()`, then `.run()` / `.returning()`.
                #[inline]
                pub fn upsert<N>(row: N) -> #p::Upsert<#model, #p::Single>
                where
                    N: #p::NewRow<#model>,
                {
                    #p::Upsert::__of_model([row])
                }

                /// `upsert` for many rows, in a transaction.
                #[inline]
                pub fn upsert_all<R>(rows: R) -> #p::Upsert<#model, #p::Bulk>
                where
                    R: ::core::iter::IntoIterator,
                    R::Item: #p::NewRow<#model>,
                {
                    #p::Upsert::__of_model(rows)
                }
            }
        });
        let module = &self.module;
        let normalize_fns: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let path = f.normalize.as_ref()?;
                let ident = f.ident.unraw();
                let name = format_ident!("normalize_{}", ident);
                let ty = &f.ty;
                let doc = format!(
                    "`{ident}` as `#[column(normalize = ..)]` writes it (Rails `normalizes`): the value a finder compares with."
                );
                let (out, body) = if f.nullable {
                    (quote!(::core::option::Option<#ty>), quote!(#path(value.into())))
                } else {
                    (quote!(#ty), quote!(#path(value.into())))
                };
                if f.normalize_nil {
                    return Some(quote! {
                        #[doc = #doc]
                        #[must_use]
                        #[inline]
                        pub fn #name(value: impl ::core::convert::Into<::core::option::Option<#ty>>) -> #out {
                            #body
                        }
                    });
                }
                Some(quote! {
                    #[doc = #doc]
                    #[must_use]
                    #[inline]
                    pub fn #name(value: impl ::core::convert::Into<#ty>) -> #out {
                        #body
                    }
                })
            })
            .collect();
        let mut tokens: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let length = f.secure_token?;
                let ident = &f.ident;
                Some(quote! {
                    impl #p::SecureToken for #module::#ident {
                        const LENGTH: usize = #length;
                    }
                })
            })
            .collect();
        tokens.extend(self.fields.iter().filter_map(|f| {
            let digest = f.secure_password?;
            let algorithm = if digest.argon2id {
                format_ident!("Argon2id")
            } else {
                format_ident!("Bcrypt")
            };
            let (cost, undeclared) = match digest.cost {
                PasswordCost::Declared(cost) => (cost, None),
                PasswordCost::Default => {
                    let undeclared = quote!(
                        const COST_DECLARED: bool = false;
                    );
                    (12, Some(undeclared))
                }
            };
            let ident = &f.ident;
            let attribute = ident.unraw().to_string();
            let attribute = attribute.strip_suffix("_digest").unwrap_or(&attribute);
            let name = format!("{attribute}_reset");
            let reset = f.secure_reset_expires.map(|secs| {
                quote! {
                    impl #p::ResetsPassword for #module::#ident {
                        const RESET_NAME: &'static str = #name;
                        const RESET_EXPIRES_IN: u64 = #secs;
                    }
                }
            });
            Some(quote! {
                impl #p::SecurePassword for #module::#ident {
                    const COST: u32 = #cost;
                    #undeclared
                    const ALGORITHM: #p::Algorithm = #p::Algorithm::#algorithm;
                }
                #reset
            })
        }));
        let normalize_cmp: Vec<Tokens> = self
            .fields
            .iter()
            .filter_map(|f| {
                let path = f.normalize.as_ref()?;
                let ident = &f.ident;
                let ty = &f.ty;
                let value_call = if f.normalize_nil {
                    quote!(#path(::core::option::Option::Some(value.into())))
                } else {
                    quote!(#path(value.into()))
                };
                let item_call = |arg: Tokens| {
                    if f.normalize_nil {
                        quote!(#path(::core::option::Option::Some(#arg)))
                    } else {
                        quote!(#path(#arg))
                    }
                };
                // `Some(v)` is a value to compare with; `None` (a blank value normalized away) is NULL.
                let (norm, one_eq, one_ne) = if f.nullable {
                    (
                        value_call.clone(),
                        quote! {
                            match __n {
                                ::core::option::Option::Some(__v) => #p::Compare::eq(self, __v),
                                ::core::option::Option::None => #p::Compare::is_null(self),
                            }
                        },
                        quote! {
                            match __n {
                                ::core::option::Option::Some(__v) => #p::Compare::ne(self, __v),
                                ::core::option::Option::None => #p::Compare::is_not_null(self),
                            }
                        },
                    )
                } else {
                    (
                        value_call.clone(),
                        quote!(#p::Compare::eq(self, __n)),
                        quote!(#p::Compare::ne(self, __n)),
                    )
                };
                let many_item = item_call(quote!(::core::convert::Into::<#ty>::into(__v)));
                let many = if f.nullable {
                    quote! {
                        let mut __list = ::std::vec::Vec::new();
                        let mut __blank = false;
                        for __v in values {
                            match #many_item {
                                ::core::option::Option::Some(__n) => __list.push(__n),
                                ::core::option::Option::None => __blank = true,
                            }
                        }
                    }
                } else {
                    quote! {
                        let __list: ::std::vec::Vec<#ty> = values
                            .into_iter()
                            .map(|__v| #many_item)
                            .collect();
                        let __blank = false;
                    }
                };
                let bound = if f.nullable {
                    quote! {
                        let ::core::option::Option::Some(__n) = #value_call else {
                            return #p::Cond::any_of(::core::iter::empty());
                        };
                    }
                } else {
                    quote! { let __n = #value_call; }
                };
                let like = if type_text(ty) == "String" {
                    quote! {
                        /// `self LIKE pattern` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn like(self, pattern: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let value = pattern;
                            #bound
                            #p::Text::like(self, __n)
                        }

                        /// `self NOT LIKE pattern` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn not_like(self, pattern: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let value = pattern;
                            #bound
                            #p::Text::not_like(self, __n)
                        }
                    }
                } else {
                    quote! {}
                };
                Some(quote! {
                    impl #module::#ident {
                        /// `where(col: value)` through `#[column(normalize = ..)]` (Rails normalizes
                        /// the value of a finder): a blank value that normalizes to nothing is `IS NULL`.
                        #[must_use]
                        #[inline]
                        pub fn eq(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __n = #norm;
                            #one_eq
                        }

                        /// `where.not(col: value)` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn ne(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __n = #norm;
                            #one_ne
                        }

                        /// `not_in_list` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn not_in_list<I, V>(self, values: I) -> #p::Cond<<Self as #p::IntoExpr>::Scope>
                        where
                            I: ::core::iter::IntoIterator<Item = V>,
                            V: ::core::convert::Into<#ty>,
                        {
                            #many
                            let __out = #p::Compare::not_in_list(self, __list);
                            if __blank {
                                #p::Cond::all_of([__out, #p::Compare::is_not_null(self)])
                            } else {
                                __out
                            }
                        }

                        /// `self > value` through the column's normalizer; a value that
                        /// normalizes to nothing compares with NULL, which matches no row.
                        #[must_use]
                        #[inline]
                        pub fn gt(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::gt(self, __n)
                        }

                        /// `self >= value` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn ge(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::ge(self, __n)
                        }

                        /// `self < value` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn lt(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::lt(self, __n)
                        }

                        /// `self <= value` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn le(self, value: impl ::core::convert::Into<#ty>) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            #bound
                            #p::Compare::le(self, __n)
                        }

                        /// `low <= self <= high` through the column's normalizer.
                        #[must_use]
                        #[inline]
                        pub fn between(
                            self,
                            low: impl ::core::convert::Into<#ty>,
                            high: impl ::core::convert::Into<#ty>,
                        ) -> #p::Cond<<Self as #p::IntoExpr>::Scope> {
                            let __lo = {
                                let value = low;
                                #bound
                                __n
                            };
                            let __hi = {
                                let value = high;
                                #bound
                                __n
                            };
                            #p::Compare::between(self, __lo, __hi)
                        }
                        #like

                        /// `where(col: [values])` through the column's normalizer; a value that
                        /// normalizes to nothing adds `OR col IS NULL`.
                        #[must_use]
                        #[inline]
                        pub fn in_list<I, V>(self, values: I) -> #p::Cond<<Self as #p::IntoExpr>::Scope>
                        where
                            I: ::core::iter::IntoIterator<Item = V>,
                            V: ::core::convert::Into<#ty>,
                        {
                            #many
                            let __in = #p::Compare::in_list(self, __list);
                            if __blank {
                                #p::Cond::any_of([__in, #p::Compare::is_null(self)])
                            } else {
                                __in
                            }
                        }
                    }
                })
            })
            .collect();
        let blank = self.writable.then(|| {
            quote! {
                impl #p::Blank for #model {
                    type Shape = #krate::Build<#model>;
                    #[inline]
                    fn blank() -> Self::Shape {
                        #model::new()
                    }
                }
                impl #p::Instantiable for #model {
                    type Shape = #krate::Build<#model>;
                    #[inline]
                    fn instantiate() -> Self::Shape {
                        #model::new()
                    }
                }
            }
        });
        let normalize_impl = (!normalize_fns.is_empty())
            .then(|| quote! { impl #model { #(#normalize_fns)* } #(#normalize_cmp)* });
        // `strict_loading_mode = "n_plus_one_only"`: a plain
        // record lazy-loads, and the rows a `has_many` reads come back strict (`NPlusOneRecord`).
        // The inherent methods shadow `Record`'s, so the mode applies to `row.related(..)` of the model.
        let n_plus_one_impl = self.n_plus_one.then(|| {
            // Without `strict_loading_by_default` the record answers as any other does.
            let marked = self.n_plus_one_strict.then(|| quote! {
                /// Rails `strict_loading?`: a row of this model is strict-loading (`n_plus_one_only`).
                #[must_use]
                #[inline]
                pub const fn is_strict_loading(&self) -> bool {
                    true
                }
            });
            quote! {
                impl #model {
                    /// The mode's `related`: reads any association; a collection's rows come back strict, a single row in the mode.
                    #[inline]
                    pub fn related<R>(&self, relation: R) -> <R::Card as #krate::__private::Cardinality>::RowsInN<R>
                    where
                        R: #krate::__private::Relation<Source = #model>,
                    {
                        #krate::__private::related_of::<#krate::__private::ModeNPlusOneDeclared, _, _>(self, relation, false)
                    }

                    /// [`Self::related`] without the target's default scope.
                    #[inline]
                    pub fn related_unscoped<R>(&self, relation: R) -> <R::Card as #krate::__private::Cardinality>::RowsInN<R>
                    where
                        R: #krate::__private::Relation<Source = #model>,
                    {
                        #krate::__private::related_unscoped_of::<#krate::__private::ModeNPlusOneDeclared, _, _>(self, relation, false)
                    }

                    /// [`Self::related`] of a `through` relation.
                    #[inline]
                    pub fn related_through<R>(
                        &self,
                        relation: R,
                    ) -> #krate::__private::Query<
                        R::Target,
                        R::Scope,
                        (#krate::__private::CollectionMark, #krate::__private::LazyLoads<R>),
                    >
                    where
                        R: #krate::__private::ThroughScope<Source = #model, Card = #krate::__private::Many>,
                    {
                        #krate::__private::related_through_of::<#krate::__private::ModeNPlusOneDeclared, _, _>(self, relation, false)
                    }

                    #marked

                    /// Rails `strict_loading_all?`: the mode of this model is `n_plus_one_only`.
                    #[must_use]
                    #[inline]
                    pub const fn is_strict_loading_all(&self) -> bool {
                        false
                    }

                    /// Rails `strict_loading_n_plus_one_only?`.
                    #[must_use]
                    #[inline]
                    pub const fn is_strict_loading_n_plus_one_only(&self) -> bool {
                        true
                    }
                }
            }
        });
        quote! {
            #normalize_impl
            #n_plus_one_impl
            #(#tokens)*

            #[allow(non_upper_case_globals, dead_code, clippy::new_ret_no_self)]
            impl #model {
                #(#consts)*

                #attribute_names

                /// Every relation declared on this model, described (Rails'
                /// `reflect_on_all_associations`), in declaration order.
                #[inline]
                pub fn relation_infos() -> ::std::vec::Vec<#krate::RelationInfo> {
                    #krate::RelationInfo::__all(const { &[#(#relation_infos),*] })
                }

                /// The keys of every store column, by column field in declaration order (Rails
                /// `stored_attributes`): the keys named in `#[column(stored(..))]`.
                #[inline]
                pub fn stored_attributes() -> ::std::vec::Vec<(&'static str, &'static [&'static str])> {
                    // Rails raises `ConfigurationError` for `store_accessor` on a column that is neither
                    // serialized nor a structured type: here the column's type must be a store document.
                    fn needs_store<T: #krate::serialized::Stored>() {}
                    #(#store_checks)*
                    ::std::vec![#(#stored_attrs),*]
                }

                #create
            }

            #blank
        }
    }

    // -- NewPost<State> ------------------------------------------------------
}
