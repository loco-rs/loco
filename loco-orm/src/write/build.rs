//! `Post::new().set(Post::title, "Hello").create(db)`: the create builder, one type for every
//! model. The columns a new row must be given are checked when it is written.

use std::marker::PhantomData;

use crate::col::Virtual;
use crate::error::{ErrorKind, ValidationErrors};
use crate::exec::{Executor, Suits};
use crate::expr::{split_key, split_key_owned, Assign, MorphAssign, Value};
use crate::load::Relation;
use crate::model::{Column, Keyed, Model, Morph};
use crate::types::{Bind, LogicalType, NotNull, Nullable, SqlType};
use crate::validate::{ChildCheck, ContextName, DecimalInput, Valid, ValidationContext, CONTEXT};
use crate::write::assoc::{linked_sets, one_hop, Assoc, BelongsToOf};
use crate::write::dirty::{new_record_change_to, new_record_changes, AttributeChange, Key, Saved};
use crate::write::{NewRow, PartialRow, SKIP_VALIDATION};
use crate::Result;

/// A new record being built (Rails `Post.new` before `save`): `Post::new()` starts it with the
/// model's defaults, `.set(column, value)` fills a column, `.create(db)` inserts it. A column the
/// row must be given and was not is `Error::Validation` (`Blank`) when it is written.
///
/// A nullable column set to `None` inserts NULL; one left unset is the database default.
#[must_use = "a new record does nothing until `.create(db)` is awaited"]
pub struct Build<M> {
    values: Vec<(&'static str, Bind)>,
    model: PhantomData<fn() -> M>,
}

impl<M> Clone for Build<M> {
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            model: PhantomData,
        }
    }
}

/// What `.set(column, value)` takes for a column: a NOT NULL one a value of its type, a nullable
/// one also `Some(..)` or `None`. `W` is an inferred witness, as for [`Assign`].
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "column `{C}` cannot be set to `{Self}`",
    label = "expected a value of the column's type"
)]
pub trait BuildValue<C: Column, N, W> {
    #[doc(hidden)]
    fn build_bind(self) -> Bind;
}

impl<C: Column<Null = NotNull>, V: Value<C::Label, C::Type>> BuildValue<C, NotNull, ()> for V {
    fn build_bind(self) -> Bind {
        Value::<C::Label, C::Type>::into_bind(self)
    }
}

impl<C: Column<Null = Nullable>, V: Assign<C, W>, W> BuildValue<C, Nullable, W> for V {
    fn build_bind(self) -> Bind {
        Assign::<C, W>::assign_bind(self)
    }
}

