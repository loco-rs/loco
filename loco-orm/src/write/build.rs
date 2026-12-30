//! `Post::new().set(Post::title, "Hello").create().on(&db)`: the create builder, one type for every
//! model. The columns a new row must be given are checked when it is written.

use std::marker::PhantomData;
use std::sync::OnceLock;

use crate::col::Virtual;
use crate::error::{Error, ErrorKind, Result, ValidationErrors};
use crate::exec::{Erased, Executor, Suits};
use crate::expr::{split_key, split_key_owned, Assign, MorphAssign, Value};
use crate::load::Relation;
use crate::model::{Column, Keyed, Model, Morph};
use crate::types::{
    AttributeInput, Bind, Decimal, EnumLabels, LogicalType, NotNull, Nullable, SqlType,
};
use crate::validate::{
    ChildCheck, ContextName, DecimalInput, Valid, ValidationContext, CONTEXT, FLOATED, TEXTUAL,
    UNKNOWN,
};
use crate::write::assoc::{linked_sets, one_hop, Assoc, BelongsToOf};
use crate::write::dirty::{
    new_record_change_to, new_record_changes, AttributeChange, Key, Saved, Writes,
};
use crate::write::input::{
    assembled, cast, composed_parts, AssembledInput, Cast, CastInput, ComposedParts, Inputs,
};
use crate::write::row::New;
use crate::write::{NewRow, PartialRow, SKIP_VALIDATION};

