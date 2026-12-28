//! `Model.new(..)` as a value: an unsaved record that compares the way Rails'
//! `ActiveRecord::Core#==` does.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::error::Result;
use crate::exec::DefaultTimezone;
use crate::exec::Executor;
use crate::inspect::StandIn;
use crate::model::Model;
use crate::types::stored_text::{self, Item};
use crate::types::{cast, Bind, Element, LogicalType};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// An unsaved record: one value per column of `M`, in column order. A column the create
/// shape did not set holds what the model's default scope pins it to (`where(name: "x")`), else the table's literal default (read once per pool through schema
/// reflection, left out of the statement hooks, and forgotten by
/// [`Db::clear_schema_cache`](crate::exec::Db::clear_schema_cache) and after a migration
/// run), else NULL. A default the database computes (`now()`, `ARRAY[1, 2]`) is not known before the insert: NULL. A time
/// without an offset is a wall time in the pool's
/// [`default_timezone`](crate::exec::ConnectOptions::default_timezone).
///
/// `==` is Rails': the same instance, or the same model with a key that is set on every
/// part and equal. Two `Topic.new` are therefore unequal; two records with the same
/// non-NULL key are equal. A record is equal to itself (and to its clones) by identity, so
/// `==` is an equivalence and `Unsaved` is `Eq` and `Hash` (Rails `eql?` and `hash`).
#[derive(Clone)]
pub struct Unsaved<M: Model> {
    binds: Vec<Bind>,
    /// What each column held before the shape's values: the table's default, else NULL. A column
    /// that differs from this is `changed` (Rails `changed` of a new record).
    base: Vec<Bind>,
    /// The `#[transient]` attributes, after the columns (set by the create shape, else NULL).
    extra: Vec<(&'static str, Bind)>,
    /// The table's literal defaults, as the schema has them.
    defaults: Arc<Vec<(String, String)>>,
    /// The names, marked with `~`, of the `#[transient]` attributes that were set.
    marked: Vec<&'static str>,
    instance: u64,
    /// What `validate` found (Rails `errors`); shared by `becomes`.
    errors: Option<crate::error::ValidationErrors>,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> Unsaved<M> {
    pub(crate) async fn build<E: Executor>(
        values: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> Result<Self> {
        let mut values = crate::password::settled::<M, _>(values).await?;
        super::scope_defaults::<M>(&mut values);
        let defaults = defaults::<M, E>(db).await?;
        let zone = if db.__hooks().is_some_and(|h| h.local()) {
            DefaultTimezone::Local
        } else {
            DefaultTimezone::Utc
        };
        let base: Vec<Bind> = M::COLUMNS
            .iter()
            .map(|column| {
                defaults
                    .iter()
                    .find(|(name, _)| name == column.name)
                    .and_then(|(_, text)| parse(column.logical, text, zone))
                    .unwrap_or(Bind::Null(column.logical))
            })
            .collect();
        let binds = M::COLUMNS
            .iter()
            .zip(&base)
            .map(|(column, base)| {
                values
                    .iter()
                    .rev()
                    .find(|(name, _)| *name == column.name)
                    .map_or_else(|| base.clone(), |(_, bind)| bind.clone())
            })
            .collect();
        let extra = M::ATTRIBUTES
            .iter()
            .filter(|a| crate::model::column_index(M::COLUMNS, a).is_none())
            .map(|a| {
                let set = values
                    .iter()
                    .rev()
                    .find(|(name, _)| *name == *a || name.strip_prefix('~') == Some(*a));
                (
                    *a,
                    set.map_or(Bind::Null(LogicalType::Text), |(_, b)| b.clone()),
                )
            })
            .collect();
        let marked = (values.iter().map(|(name, _)| *name))
            .filter(|name| name.starts_with('~'))
            .collect();
        Ok(Self {
            binds,
            base,
            extra,
            defaults,
            marked,
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            errors: None,
            model: PhantomData,
        })
    }

    /// A new record of the column values `binds`, changed from `base`.
    #[cfg(feature = "msgpack")]
    pub(crate) fn of_columns(binds: Vec<Bind>, base: Vec<Bind>) -> Self {
        let extra = (M::ATTRIBUTES.iter())
            .filter(|a| crate::model::column_index(M::COLUMNS, a).is_none())
            .map(|a| (*a, Bind::Null(LogicalType::Text)))
            .collect();
        Self {
            binds,
            base,
            extra,
            defaults: Arc::default(),
            marked: Vec::new(),
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            errors: None,
            model: PhantomData,
        }
    }

    /// The column values, and what they were changed from.
    #[cfg(feature = "msgpack")]
    pub(crate) fn columns(&self) -> (&[Bind], &[Bind]) {
        (&self.binds, &self.base)
    }

    /// Rails' `inspect` of the new record: `#<Topic id: nil, title: nil, ..>` (see
    /// [`crate::inspect`]). A model's own [`Inspect`](crate::inspect::Inspect) holds here too.
    #[must_use]
    pub fn inspect(&self) -> String {
        let own = self.stand_in();
        own.whole().unwrap_or_else(|| {
            let listed = crate::inspect::listed::<M>();
            crate::inspect::text::<M>(&self.lines(&own, listed.as_deref()))
        })
    }

    /// The record a model's own `Inspect` is asked on.
    fn stand_in(&self) -> StandIn<M> {
        StandIn::of(&|name| {
            let at = crate::model::column_index(M::COLUMNS, name)?;
            self.binds.get(at).cloned()
        })
    }

    fn lines(
        &self,
        own: &StandIn<M>,
        only: Option<&[&'static str]>,
    ) -> Vec<(&'static str, String)> {
        crate::inspect::lines::<M>(&self.binds, &self.extra, only, own.own())
    }

    /// Rails' `attribute_for_inspect(:name)` of the new record (see [`Model::attribute_inspect`]).
    #[must_use]
    pub fn attribute_inspect<C: crate::model::Column<Model = M>>(&self, _column: C) -> String {
        let name = C::NAME.strip_prefix('~').unwrap_or(C::NAME);
        self.lines(&self.stand_in(), Some(&[name]))
            .pop()
            .map_or_else(|| "nil".to_owned(), |(_, text)| text)
    }

    /// Rails `attributes`: every column and its value, in column order (`NULL` for a column nothing set).
    #[must_use]
    pub fn attributes(&self) -> Vec<(&'static str, Bind)> {
        M::COLUMNS
            .iter()
            .zip(&self.binds)
            .map(|(column, bind)| (column.name, bind.clone()))
            .collect()
    }

    /// Rails `has_attribute?` of the record: a column or a `#[transient]` attribute it holds, or an
    /// `alias_attribute` name of one.
    #[must_use]
    pub fn has_attribute(&self, name: &str) -> bool {
        let name = (M::ALIASES.iter())
            .find(|(alias, _)| *alias == name)
            .map_or(name, |(_, column)| *column);
        let held = self.attributes().iter().any(|(column, _)| *column == name);
        held || (self.extra.iter()).any(|(column, _)| column.trim_start_matches('~') == name)
    }

    /// Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists.
    #[must_use]
    pub fn full_inspect(&self) -> String {
        crate::inspect::text::<M>(&self.lines(&self.stand_in(), None))
    }

    /// Ruby's `PP.pp` of the new record (see [`Model::pretty_print`]).
    #[must_use]
    pub fn pretty_print(&self) -> String {
        let own = self.stand_in();
        if let Some(text) = own.whole() {
            return format!("{text}\n");
        }
        let lines = self.lines(&own, crate::inspect::listed::<M>().as_deref());
        crate::inspect::pretty::<M>(std::ptr::from_ref(self) as usize, &lines)
    }

    /// The column values in `M::COLUMNS` order, NULL as `Bind::Null`.
    #[doc(hidden)]
    #[must_use]
    pub fn __binds(&self) -> Vec<Bind> {
        self.binds.clone()
    }
}

impl<M: Model> Unsaved<M> {
    /// Set a column of the new record (Rails `topic.title = ..`), as [`Build::set`](super::Build::set) does.
    pub fn set<K, V, W>(&mut self, key: K, value: V)
    where
        K: super::SetKey<M, V, W>,
    {
        let mut sets = if K::READS {
            self.attributes()
        } else {
            Vec::new()
        };
        let held = sets.len();
        key.__put(value, &mut sets);
        for (name, bind) in sets.split_off(held) {
            self.put(name, bind);
        }
    }

    /// Change the value of a column in place (Rails `topic.content["beer"] = ..` of a serialized attribute):
    /// `topic.change_in_place(Topic::tags, |tags| tags.push("new".into()))`. A NULL column starts from the type's
    /// default, and stays NULL when `change` leaves that as it is.
    pub fn change_in_place<C>(&mut self, column: C, change: impl FnOnce(&mut C::Type))
    where
        C: crate::model::Column<Model = M, Type: Default>,
    {
        let held = self.get(column);
        let was = held.unwrap_or_default();
        let mut now = was.clone();
        change(&mut now);
        let now = crate::types::SqlType::into_bind(now);
        if now != crate::types::SqlType::into_bind(was) {
            self.put(C::NAME, now);
        }
    }

    fn put(&mut self, name: &'static str, bind: Bind) {
        let bind = M::__normalize(name, bind);
        if let Some(at) = crate::model::column_index(M::COLUMNS, name) {
            self.binds[at] = bind;
            return;
        }
        self.marked.push(name);
        let name = name.strip_prefix('~').unwrap_or(name);
        if let Some((_, held)) = self.extra.iter_mut().find(|(extra, _)| *extra == name) {
            *held = bind;
        }
    }

    /// The new record as a builder of what it holds beyond the table's defaults, to save it:
    /// `topic.into_build().create().on(&db)`.
    pub fn into_build(self) -> super::Build<M> {
        let mut values: Vec<(&'static str, Bind)> = (M::COLUMNS.iter())
            .zip(self.binds.into_iter().zip(self.base))
            .filter(|(_, (now, was))| now != was)
            .map(|(column, (now, _))| (column.name, now))
            .collect();
        let marked = self.marked;
        values.extend(self.extra.into_iter().filter_map(|(name, bind)| {
            let name = marked.iter().find(|m| m.strip_prefix('~') == Some(name))?;
            Some((*name, bind))
        }));
        super::Build::__start(values)
    }

    /// The columns that hold a value other than the table's default (Rails `changed` of a new
    /// record).
    #[must_use]
    pub fn changed(&self) -> Vec<super::dirty::ColumnRef<M>> {
        M::COLUMNS
            .iter()
            .zip(self.binds.iter().zip(&self.base))
            .filter(|(_, (now, was))| now != was)
            .map(|(c, _)| super::dirty::ColumnRef::named(c.name))
            .collect()
    }

    /// Rails `valid?` of the new record: the model's rules over its values (those that need no query). What
    /// it finds is [`errors`](Self::errors).
    pub fn validate(&mut self) -> bool {
        let given: Vec<(&'static str, Bind)> = M::COLUMNS
            .iter()
            .map(|c| c.name)
            .zip(self.binds.iter().cloned())
            .collect();
        match super::validate_new::<M>(&given) {
            Ok(()) => {
                self.errors = Some(crate::error::ValidationErrors::new());
                true
            }
            Err(errors) => {
                self.errors = Some(errors);
                false
            }
        }
    }

    /// Rails `errors`: what the last [`validate`](Self::validate) found, none before it.
    #[must_use]
    pub fn errors(&self) -> crate::error::ValidationErrors {
        self.errors.clone().unwrap_or_default()
    }

    /// Rails `becomes` of a new record: the same values read as another model over the same
    /// table. An attribute `T` has and `M` lacks starts as in `T::new()`, else it is NULL; the
    /// discriminator is `T`'s own, not carried
    /// (`T::new` writes it), and `changed` still counts from the table's defaults.
    #[must_use]
    pub fn becomes<T: Model>(&self) -> Unsaved<T> {
        let sti = T::__sti_default().map(|(column, _)| column);
        let pick = |from: &[Bind]| -> Vec<Bind> {
            T::COLUMNS
                .iter()
                .map(|column| {
                    M::COLUMNS
                        .iter()
                        .position(|c| c.name == column.name && sti != Some(column.name))
                        .and_then(|at| from.get(at).cloned())
                        .unwrap_or(Bind::Null(column.logical))
                })
                .collect()
        };
        let mut binds = pick(&self.binds);
        for (name, value) in T::__initial() {
            if crate::model::column_index(M::COLUMNS, name).is_none()
                && let Some(at) = crate::model::column_index(T::COLUMNS, name)
            {
                binds[at] = value;
            }
        }
        let initial = T::__transient_initial();
        let extra = T::ATTRIBUTES
            .iter()
            .filter(|name| crate::model::column_index(T::COLUMNS, name).is_none())
            .map(|name| {
                let held = self.extra.iter().chain(&initial).find(|(n, _)| n == name);
                let bind = held.map_or(Bind::Null(LogicalType::Text), |(_, bind)| bind.clone());
                (*name, bind)
            })
            .collect();
        Unsaved {
            binds,
            base: pick(&self.base),
            extra,
            defaults: Arc::clone(&self.defaults),
            marked: self.marked.clone(),
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            // Rails `becomes` shares `@errors`: the new view starts with the errors found so far.
            errors: self.errors.clone(),
            model: PhantomData,
        }
    }

    /// The value the new record holds for `column` (Rails `record.attribute` on a new record):
    /// what the shape set, else the table's default, else `None`.
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        // A `#[transient]` attribute's name starts with `~`.
        let held = match C::NAME.strip_prefix('~') {
            Some(name) => &self.extra.iter().find(|(n, _)| *n == name)?.1,
            None => self
                .binds
                .get(crate::model::column_index(M::COLUMNS, C::NAME)?)?,
        };
        <C::Type as crate::types::SqlType>::from_bind(held)
    }

    /// The table's default for `column` as the schema writes it (`"2.78"` for a decimal), when the new
    /// record holds it: Rails' `price_before_type_cast` of a new record nobody gave a price. `None` for a column
    /// without a literal default, and for one the shape set to another value.
    #[must_use]
    pub fn default_before_type_cast<C: crate::model::Column<Model = M>>(
        &self,
        _column: C,
    ) -> Option<&str> {
        let at = crate::model::column_index(M::COLUMNS, C::NAME)?;
        let (_, text) = self.defaults.iter().find(|(name, _)| name == C::NAME)?;
        (self.binds.get(at)? == self.base.get(at)?).then_some(text)
    }

    /// The key's binds when every part of it is set (Rails `id` present), else `None`.
    fn full_key(&self) -> Option<Vec<&Bind>> {
        let keys: Vec<&Bind> = M::COLUMNS
            .iter()
            .zip(&self.binds)
            .filter(|(c, _)| c.primary_key)
            .map(|(_, b)| b)
            .collect();
        (!keys.is_empty() && keys.iter().all(|b| !matches!(b, Bind::Null(_)))).then_some(keys)
    }
}

impl<M: Model> Unsaved<M> {
    /// Rails `primary_key_values_present?`: every part of the key is set (`Topic.new(id: 1)`, not
    /// `Topic.new` or `Cpk::Book.new(id: [nil, 1])`).
    #[must_use]
    pub fn primary_key_values_present(&self) -> bool {
        self.full_key().is_some()
    }

    /// Rails `strict_loading?` of a new record: what the model declares
    /// (`#[model(strict_loading_by_default)]`), else the process-wide default.
    #[must_use]
    pub fn is_strict_loading(&self) -> bool {
        <M::StrictMode as crate::load::StrictMode>::MARKED || crate::load::strict_by_default::<M>()
    }

    /// Rails `strict_loading_all?` of a new record: the model's mode is `:all`, the default.
    #[must_use]
    pub const fn is_strict_loading_all(&self) -> bool {
        !<M::StrictMode as crate::load::StrictMode>::N_PLUS_ONE
    }

    /// Rails `strict_loading_n_plus_one_only?` of a new record: the model declares
    /// `strict_loading_mode = "n_plus_one_only"`.
    #[must_use]
    pub const fn is_strict_loading_n_plus_one_only(&self) -> bool {
        <M::StrictMode as crate::load::StrictMode>::N_PLUS_ONE
    }
}

/// The text of [`inspect`](Unsaved::inspect), every column listed.
impl<M: Model> std::fmt::Debug for Unsaved<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = self.stand_in().whole();
        write!(
            f,
            "Unsaved({})",
            text.unwrap_or_else(|| self.full_inspect())
        )
    }
}

impl<M: Model> PartialEq for Unsaved<M> {
    fn eq(&self, other: &Self) -> bool {
        if self.instance == other.instance {
            return true;
        }
        match (self.full_key(), other.full_key()) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }
}

/// Rails `==` of a new record and a stored one (`projects.include?(Project.new)`): equal when the new record has its
/// key set, and it is the key of `other`.
impl<M: Model> PartialEq<M> for Unsaved<M> {
    fn eq(&self, other: &M) -> bool {
        let stored = other.__binds();
        self.full_key().is_some_and(|key| {
            M::COLUMNS
                .iter()
                .zip(&stored)
                .filter(|(c, _)| c.primary_key)
                .map(|(_, bind)| bind)
                .eq(key)
        })
    }
}

/// `==` is reflexive: a record equals itself (and its clones) by identity.
impl<M: Model> Eq for Unsaved<M> {}

/// Rails' `hash` (`core.rb`): a record with its key set hashes by its model and key, so two
/// records with the same key collapse in a `HashSet` (`[Book.new(id: [1, 2])] | [Book.new(id: [1,
/// 2])]`); one without hashes by identity, so two new records never do. Records of two models never
/// share a hash for the same key.
impl<M: Model> std::hash::Hash for Unsaved<M> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self.full_key() {
            Some(key) => {
                std::any::TypeId::of::<M>().hash(state);
                for bind in key {
                    format!("{bind:?}").hash(state);
                }
            }
            None => self.instance.hash(state),
        }
    }
}

/// The literal default of each column of the table that has one.
async fn defaults<M: Model, E: Executor>(db: &E) -> Result<Arc<Vec<(String, String)>>> {
    if let Some(cached) = db
        .__hooks()
        .and_then(|hooks| hooks.cached_defaults(M::TABLE))
    {
        return Ok(cached);
    }
    if crate::migrate::schema_file_read(db).await
        && let Some(cached) = db
            .__hooks()
            .and_then(|hooks| hooks.cached_defaults(M::TABLE))
    {
        return Ok(cached);
    }
    let read: Vec<(String, String)> =
        crate::migrate::reflect::SchemaReader::internal(crate::exec::Erased::new(db))
            .columns_if_exists(M::TABLE)
            .await?
            .into_iter()
            .filter_map(|c| c.default_value().map(|text| (c.name, text)))
            .collect();
    let read = Arc::new(read);
    if let Some(hooks) = db.__hooks() {
        hooks.store_defaults(M::TABLE, read.clone());
    }
    Ok(read)
}

/// A literal default ([`DbColumn::default_value`](crate::migrate::reflect::DbColumn::default_value)) read as the
/// column's type, a time without an offset as a wall time in `zone`. `None` for text that is no value of the type (the
/// column is then NULL, as it is for an expression default).
fn parse(logical: LogicalType, text: &str, zone: DefaultTimezone) -> Option<Bind> {
    if let Some(hex) = text.strip_prefix('\0') {
        let bytes = unhex(hex)?;
        return match logical {
            LogicalType::Bytes => Some(Bind::Bytes(bytes)),
            _ => parse(logical, &String::from_utf8_lossy(&bytes), zone),
        };
    }
    Some(match logical {
        LogicalType::Bool => {
            Bind::Bool(!text.eq_ignore_ascii_case("false") && cast::boolean(text)?)
        }
        LogicalType::SmallInt => Bind::I16(cast::integer(text)?.try_into().ok()?),
        LogicalType::Integer => Bind::I32(cast::integer(text)?.try_into().ok()?),
        LogicalType::BigInt => Bind::I64(cast::integer(text)?),
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a `real` column keeps the nearest"
        )]
        LogicalType::Real => Bind::F32(cast::float(text)? as f32),
        LogicalType::Double => Bind::F64(cast::float(text)?),
        LogicalType::Decimal => match text.parse() {
            Ok(value) => Bind::Decimal(value),
            // Past what a `Decimal` holds.
            Err(_) if is_number(text) => Bind::Numeric(text.to_owned()),
            Err(_) => Bind::Decimal(cast::decimal(text)?),
        },
        LogicalType::Text => Bind::Text(text.to_owned()),
        LogicalType::Bytes => Bind::Bytes(text.as_bytes().to_vec()),
        LogicalType::Date => Bind::Date(stored_text::date(text).or_else(|| cast::date(text))?),
        LogicalType::Time => Bind::Time(cast::time(text)?),
        LogicalType::NaiveDateTime => Bind::NaiveDateTime(
            stored_text::instant(text, DefaultTimezone::Utc).map(|t| t.naive_utc())?,
        ),
        LogicalType::Timestamp => Bind::Timestamp(stored_text::instant(text, zone)?),
        LogicalType::Uuid => Bind::Uuid(crate::types::parse_uuid_lenient(text)?),
        LogicalType::Json => Bind::Json(serde_json::from_str(text).ok()?),
        LogicalType::Enum(name) => Bind::Enum(name, text.to_owned()),
        LogicalType::Array(element) => array(element, stored_text::array(text, ',')?, zone),
        LogicalType::Pg(kind) => crate::pg_value::literal_bind(kind, text, zone)?,
    })
}