/// What `.set(key, value)` takes: a column and a value for it, or a `belongs_to` and the record it
/// points at. A `has_one` keeps its key on the other row, and a `#[polymorphic]` reference is
/// [`set_morph`](Build::set_morph). `W` is an inferred witness.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`.set` takes a column of `{M}` and a value, or a `belongs_to` of `{M}` and `&record`",
    label = "not a column of `{M}`, nor a `belongs_to` given a `&` of its target",
    note = "a `has_one` keeps its key on the other row; a polymorphic reference is `.set_morph`"
)]
pub trait SetKey<M, V, W> {
    #[doc(hidden)]
    fn __put(self, value: V, values: &mut Vec<(&'static str, Bind)>);
}

impl<C: Column, V: BuildValue<C, C::Null, W>, W> SetKey<C::Model, V, (W,)> for C {
    fn __put(self, value: V, values: &mut Vec<(&'static str, Bind)>) {
        values.push((C::NAME, value.build_bind()));
    }
}

impl<'t, R> SetKey<R::Source, &'t R::Target, ()> for R
where
    R: Relation + for<'a> Assoc<Proxy<'a> = BelongsToOf<'a, R>>,
    R::Target: Keyed,
{
    fn __put(self, target: &'t R::Target, values: &mut Vec<(&'static str, Bind)>) {
        values.extend(linked_sets::<R>(&one_hop::<R>(), target));
    }
}

impl<M: Model> Build<M> {
    /// A builder holding `values` (`Post::new()` starts from the model's defaults).
    #[doc(hidden)]
    pub fn __start(values: Vec<(&'static str, Bind)>) -> Self {
        Self {
            values,
            model: PhantomData,
        }
    }

    /// Set a column (Rails `post.title = ..`), or point a `belongs_to` at a record (Rails
    /// `book.author = author`: its foreign key columns take the record's key). A later call for
    /// the same column wins.
    pub fn set<K, V, W>(mut self, key: K, value: V) -> Self
    where
        K: SetKey<M, V, W>,
    {
        key.__put(value, &mut self.values);
        self
    }

    /// Set a polymorphic reference (Rails `comment.commentable = post`): its kind and its key.
    /// An optional one also takes `None`, which writes both NULL.
    pub fn set_morph<P, V, W>(mut self, field: P, value: V) -> Self
    where
        P: Morph<Model = M>,
        V: MorphAssign<P::Key, W>,
    {
        let _ = field;
        put_morph::<P>(&mut self.values, value.into_morph());
        self
    }

    /// Set a `#[transient(decimal(..))]` attribute, cast as Rails' decimal attribute.
    pub fn set_decimal<C: Column<Model = M>>(
        mut self,
        column: C,
        value: impl Into<DecimalInput>,
    ) -> Self {
        let _ = column;
        self.values
            .push((C::NAME, M::__cast_decimal(C::NAME, value.into())));
        self
    }

    /// Run the rules of this context as well (Rails `save(context: :name)`).
    pub fn context(mut self, context: impl ValidationContext) -> Self {
        let mask = M::__context_mask(context.context_name());
        self.values.push((CONTEXT, Bind::I64(mask.cast_signed())));
        self
    }

    /// Create without running the model's `#[validate]` rules (Rails `save(validate: false)`).
    pub fn skip_validation(mut self) -> Self {
        self.values.push((SKIP_VALIDATION, Bind::Bool(true)));
        self
    }

    /// Mark a `#[transient]` attribute changed whatever its value (Rails
    /// `attribute_will_change!` of a virtual attribute of a new record): it is in `changes`,
    /// and nothing of it is written.
    pub fn will_change<C: Column<Model = M> + Virtual>(mut self, column: C) -> Self {
        let _ = column;
        self.values
            .push((C::FORCED, Bind::Null(<C::Type as SqlType>::LOGICAL)));
        self
    }

    /// The values the write sends: generated columns filled, normalizers run.
    fn generated(&self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.values.clone())
    }

    /// The values to insert, or `Blank` for each column the row must be given and was not.
    fn finished(self) -> Result<Vec<(&'static str, Bind)>> {
        let values = M::__generated(self.values);
        match missing::<M>(&values) {
            Some(errors) => Err(crate::Error::Validation(errors)),
            None => Ok(values),
        }
    }

    /// Insert the row and return it as the database stored it.
    pub async fn create<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        crate::write::insert::<M, E>(self.finished()?, db).await
    }

    /// Like `create`, and the result also holds what the insert changed (`saved_changes`
    /// after `create`).
    pub async fn create_saved<E>(self, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        crate::write::insert_saved::<M, E>(self.finished()?, db).await
    }

    /// Insert the row without reading it back: the number of rows inserted, which is 1.
    pub async fn insert<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        crate::write::insert_only::<M, E>(self.finished()?, db).await
    }

    /// Whether the row passes the model's `#[validate]` rules, without writing (Rails `valid?`
    /// on a new record). A column the row must be given and was not is `Blank`.
    ///
    /// # Errors
    /// The rules that failed.
    pub fn validate(&self) -> std::result::Result<(), ValidationErrors> {
        self.check_in(None)
    }

    /// Like `validate`, and also the rules that query the database (`unique`), on `db`.
    ///
    /// # Errors
    /// The rules that failed, or the query's error.
    pub async fn validate_with<E: Executor>(&self, db: &E) -> Result<()> {
        let values = self.generated();
        if let Some(errors) = missing::<M>(&values) {
            return Err(crate::Error::Validation(errors));
        }
        crate::write::validate_new_with::<M, E>(&values, db).await
    }

    /// `validate` and the children this record would be saved with, checked against their
    /// relations' `validate` and `size(..)` (`valid?` with `validates_associated` /
    /// `validates_size_of`).
    ///
    /// # Errors
    /// The rules that failed.
    pub fn validate_children(
        &self,
        children: impl ChildCheck,
    ) -> std::result::Result<(), ValidationErrors> {
        self.children_in(None, children)
    }

    /// [`validate_children`](Self::validate_children) in a named context (Rails `valid?(:name)`
    /// with `validates_associated`).
    ///
    /// # Errors
    /// The rules that failed.
    pub fn validate_children_in(
        &self,
        context: impl ValidationContext,
        children: impl ChildCheck,
    ) -> std::result::Result<(), ValidationErrors> {
        self.children_in(Some(context.context_name()), children)
    }

    fn children_in(
        &self,
        context: Option<ContextName>,
        children: impl ChildCheck,
    ) -> std::result::Result<(), ValidationErrors> {
        let mut errors = self.check_in(context).err().unwrap_or_default();
        errors.children_in(children, context);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Rails `attribute_present?` of an unsaved record.
    #[must_use]
    pub fn present<C: Column<Model = M>>(&self, column: C) -> bool {
        crate::Attribute::present(&self.attribute(column))
    }

    /// Rails `title?` of an unsaved record.
    #[must_use]
    pub fn predicate<C: Column<Model = M>>(&self, column: C) -> bool {
        crate::Attribute::predicate(&self.attribute(column))
    }

    /// The value set for `name`, the last one when it was set twice.
    fn bind_of(&self, name: &str) -> Option<&Bind> {
        self.values
            .iter()
            .rev()
            .find(|(column, _)| *column == name)
            .map(|(_, bind)| bind)
    }

    /// Every column's value as the builder holds it, in column order (Rails
    /// `attributes_for_database` of an unsaved record): the one set, else the default `new()`
    /// holds, else NULL.
    #[must_use]
    pub fn attribute_binds(&self) -> Vec<Bind> {
        M::COLUMNS
            .iter()
            .map(|column| {
                self.bind_of(column.name)
                    .map_or(Bind::Null(column.logical), Clone::clone)
            })
            .collect()
    }

    /// The value the builder holds for a column, as a Rails reader on an unsaved record answers
    /// it; `None` when the column is unset or set to NULL.
    #[must_use]
    pub fn attribute<C: Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        let _ = column;
        let bind = self.bind_of(C::NAME)?;
        // The value as the write will store it (`normalize`, `precision`).
        let bind = M::__normalize(C::NAME, bind.clone());
        <C::Type as SqlType>::from_bind(&bind)
    }