/// A new record being built (Rails `Post.new` before `save`): `Post::new()` starts it with the
/// model's defaults, `.set(column, value)` fills a column, `.create().on(&db)` inserts it. A column the
/// row must be given and was not is `Error::Validation` (`Blank`) when it is written.
///
/// A nullable column set to `None` inserts NULL; one left unset is the database default.
#[must_use = "a new record does nothing until `.create().on(&db)` is awaited"]
pub struct Build<M> {
    values: Vec<(&'static str, Bind)>,
    /// `values` with the digest of an assigned password, once something has read it.
    hashed: OnceLock<Vec<(&'static str, Bind)>>,
    /// The untyped values given with `assign`.
    inputs: Inputs,
    model: PhantomData<fn() -> M>,
}

impl<M> Clone for Build<M> {
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            hashed: self.hashed.clone(),
            inputs: self.inputs.clone(),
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

/// What `.set(key, value)` takes: a column and a value for it, a `belongs_to` and the record it
/// points at, a `#[polymorphic]` reference and its target, or a decimal column and a
/// [`DecimalInput`] to cast. A `has_one` keeps its key on the other row. `W` is an inferred
/// witness; its shapes differ per impl, which keeps the impls apart.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`.set` takes a column of `{M}` and a value, or a `belongs_to` of `{M}` and `&record`",
    label = "not a column of `{M}`, nor a `belongs_to` given a `&` of its target",
    note = "a `has_one` keeps its key on the other row"
)]
pub trait SetKey<M, V, W> {
    /// Whether `__put` starts from what `values` holds.
    #[doc(hidden)]
    const READS: bool = false;
    #[doc(hidden)]
    fn __put(self, value: V, values: &mut Vec<(&'static str, Bind)>);
}

impl<C: Column, V: BuildValue<C, C::Null, W>, W> SetKey<C::Model, V, (W,)> for C {
    fn __put(self, value: V, values: &mut Vec<(&'static str, Bind)>) {
        values.push((C::NAME, value.build_bind()));
    }
}

#[diagnostic::do_not_recommend]
impl<M, D, V, X> SetKey<M, X, Writes> for Key<M, D, V, Writes>
where
    M: Model,
    D: Default,
    X: Into<V>,
{
    const READS: bool = true;
    fn __put(self, value: X, values: &mut Vec<(&'static str, Bind)>) {
        let name = self.column_name();
        let held = values.iter().rev().find(|(column, _)| *column == name);
        let bind = self.written(held.map(|(_, bind)| bind), value.into());
        values.push((name, bind));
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

impl<P: Morph, V: MorphAssign<P::Key, W>, W> SetKey<P::Model, V, [W; 1]> for P {
    fn __put(self, value: V, values: &mut Vec<(&'static str, Bind)>) {
        put_morph::<P>(values, value.into_morph());
    }
}

impl<C: Column<Type = Decimal>> SetKey<C::Model, DecimalInput, DecimalInput> for C {
    fn __put(self, value: DecimalInput, values: &mut Vec<(&'static str, Bind)>) {
        let cast = C::Model::__cast_decimal(C::NAME, value.clone());
        if value.floats(&cast) {
            values.push((FLOATED, cast.clone()));
        }
        let text = value.textual(C::NAME, &cast);
        values.push((C::NAME, cast));
        values.extend(text.map(|text| (TEXTUAL, text)));
    }
}

#[loco_orm_macros::terminals]
impl<M: Model> Build<M> {
    /// A builder holding `values` (`Post::new()` starts from the model's defaults).
    #[doc(hidden)]
    pub fn __start(values: Vec<(&'static str, Bind)>) -> Self {
        Self {
            values,
            hashed: OnceLock::new(),
            inputs: Inputs::default(),
            model: PhantomData,
        }
    }

    /// Set a column (Rails `post.title = ..`), point a `belongs_to` at a record (Rails
    /// `book.author = author`: its foreign key columns take the record's key) or a polymorphic
    /// reference at its target (`None` writes both NULL), or cast a [`DecimalInput`] into a
    /// decimal column as Rails' decimal attribute does. A [`Key`] that [`writes`](Key::writes) changes that key of
    /// the document. A later call for the same column wins.
    pub fn set<K, V, W>(mut self, key: K, value: V) -> Self
    where
        K: SetKey<M, V, W>,
    {
        let values = self.values_mut();
        if values.capacity() == 0 {
            // Every column and the mark `Create::started` adds; a wide table's rows may set few.
            values.reserve((M::COLUMNS.len() + 1).min(16));
        }
        let before = values.len();
        key.__put(value, values);
        if const { !M::PASSWORDS.is_empty() }
            && let Some((name, _)) = values.get(before)
        {
            crate::password::cleared::<M, _>(values, name);
        }
        self
    }

    /// Set a column by an untyped value, cast as Rails casts what is assigned: `"12"` in an integer column is
    /// 12, `"0"` in a boolean one is `false`, an enum takes its label or its stored value.
    /// [`before_type_cast`](Self::before_type_cast) answers `input` from then on.
    ///
    /// # Errors
    /// For a value the column's type refuses, such as a label no variant of an enum has.
    pub fn assign<C>(self, _column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = M, Type: CastInput>,
    {
        let input = input.into();
        let value = cast::<C>(input.clone())?;
        Ok(self.put_input(C::NAME, Some(input), value))
    }

    /// [`assign`](Self::assign) of an enum column that takes any value (Rails `enum .., validate: true`): one that names
    /// no variant leaves the column NULL, and is an `inclusion` error of [`validate`](Self::validate) and of the create.
    ///
    /// # Errors
    /// None for an enum: `assign_validated` answers a `Result` as `assign` does.
    pub fn assign_validated<C>(self, column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = M, Type: CastInput + EnumLabels>,
    {
        let input = input.into();
        match cast::<C>(input.clone()) {
            Err(Error::UnstorableValue { .. }) => {
                let null = Cast::<C::Type>::NIL;
                let mut build = self.put_input(C::NAME, Some(input), null);
                build
                    .values_mut()
                    .push((UNKNOWN, Bind::Text(C::NAME.to_owned())));
                Ok(build)
            }
            _ => self.assign(column, input),
        }
    }

    /// Set a date or time by its parts, as an HTML form sends them (Rails' multiparameter attributes):
    /// `Post::new().assign_parts(Post::written_on, [("written_on(1i)", "2004"), ("written_on(2i)", "6"), ..])?`. The pairs
    /// of other attributes are left alone, so the whole form can be given; blank parts make NULL.
    /// A [`Zoned`](crate::zone::Zoned) column reads them in the current zone, any other in UTC, whatever the default zone of the connection.
    ///
    /// # Errors
    /// [`Error::MultiparameterAssignment`] for parts that make no value.
    pub fn assign_parts<C, K, V>(
        self,
        _column: C,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self>
    where
        C: Column<Model = M, Type: AssembledInput>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        Ok(match assembled::<C, K, V>(pairs)? {
            Some(value) => self.put_input(C::NAME, None, value),
            None => self,
        })
    }

    /// Set the columns of a value object by its parts (Rails `"address(1)" => "The Street"` of a
    /// `composed_of :address`): the parts of its [`aggregate`](crate::query::Composed::aggregate) name, given to
    /// [`ComposedParts::from_parts`].
    ///
    /// # Errors
    /// [`Error::MultiparameterAssignment`] for parts that make no value object.
    pub fn assign_composed_parts<V, K, T>(
        mut self,
        pairs: impl IntoIterator<Item = (K, T)>,
    ) -> Result<Self>
    where
        V: ComposedParts<M>,
        K: AsRef<str>,
        T: AsRef<str>,
    {
        if let Some(parts) = composed_parts::<M, V, K, T>(pairs)? {
            let sets = parts.into_iter().map(|part| (part.column, part.bind));
            self.values_mut().extend(sets);
        }
        Ok(self)
    }

    fn put_input<C: SqlType>(
        mut self,
        column: &'static str,
        given: Option<AttributeInput>,
        value: Cast<C>,
    ) -> Self {
        let bind = value.bind();
        let text = match &given {
            Some(AttributeInput::Text(text)) => crate::validate::textual(column, text, &bind),
            _ => None,
        };
        self.inputs.note(column, given, bind.clone(), value);
        let values = self.values_mut();
        values.push((column, bind));
        values.extend(text.map(|text| (TEXTUAL, text)));
        crate::password::cleared::<M, _>(values, column);
        self
    }

    /// Rails `<attr>_before_type_cast`: the value [`assign`](Self::assign) was given for the column, else what the
    /// column holds, as the database stores it.
    #[must_use]
    pub fn before_type_cast<C: Column<Model = M>>(&self, _column: C) -> AttributeInput {
        self.bind_of(C::NAME).map_or(AttributeInput::Nil, |now| {
            self.inputs.before_type_cast(C::NAME, now)
        })
    }

    /// Rails `<attr>_came_from_user?`: the column was set, and not from parts.
    #[must_use]
    pub fn came_from_user<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.bind_of(C::NAME)
            .is_some_and(|now| !self.inputs.assembled(C::NAME, now))
    }

    /// The values, with the digest of an assigned password: made here on the first read, so that a
    /// create nobody read a digest from can make it off the async workers.
    fn read(&self) -> &Vec<(&'static str, Bind)> {
        let read = const {
            if M::PASSWORDS.is_empty() {
                Self::as_given
            } else {
                Self::with_digests as fn(&Self) -> &Vec<(&'static str, Bind)>
            }
        };
        read(self)
    }

    const fn as_given(&self) -> &Vec<(&'static str, Bind)> {
        &self.values
    }

    fn with_digests(&self) -> &Vec<(&'static str, Bind)> {
        if !crate::password::unsettled::<M, _>(&self.values) {
            return &self.values;
        }
        self.hashed.get_or_init(|| {
            let mut values = self.values.clone();
            crate::password::settle_here::<M, _>(&mut values);
            values
        })
    }

    /// The values to change: a digest that was read stays the one the create stores.
    fn values_mut(&mut self) -> &mut Vec<(&'static str, Bind)> {
        if let Some(hashed) = self.hashed.take() {
            self.values = hashed;
        }
        &mut self.values
    }

    /// The values the create starts from.
    fn into_values(self) -> Vec<(&'static str, Bind)> {
        self.hashed.into_inner().unwrap_or(self.values)
    }

    /// Run the rules of this context as well (Rails `save(context: :name)`).
    pub fn context(mut self, context: impl ValidationContext) -> Self {
        let mask = M::__context_mask(context.context_name());
        self.values_mut()
            .push((CONTEXT, Bind::I64(mask.cast_signed())));
        self
    }

    /// Create without running the model's `#[validate]` rules (Rails `save(validate: false)`).
    pub fn skip_validation(mut self) -> Self {
        self.values_mut().push((SKIP_VALIDATION, Bind::Bool(true)));
        self
    }

    /// Mark a `#[transient]` attribute changed whatever its value (Rails
    /// `attribute_will_change!` of a virtual attribute of a new record): it is in `changes`,
    /// and nothing of it is written.
    pub fn will_change<C: Column<Model = M> + Virtual>(mut self, column: C) -> Self {
        let _ = column;
        self.values_mut()
            .push((C::FORCED, Bind::Null(<C::Type as SqlType>::LOGICAL)));
        self
    }

    /// The values the write sends: generated columns filled, normalizers run.
    fn generated(&self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.read().clone())
    }

    /// The values the write starts from, marked as a row that needs its required columns.
    pub(crate) fn finished(self) -> Vec<(&'static str, Bind)> {
        let mut values = M::__generated(self.into_values());
        values.push((crate::write::REQUIRED, Bind::Bool(true)));
        values
    }

    /// The digest of a password set here is made now instead of at the write (it takes tens of
    /// milliseconds, on another thread). A write hashes before it takes a connection; call this
    /// before a transaction of your own, which holds one. Nothing else changes.
    ///
    /// # Errors
    /// [`Error::PasswordQueueFull`](crate::Error::PasswordQueueFull) when too many callers wait to hash a password already.
    pub async fn hash_passwords(mut self) -> Result<Self> {
        self.values = crate::password::settled::<M, _>(std::mem::take(self.values_mut())).await?;
        Ok(self)
    }

    /// Insert the row and return it as the database stored it.
    pub async fn create<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        let given = M::__generated(self.into_values());
        super::insert_boxed(New::of::<M>(), true, given, Erased::new(db))
            .await?
            .taken()
    }

    /// Like `create`, and the result also holds what the insert changed (`saved_changes`
    /// after `create`).
    pub async fn create_saved<E>(self, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        crate::write::insert_saved::<M, E>(self.finished(), db).await
    }

    /// Insert the row without reading it back: the number of rows inserted, which is 1.
    pub async fn insert<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<M as Model>::Write>,
    {
        crate::write::insert_only::<M, E>(self.finished(), db).await
    }

    /// Whether the row passes the model's `#[validate]` rules, without writing (Rails `valid?`
    /// on a new record). Only the declared rules run: a NOT NULL column left unset fails at
    /// `create`, as the insert would.
    pub fn validate(&self) -> std::result::Result<(), ValidationErrors> {
        self.check_in(None)
    }

    /// Like `validate`, and also the rules that query the database (`uniqueness`), on `db`.
    pub async fn validate_with<E: Executor>(&self, db: &E) -> Result<()> {
        let given = self.hashed.get().unwrap_or(&self.values).clone();
        let values = crate::password::settled::<M, _>(M::__generated(given)).await?;
        crate::write::validate_new_with::<M, E>(&values, db).await
    }

    /// `validate` and the children this record would be saved with, checked against their
    /// relations' `validate` and `size(..)` (`valid?` with `validates_associated` /
    /// `validates_size_of`). The context is `create`, as for every new record.
    pub fn validate_children(
        &self,
        children: impl ChildCheck,
    ) -> std::result::Result<(), ValidationErrors> {
        self.children_in(None, children)
    }

    /// [`validate_children`](Self::validate_children) in a named context (Rails `valid?(:name)`
    /// with `validates_associated`).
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
        // Rails `valid?` of a new record is in the context `:create`.
        errors.children_in(
            children,
            context.or_else(|| {
                Some(ValidationContext::context_name(
                    crate::validate::Context::Create,
                ))
            }),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Rails `attribute_present?` of an unsaved record.
    #[must_use]
    pub fn present<C: Column<Model = M>>(&self, column: C) -> bool {
        crate::present::Attribute::present(&self.attribute(column))
    }

    /// Rails `title?` of an unsaved record.
    #[must_use]
    pub fn predicate<C: Column<Model = M>>(&self, column: C) -> bool {
        crate::present::Attribute::predicate(&self.attribute(column))
    }

    /// The value set for `name`, the last one when it was set twice.
    fn bind_of(&self, name: &str) -> Option<&Bind> {
        let values = if crate::password::is_digest::<M>(name) {
            self.read()
        } else {
            &self.values
        };
        values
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

    /// The ciphertext a write would store for an encrypted column (Rails `ciphertext_for` of a new record). `None`
    /// for a column that is not encrypted, and for one that is unset or NULL.
    #[must_use]
    pub fn ciphertext_for<C: Column<Model = M>>(&self, _column: C) -> Option<String> {
        crate::model::column_info(M::COLUMNS, C::NAME)?.encryption?;
        match self.bind_of(C::NAME)? {
            Bind::Text(text) => Some(text.clone()),
            _ => None,
        }
    }

    /// The value the builder holds for a column, as a Rails reader on an unsaved record answers
    /// it; `None` when the column is unset or set to NULL.
    #[must_use]
    pub fn attribute<C: Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        let _ = column;
        let bind = self.bind_of(C::NAME)?;
        // The value as the write will store it (`normalize`, `precision`).
        let bind = M::__normalize(C::NAME, bind.clone());
        (self.inputs.value(C::NAME, &bind)).or_else(|| <C::Type as SqlType>::from_bind(&bind))
    }

    /// Every column the builder sets, with the value before (NULL: a new record's was) and the
    /// one to write (`topic.changes` of `Topic.new(title: ..)`).
    #[must_use]
    pub fn changes(&self) -> Vec<AttributeChange<M>> {
        new_record_changes::<M>(self.read())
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
        let values = if crate::password::is_digest::<M>(C::NAME) {
            self.read()
        } else {
            &self.values
        };
        new_record_change_to::<M, C>(values)
    }

    /// Whether the builder changes the key of a document column (Rails `color_changed?`).
    #[must_use]
    pub fn will_save_change_to_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> bool {
        self.attribute_change_key(key).is_some()
    }

    /// The key's value before (the default document's) and after (Rails `color_change`).
    #[must_use]
    pub fn attribute_change_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<(V, V)> {
        key.__of_changes(&self.changes())
    }

    /// The key's value of a new record before it is set (Rails `color_was`): `None` until the
    /// column is set.
    #[must_use]
    pub fn attribute_was_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<V> {
        key.__was_of_changes(&self.changes())
    }
}

/// Whether the values leave `column` unset.
fn unset(values: &[(&'static str, Bind)], column: &str) -> bool {
    !values.iter().any(|(name, _)| *name == column)
}

/// The model's required columns (`Model::REQUIRED`) the values of a new row leave unset: a `belongs_to` whose key is unset
/// `must exist`, any other column is `Blank`.
pub fn missing(
    model: &crate::facts::Facts,
    values: &[(&'static str, Bind)],
) -> Option<ValidationErrors> {
    if model.required.iter().all(|column| !unset(values, column)) {
        return None;
    }
    Some(add_missing(model, values, ValidationErrors::new()))
}

/// `failed`, and the columns [`missing`] reports that no failed rule names yet. The parents come first, as
/// Rails lists a `belongs_to` declared above the `validates` lines.
pub fn add_missing(
    model: &crate::facts::Facts,
    values: &[(&'static str, Bind)],
    failed: ValidationErrors,
) -> ValidationErrors {
    let named = |name: &str| failed.details().any(|(on, _, _)| on == name);
    let mut parents = ValidationErrors::new();
    let mut blank = ValidationErrors::new();
    for column in model.required {
        if !unset(values, column) || named(column) {
            continue;
        }
        match model.required_as.iter().find(|(key, _, _)| key == column) {
            Some((_, name, _)) if named(name) => {}
            Some((_, name, true)) => {
                if parents.details().all(|(on, _, _)| on != *name) {
                    parents.add_kind_named(name, ErrorKind::Required);
                }
            }
            _ => blank.add_kind_named(column, ErrorKind::Blank),
        }
    }
    parents.append(failed);
    parents.append(blank);
    parents
}

impl<M: Model> NewRow<M> for Build<M> {
    fn __values(self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.into_values())
    }
}

impl<M: Model> PartialRow<M> for Build<M> {
    fn __partial(self) -> Vec<(&'static str, Bind)> {
        M::__generated(self.into_values())
    }
}

impl<M: Model> Valid for Build<M> {
    type Model = M;

    fn check(&self) -> std::result::Result<(), ValidationErrors> {
        self.check_in(None)
    }

    fn check_in(&self, context: Option<ContextName>) -> std::result::Result<(), ValidationErrors> {
        let mut values = self.generated();
        if let Some(name) = context {
            let mask = M::__context_mask(name);
            values.push((CONTEXT, Bind::I64(mask.cast_signed())));
        }
        crate::write::validate_new::<M>(&values)
    }
}

/// The pairs a polymorphic reference writes: its kind and its key, or NULL for both.
#[doc(hidden)]
pub fn put_morph<P: Morph>(values: &mut Vec<(&'static str, Bind)>, key: Option<P::Key>) {
    let shared = P::SHARED.iter().any(|shared| *shared);
    if let Some(key) = key {
        let (stored, id) = P::__parts(key);
        values.push((P::TYPE_COLUMN, Bind::Text(stored.to_string())));
        if shared {
            let own = split_key_owned(P::ID_COLUMNS, P::SHARED, id);
            values.extend(own);
        } else {
            values.extend(split_key(P::ID_COLUMNS, id));
        }
    } else {
        values.push((P::TYPE_COLUMN, Bind::Null(LogicalType::Text)));
        for (at, column) in P::ID_COLUMNS.iter().enumerate() {
            if !P::SHARED.get(at).copied().unwrap_or(false) {
                values.push((column, Bind::Null(P::NULL_ID)));
            }
        }
    }
}