/// An array of `element`, of as many dimensions as its text has. An element that is no value of the type is NULL.
fn array(element: Element, items: Vec<Item>, zone: DefaultTimezone) -> Bind {
    let logical = match element {
        Element::Bool => LogicalType::Bool,
        Element::SmallInt => LogicalType::SmallInt,
        Element::Integer => LogicalType::Integer,
        Element::BigInt => LogicalType::BigInt,
        Element::Real => LogicalType::Real,
        Element::Double => LogicalType::Double,
        Element::Date => LogicalType::Date,
        Element::Time => LogicalType::Time,
        Element::Bytes => LogicalType::Bytes,
        Element::Text => LogicalType::Text,
        Element::Uuid => LogicalType::Uuid,
        Element::NaiveDateTime => LogicalType::NaiveDateTime,
        Element::Timestamp => LogicalType::Timestamp,
        Element::Decimal => LogicalType::Decimal,
        Element::Json => LogicalType::Json,
        Element::Enum(name, _) => LogicalType::Enum(name),
    };
    let read = |text: String| match (element, text.strip_prefix("\\x")) {
        (Element::Bytes, Some(hex)) => unhex(hex).map(Bind::Bytes),
        _ => parse(logical, &text, zone),
    };
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Leaf(text) => text.and_then(read).unwrap_or(Bind::Null(logical)),
            Item::List(items) => array(element, items, zone),
        })
        .collect();
    Bind::Array(element, items)
}

fn unhex(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    !whole.is_empty()
        && [whole, fraction]
            .concat()
            .bytes()
            .all(|b| b.is_ascii_digit())
}