    /// Every column the builder sets, with the value before (NULL: a new record's was) and the
    /// one to write (`topic.changes` of `Topic.new(title: ..)`).
    #[must_use]
    pub fn changes(&self) -> Vec<AttributeChange<M>> {
        new_record_changes::<M>(&self.values)
    }

    /// Whether the builder sets the column (`will_save_change_to_attribute?` of a new record).
    #[must_use]
    pub fn will_save_change_to<C: Column<Model = M>>(&self, column: C) -> bool {
        self.attribute_change(column).is_some()
    }

    /// The value before (NULL) and the one the builder writes, for a column it sets.
    #[must_use]
    pub fn attribute_change<C: Column<Model = M>>(
        &self,
        column: C,
    ) -> Option<(Option<C::Type>, Option<C::Type>)> {
        let _ = column;
        new_record_change_to::<M, C>(&self.values)
    }

    /// Whether the builder changes the key of a document column (Rails `color_changed?`).
    #[must_use]
    pub fn will_save_change_to_key<T: Default, V: PartialEq>(&self, key: Key<M, T, V>) -> bool {
        self.attribute_change_key(key).is_some()
    }

    /// The key's value before (the default document's) and after (Rails `color_change`).
    #[must_use]
    pub fn attribute_change_key<T: Default, V: PartialEq>(
        &self,
        key: Key<M, T, V>,
    ) -> Option<(V, V)> {
        key.__of_changes(&self.changes())
    }

    /// The key's value of a new record before it is set (Rails `color_was`): `None` until the
    /// column is set.
    #[must_use]
    pub fn attribute_was_key<T: Default, V: PartialEq>(&self, key: Key<M, T, V>) -> Option<V> {
        key.__was_of_changes(&self.changes())
    }
}

/// `Blank` for each column of `M::REQUIRED` the values leave unset.
fn missing<M: Model>(values: &[(&'static str, Bind)]) -> Option<ValidationErrors> {
    let mut errors = ValidationErrors::new();
    for column in M::REQUIRED {
        if !values.iter().any(|(name, _)| name == column) {
            errors.add_kind_named(column, ErrorKind::Blank);
        }
    }
    (!errors.is_empty()).then_some(errors)
}

impl<M: Model> NewRow<M> for Build<M> {
    fn __values(self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.values)
    }
}

impl<M: Model> PartialRow<M> for Build<M> {
    fn __partial(self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.values)
    }
}

impl<M: Model> Valid for Build<M> {
    type Model = M;

    fn check(&self) -> std::result::Result<(), ValidationErrors> {
        self.check_in(None)
    }

    fn check_in(&self, context: Option<ContextName>) -> std::result::Result<(), ValidationErrors> {
        let mut values = self.generated();
        let missing = missing::<M>(&values);
        if let Some(name) = context {
            let mask = M::__context_mask(name);
            values.push((CONTEXT, Bind::I64(mask.cast_signed())));
        }
        let mut errors = crate::write::validate_new::<M>(&values)
            .err()
            .unwrap_or_default();
        if let Some(missing) = missing {
            errors.merge(&missing);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// The pairs a polymorphic reference writes: its kind and its key, or NULL for both.
#[doc(hidden)]
pub fn put_morph<P: Morph>(values: &mut Vec<(&'static str, Bind)>, key: Option<P::Key>) {
    let shared = P::SHARED.iter().any(|shared| *shared);
    match key {
        Some(key) => {
            let (stored, id) = P::__parts(key);
            values.push((P::TYPE_COLUMN, Bind::Text(stored.to_string())));
            if shared {
                let own = split_key_owned(P::ID_COLUMNS, P::SHARED, id);
                values.extend(own);
            } else {
                values.extend(split_key(P::ID_COLUMNS, id));
            }
        }
        None => {
            values.push((P::TYPE_COLUMN, Bind::Null(LogicalType::Text)));
            for (at, column) in P::ID_COLUMNS.iter().enumerate() {
                if !P::SHARED.get(at).copied().unwrap_or(false) {
                    values.push((column, Bind::Null(P::NULL_ID)));
                }
            }
        }
    }
}
