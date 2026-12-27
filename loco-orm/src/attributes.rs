//! Attributes whose types are known at run time: [`Attribute`], [`AttributeSet`] and
//! [`AttributeRegistration`] (Rails `ActiveModel::Attribute`, `AttributeSet` and
//! `AttributeRegistration`).
//!
//! A `#[model]` fixes its attributes at compile time and needs none of this. Use it for attributes a
//! program only learns while it runs, such as custom fields a user defines. A value is an
//! [`AttributeInput`]; its type is a [`ValueType`].
//!
//! ```
//! use loco_orm::attributes::{AttributeRegistration, Typed, Value};
//! use loco_orm::types::{AttributeInput, IntegerAttr};
//!
//! let fields = AttributeRegistration::new();
//! fields.attribute("age", Typed::<IntegerAttr<i64>>::new());
//! fields.attribute("note", Value);
//! fields.default_value("note", "none");
//!
//! let mut set = fields.default_attributes();
//! set.write_from_user("age", "42")?;
//! assert_eq!(set.fetch_value("age")?, &AttributeInput::Int(42));
//! assert_eq!(set.fetch_value("note")?, &AttributeInput::from("none"));
//! assert!(set.attribute("age").changed()?);
//! # Ok::<(), loco_orm::Error>(())
//! ```

use std::any::Any;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use crate::types::{AttributeInput, AttributeType, Bind, SqlType};
use crate::{Error, Result};

static NIL: AttributeInput = AttributeInput::Nil;

/// The type of a run-time attribute (Rails `ActiveModel::Type::Value`). Every method has the default
/// Rails gives it, so a type states only what it changes.
pub trait ValueType: Any + fmt::Debug + Send + Sync {
    /// The value an assignment makes.
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok(input)
    }
    /// The value for what the database holds. The default is [`cast`](Self::cast).
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        self.cast(raw)
    }
    /// What the database stores for a value.
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        Ok(value)
    }
    /// [`serialize_value`](Self::serialize_value) for a value [`cast`](Self::cast) made, for a type that can skip
    /// work then.
    fn serialize_cast_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        self.serialize_value(value)
    }
    /// Refuses a value before it is assigned (Rails `assert_valid_value`).
    fn assert_valid_value(&self, _input: &AttributeInput) -> Result<()> {
        Ok(())
    }
    /// Whether assigning over `old` a value that became `new` is a change. `input` is the value as it
    /// was assigned.
    fn changed(&self, old: &AttributeInput, new: &AttributeInput, _input: &AttributeInput) -> bool {
        !same_value(old, new)
    }
    /// Whether `new` differs from the value the database holds as `raw`. The default compares it with
    /// the deserialized `raw`, because any value can be changed in place in Rust.
    fn changed_in_place(&self, raw: &AttributeInput, new: &AttributeInput) -> bool {
        self.deserialize(raw.clone())
            .map_or(true, |old| self.changed(&old, new, new))
    }
    /// `precision`.
    fn precision(&self) -> Option<u32> {
        None
    }
    /// `scale`.
    fn scale(&self) -> Option<u32> {
        None
    }
    /// `limit`.
    fn limit(&self) -> Option<usize> {
        None
    }
}

impl dyn ValueType {
    /// The type as `T`, if it is one.
    #[must_use]
    pub fn downcast_ref<T: ValueType>(&self) -> Option<&T> {
        let any: &dyn Any = self;
        any.downcast_ref()
    }

    /// The same type with the same precision, scale and limit (Rails `Type::Value#==`).
    #[must_use]
    pub fn equals(&self, other: &Self) -> bool {
        let (a, b): (&dyn Any, &dyn Any) = (self, other);
        a.type_id() == b.type_id()
            && self.precision() == other.precision()
            && self.scale() == other.scale()
            && self.limit() == other.limit()
    }
}

/// Equality, with a `NaN` equal to itself: assigning it twice is no change.
fn same_value(a: &AttributeInput, b: &AttributeInput) -> bool {
    match (a, b) {
        (AttributeInput::Float(a), AttributeInput::Float(b)) if a.is_nan() => b.is_nan(),
        _ => a == b,
    }
}

/// The type that leaves a value as it is, and the type of an attribute that names none (Rails
/// `Type::Value`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Value;

impl ValueType for Value {}

/// A compile-time [`AttributeType`] used at run time: `Typed::<FloatAttr>::new()`. Its `cast` must
/// leave its own values unchanged, as those of loco-orm do.
pub struct Typed<T>(PhantomData<fn() -> T>);

impl<T> Typed<T> {
    /// The type.
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Default for Typed<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> fmt::Debug for Typed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(std::any::type_name::<T>())
    }
}

impl<T> ValueType for Typed<T>
where
    T: AttributeType,
    T::Value: Into<AttributeInput>,
{
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok(T::cast(input)?.into())
    }
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        if raw == AttributeInput::Nil {
            return Ok(raw);
        }
        match to_bind(&raw).as_ref().and_then(T::Db::from_bind) {
            Some(db) => Ok(T::deserialize(db).into()),
            // The database handed over another kind of value, such as the text of a number.
            None => self.cast(raw),
        }
    }
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        let Some(value) = T::cast(value)? else {
            return Ok(AttributeInput::Nil);
        };
        let db = T::try_serialize(&value).map_err(|message| Error::ValueOutOfRange {
            column: None,
            message,
        })?;
        from_bind(db.into_bind())
    }
    fn changed(&self, old: &AttributeInput, new: &AttributeInput, input: &AttributeInput) -> bool {
        match (T::cast(old.clone()), T::cast(new.clone())) {
            (Ok(old), Ok(new)) => T::changed_by(old.as_ref(), new.as_ref(), input),
            _ => !same_value(old, new),
        }
    }
    fn precision(&self) -> Option<u32> {
        T::PRECISION
    }
    fn scale(&self) -> Option<u32> {
        T::SCALE
    }
    fn limit(&self) -> Option<usize> {
        T::LIMIT
    }
}

fn to_bind(value: &AttributeInput) -> Option<Bind> {
    Some(match value.clone() {
        // No column type holds a fraction; an integer past 64 bits goes by the type's own cast.
        AttributeInput::Nil | AttributeInput::BigInt(_) | AttributeInput::Ratio(..) => return None,
        AttributeInput::Bool(v) => Bind::Bool(v),
        AttributeInput::Int(v) => Bind::I64(v),
        AttributeInput::Float(v) => Bind::F64(v),
        AttributeInput::Text(v) => Bind::Text(v),
        AttributeInput::Decimal(v) => Bind::Decimal(v),
        AttributeInput::Time(v) => Bind::NaiveDateTime(v),
        AttributeInput::Date(v) => Bind::Date(v),
        AttributeInput::Json(v) => Bind::Json(v),
        AttributeInput::Bytes(v) => Bind::Bytes(v),
    })
}

fn from_bind(bind: Bind) -> Result<AttributeInput> {
    Ok(match bind {
        Bind::Null(_) => AttributeInput::Nil,
        Bind::Bool(v) => v.into(),
        Bind::I16(v) => i64::from(v).into(),
        Bind::I32(v) => v.into(),
        Bind::I64(v) => v.into(),
        Bind::F32(v) => f64::from(v).into(),
        Bind::F64(v) => v.into(),
        Bind::Text(v) | Bind::Numeric(v) | Bind::Enum(_, v) => v.into(),
        Bind::Bytes(v) => v.into(),
        Bind::Timestamp(v) => v.naive_utc().into(),
        Bind::NaiveDateTime(v) => v.into(),
        Bind::Date(v) => v.into(),
        Bind::Time(v) => v.to_string().into(),
        Bind::Uuid(v) => v.to_string().into(),
        Bind::Decimal(v) => v.into(),
        Bind::Json(v) => v.into(),
        other => {
            return Err(Error::Configuration(format!(
                "{other:?} has no run-time attribute value"
            )))
        }
    })
}

/// How an attribute came by its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    FromDatabase,
    FromUser,
    UserProvidedDefault,
    WithCastValue,
    Null,
    Uninitialized,
}

/// The value as it was given: at hand, or made by a default's function when it is first read.
#[derive(Clone)]
enum Before {
    Value(AttributeInput),
    Call(
        Arc<dyn Fn() -> AttributeInput + Send + Sync>,
        OnceLock<AttributeInput>,
    ),
}

/// The default of an attribute: a value, or a function called for each new set of attributes (Rails
/// `default: 1`, `default: -> { Time.now }`).
#[derive(Clone)]
pub struct UserDefault(Before);

impl UserDefault {
    /// A default made by `make`.
    pub fn with(make: impl Fn() -> AttributeInput + Send + Sync + 'static) -> Self {
        Self(Before::Call(Arc::new(make), OnceLock::new()))
    }

    fn fresh(&self) -> Before {
        match &self.0 {
            Before::Value(v) => Before::Value(v.clone()),
            Before::Call(make, _) => Before::Call(Arc::clone(make), OnceLock::new()),
        }
    }
}

impl<V: Into<AttributeInput>> From<V> for UserDefault {
    fn from(value: V) -> Self {
        Self(Before::Value(value.into()))
    }
}

/// A named value with its type and the value it replaced (Rails `ActiveModel::Attribute`). The type
/// casts the value when it is first read. A clone has its own value.
pub struct Attribute {
    kind: Kind,
    name: String,
    before: Before,
    ty: Arc<dyn ValueType>,
    original: Option<Arc<Self>>,
    value: OnceLock<AttributeInput>,
    for_database: Mutex<Option<AttributeInput>>,
}

impl Clone for Attribute {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            name: self.name.clone(),
            before: self.before.clone(),
            ty: Arc::clone(&self.ty),
            original: self.original.clone(),
            value: self.value.clone(),
            for_database: Mutex::new(self.serialized().clone()),
        }
    }
}

impl fmt::Debug for Attribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attribute")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field(
                "value_before_type_cast",
                &crate::filter::Named(&self.name, self.value_before_type_cast()),
            )
            .field("type", &self.ty)
            .finish_non_exhaustive()
    }
}

/// Equal when both came by the same value in the same way, under the same name and type.
impl PartialEq for Attribute {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.name == other.name
            && self.value_before_type_cast() == other.value_before_type_cast()
            && self.ty.equals(&*other.ty)
    }
}

impl Attribute {
    fn build(
        kind: Kind,
        name: &str,
        before: Before,
        ty: Arc<dyn ValueType>,
        original: Option<Arc<Self>>,
    ) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            before,
            ty,
            original,
            value: OnceLock::new(),
            for_database: Mutex::new(None),
        }
    }

    /// An attribute that holds what the database returned.
    pub fn from_database(
        name: &str,
        value: impl Into<AttributeInput>,
        ty: Arc<dyn ValueType>,
    ) -> Self {
        Self::build(
            Kind::FromDatabase,
            name,
            Before::Value(value.into()),
            ty,
            None,
        )
    }

    /// An attribute that holds an assigned value.
    pub fn from_user(name: &str, value: impl Into<AttributeInput>, ty: Arc<dyn ValueType>) -> Self {
        Self::build(Kind::FromUser, name, Before::Value(value.into()), ty, None)
    }

    /// An attribute the set does not know: `nil`, and not writable.
    #[must_use]
    pub fn null(name: &str) -> Self {
        let before = Before::Value(AttributeInput::Nil);
        Self::build(Kind::Null, name, before, Arc::new(Value), None)
    }

    /// An attribute that was not loaded.
    #[must_use]
    pub fn uninitialized(name: &str, ty: Arc<dyn ValueType>) -> Self {
        let before = Before::Value(AttributeInput::Nil);
        Self::build(Kind::Uninitialized, name, before, ty, None)
    }

    /// The name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The type.
    #[must_use]
    pub const fn value_type(&self) -> &Arc<dyn ValueType> {
        &self.ty
    }

    /// The value, cast by the type once. An error is the type's.
    pub fn value(&self) -> Result<&AttributeInput> {
        if self.kind == Kind::Uninitialized {
            return Ok(&NIL);
        }
        if let Some(value) = self.value.get() {
            return Ok(value);
        }
        let value = self.type_cast()?;
        Ok(self.value.get_or_init(|| value))
    }

    /// The value, to change it in place.
    pub fn value_mut(&mut self) -> Result<&mut AttributeInput> {
        if matches!(self.kind, Kind::Null | Kind::Uninitialized) {
            return Err(self.unwritable());
        }
        self.value()?;
        let unwritable = self.unwritable();
        self.value.get_mut().ok_or(unwritable)
    }

    /// The value, or what `missing` makes of the name when the attribute was not loaded.
    pub fn value_or(&self, missing: impl FnOnce(&str) -> AttributeInput) -> Result<AttributeInput> {
        if self.kind == Kind::Uninitialized {
            return Ok(missing(&self.name));
        }
        self.value().cloned()
    }

    /// The value before the type cast it.
    #[must_use]
    pub fn value_before_type_cast(&self) -> &AttributeInput {
        match &self.before {
            Before::Value(value) => value,
            Before::Call(default, value) => value.get_or_init(|| default()),
        }
    }

    /// What the database stores for the value. It is made once, and again after a change in place.
    pub fn value_for_database(&self) -> Result<AttributeInput> {
        if self.kind == Kind::Uninitialized {
            return Ok(AttributeInput::Nil);
        }
        let value = self.value()?;
        let made = self.serialized().clone();
        if let Some(made) = made.filter(|raw| !self.ty.changed_in_place(raw, value)) {
            return Ok(made);
        }
        let made = if matches!(self.kind, Kind::FromUser | Kind::UserProvidedDefault) {
            self.ty.serialize_cast_value(value.clone())?
        } else {
            self.ty.serialize_value(value.clone())?
        };
        *self.serialized() = Some(made.clone());
        Ok(made)
    }

    /// The value before any assignment; `nil` for an attribute that was not loaded.
    pub fn original_value(&self) -> Result<AttributeInput> {
        Ok(self.loaded_original()?.unwrap_or(AttributeInput::Nil))
    }

    /// Whether an assignment or a change in place gave the attribute another value.
    pub fn changed(&self) -> Result<bool> {
        Ok(self.changed_from_assignment()? || self.changed_in_place()?)
    }

    /// Whether the value differs from what the database holds. An attribute nobody read did not
    /// change, and its type is not asked.
    pub fn changed_in_place(&self) -> Result<bool> {
        if self.kind == Kind::WithCastValue || !self.has_been_read() {
            return Ok(false);
        }
        let value = self.value()?;
        Ok(self
            .original_for_database()?
            .is_none_or(|raw| self.ty.changed_in_place(&raw, value)))
    }

    /// Whether the value was read, and so cast.
    #[must_use]
    pub fn has_been_read(&self) -> bool {
        self.value.get().is_some()
    }

    /// Whether the value was assigned, or is a default the application gave.
    #[must_use]
    pub const fn came_from_user(&self) -> bool {
        matches!(self.kind, Kind::FromUser | Kind::UserProvidedDefault)
    }

    /// Whether the attribute was loaded or assigned.
    #[must_use]
    pub const fn initialized(&self) -> bool {
        !matches!(self.kind, Kind::Uninitialized)
    }

    /// The attribute as if the database held its value: no longer changed.
    pub fn forgetting_assignment(&self) -> Result<Self> {
        if self.kind == Kind::Uninitialized {
            return Ok(self.clone());
        }
        let raw = if self.kind == Kind::FromDatabase
            && self.serialized().is_none()
            && !self.changed_in_place()?
        {
            self.value_before_type_cast().clone()
        } else {
            self.value_for_database()?
        };
        self.with_value_from_database(raw)
    }

    /// The attribute after `value` is assigned to it. An error is the type's `assert_valid_value`, or
    /// says that the set does not know the attribute.
    pub fn with_value_from_user(&self, value: impl Into<AttributeInput>) -> Result<Self> {
        let value = value.into();
        self.writable()?;
        self.ty.assert_valid_value(&value)?;
        let original = self
            .original
            .clone()
            .unwrap_or_else(|| Arc::new(self.clone()));
        Ok(self.successor(Kind::FromUser, value, Some(original)))
    }

    /// The attribute after the database returned `value` for it.
    pub fn with_value_from_database(&self, value: impl Into<AttributeInput>) -> Result<Self> {
        self.writable()?;
        Ok(self.successor(Kind::FromDatabase, value.into(), None))
    }

    /// The attribute with a value its type does not cast.
    pub fn with_cast_value(&self, value: impl Into<AttributeInput>) -> Result<Self> {
        self.writable()?;
        Ok(self.successor(Kind::WithCastValue, value.into(), None))
    }

    /// The attribute with another type. A change made in place is kept.
    pub fn with_type(&self, ty: Arc<dyn ValueType>) -> Result<Self> {
        let nil = || Before::Value(AttributeInput::Nil);
        Ok(match self.kind {
            Kind::Null => Self::build(Kind::WithCastValue, &self.name, nil(), ty, None),
            Kind::Uninitialized => Self::uninitialized(&self.name, ty),
            Kind::UserProvidedDefault => {
                let before = UserDefault(self.before.clone()).fresh();
                Self::build(self.kind, &self.name, before, ty, self.original.clone())
            }
            _ if self.changed_in_place()? => {
                let assigned = self.with_value_from_user(self.value()?.clone())?;
                let before = assigned.before.clone();
                Self::build(assigned.kind, &self.name, before, ty, assigned.original)
            }
            _ => {
                let before = self.before.clone();
                Self::build(self.kind, &self.name, before, ty, self.original.clone())
            }
        })
    }

    /// The attribute with a default of the application.
    #[must_use]
    pub fn with_user_default(&self, default: impl Into<UserDefault>) -> Self {
        let original = if self.kind == Kind::FromDatabase {
            Some(Arc::new(self.clone()))
        } else {
            self.original.clone()
        };
        Self::build(
            Kind::UserProvidedDefault,
            &self.name,
            default.into().fresh(),
            Arc::clone(&self.ty),
            original,
        )
    }

    fn successor(&self, kind: Kind, value: AttributeInput, original: Option<Arc<Self>>) -> Self {
        let ty = Arc::clone(&self.ty);
        Self::build(kind, &self.name, Before::Value(value), ty, original)
    }

    fn type_cast(&self) -> Result<AttributeInput> {
        let before = self.value_before_type_cast().clone();
        match self.kind {
            Kind::FromDatabase => self.ty.deserialize(before),
            Kind::FromUser | Kind::UserProvidedDefault => self.ty.cast(before),
            Kind::WithCastValue | Kind::Null | Kind::Uninitialized => Ok(before),
        }
    }

    fn serialized(&self) -> std::sync::MutexGuard<'_, Option<AttributeInput>> {
        self.for_database
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The first attribute of the chain of assignments; `None` when it was not loaded.
    fn loaded_original(&self) -> Result<Option<AttributeInput>> {
        match &self.original {
            Some(original) => original.loaded_original(),
            None if self.kind == Kind::Uninitialized => Ok(None),
            None => self.type_cast().map(Some),
        }
    }

    fn original_for_database(&self) -> Result<Option<AttributeInput>> {
        match &self.original {
            Some(original) => original.original_for_database(),
            None if self.kind == Kind::FromDatabase => {
                Ok(Some(self.value_before_type_cast().clone()))
            }
            None => self
                .loaded_original()?
                .map(|value| self.ty.serialize_value(value))
                .transpose(),
        }
    }

    fn changed_from_assignment(&self) -> Result<bool> {
        if self.original.is_none() {
            return Ok(false);
        }
        let value = self.value()?;
        Ok(self
            .loaded_original()?
            .is_none_or(|old| self.ty.changed(&old, value, self.value_before_type_cast())))
    }

    fn writable(&self) -> Result<()> {
        if self.kind == Kind::Null {
            return Err(self.unwritable());
        }
        Ok(())
    }

    fn unwritable(&self) -> Error {
        Error::UnknownAttribute {
            model: "AttributeSet",
            name: self.name.clone(),
        }
    }
}

/// Attribute types by name, with the type of a name that has none.
#[derive(Clone, Debug)]
pub struct AttributeTypes {
    entries: Vec<(String, Arc<dyn ValueType>)>,
    default: Arc<dyn ValueType>,
}

impl Default for AttributeTypes {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            default: Arc::new(Value),
        }
    }
}

impl AttributeTypes {
    /// No types; every name has the type [`Value`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a type.
    #[must_use]
    pub fn with(self, name: &str, ty: impl ValueType) -> Self {
        self.with_shared(name, Arc::new(ty))
    }

    /// Adds a type that is already shared.
    #[must_use]
    pub fn with_shared(mut self, name: &str, ty: Arc<dyn ValueType>) -> Self {
        match self.entries.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = ty,
            None => self.entries.push((name.to_owned(), ty)),
        }
        self
    }

    /// The type of `name`, or the default type.
    #[must_use]
    pub fn get(&self, name: &str) -> &Arc<dyn ValueType> {
        self.find(name).unwrap_or(&self.default)
    }

    /// Whether `name` has a type of its own.
    #[must_use]
    pub fn contains_key(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// The names that have a type of their own.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(name, _)| name.as_str())
    }

    fn find(&self, name: &str) -> Option<&Arc<dyn ValueType>> {
        self.entries.iter().find(|(n, _)| n == name).map(|e| &e.1)
    }
}

/// Attributes by name, in order (Rails `ActiveModel::AttributeSet`). Two sets are equal when they hold
/// equal attributes, whatever the order. A clone has its own attributes (Rails `deep_dup`).
#[derive(Clone, Debug, Default)]
pub struct AttributeSet {
    attributes: Vec<Attribute>,
}

impl PartialEq for AttributeSet {
    fn eq(&self, other: &Self) -> bool {
        self.attributes.len() == other.attributes.len()
            && self
                .attributes
                .iter()
                .all(|a| other.find(&a.name) == Some(a))
    }
}

impl AttributeSet {
    /// An empty set.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            attributes: Vec::new(),
        }
    }

    /// The attribute called `name`; a null attribute, whose value is `nil`, when there is none.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Cow<'_, Attribute> {
        self.find(name)
            .map_or_else(|| Cow::Owned(Attribute::null(name)), Cow::Borrowed)
    }

    /// The attribute called `name`, to change its value in place.
    pub fn attribute_mut(&mut self, name: &str) -> Option<&mut Attribute> {
        self.attributes.iter_mut().find(|a| a.name == name)
    }

    /// Puts an attribute into the set, in place of the one of the same name.
    pub fn insert(&mut self, attribute: Attribute) {
        match self.attribute_mut(&attribute.name) {
            Some(slot) => *slot = attribute,
            None => self.attributes.push(attribute),
        }
    }

    /// The attributes, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Attribute> {
        self.attributes.iter()
    }

    /// Whether the set knows `name` and the attribute was loaded or assigned.
    #[must_use]
    pub fn contains_key(&self, name: &str) -> bool {
        self.find(name).is_some_and(Attribute::initialized)
    }

    /// The names of the attributes that were loaded or assigned.
    #[must_use]
    pub fn keys(&self) -> Vec<&str> {
        self.loaded().map(Attribute::name).collect()
    }

    /// The names of the attributes whose value was read.
    #[must_use]
    pub fn accessed(&self) -> Vec<&str> {
        self.attributes
            .iter()
            .filter(|a| a.has_been_read())
            .map(Attribute::name)
            .collect()
    }

    /// The value of `name`: `nil` when it is unknown or was not loaded.
    pub fn fetch_value(&self, name: &str) -> Result<&AttributeInput> {
        self.find(name).map_or(Ok(&NIL), Attribute::value)
    }

    /// The value of `name`, or what `missing` makes of the name when the attribute was not loaded. An
    /// unknown name is `nil`.
    pub fn fetch_value_or(
        &self,
        name: &str,
        missing: impl FnOnce(&str) -> AttributeInput,
    ) -> Result<AttributeInput> {
        self.find(name)
            .map_or(Ok(AttributeInput::Nil), |a| a.value_or(missing))
    }

    /// Names and cast values, in order, without the attributes that were not loaded.
    pub fn to_hash(&self) -> Result<Vec<(String, AttributeInput)>> {
        self.loaded()
            .map(|a| Ok((a.name.clone(), a.value()?.clone())))
            .collect()
    }

    /// Names and values before the type cast.
    #[must_use]
    pub fn values_before_type_cast(&self) -> Vec<(String, AttributeInput)> {
        self.attributes
            .iter()
            .map(|a| (a.name.clone(), a.value_before_type_cast().clone()))
            .collect()
    }

    /// Names and the values the database stores.
    pub fn values_for_database(&self) -> Result<Vec<(String, AttributeInput)>> {
        self.attributes
            .iter()
            .map(|a| Ok((a.name.clone(), a.value_for_database()?)))
            .collect()
    }

    /// Writes a value the database returned. An error for an unknown name.
    pub fn write_from_database(
        &mut self,
        name: &str,
        value: impl Into<AttributeInput>,
    ) -> Result<()> {
        let written = self.attribute(name).with_value_from_database(value)?;
        self.insert(written);
        Ok(())
    }

    /// Assigns a value. An error for an unknown name.
    pub fn write_from_user(&mut self, name: &str, value: impl Into<AttributeInput>) -> Result<()> {
        let written = self.attribute(name).with_value_from_user(value)?;
        self.insert(written);
        Ok(())
    }

    /// Assigns several values (Rails `assign_attributes`), from any iterator of names and values.
    ///
    /// # Errors
    /// [`Error::UnknownAttribute`] at the first name that is not declared; the pairs before it are written.
    pub fn assign<N: AsRef<str>, V: Into<AttributeInput>>(
        &mut self,
        attributes: impl IntoIterator<Item = (N, V)>,
    ) -> Result<()> {
        for (name, value) in attributes {
            self.write_from_user(name.as_ref(), value)?;
        }
        Ok(())
    }

    /// Writes a value its type does not cast. An error for an unknown name.
    pub fn write_cast_value(&mut self, name: &str, value: impl Into<AttributeInput>) -> Result<()> {
        let written = self.attribute(name).with_cast_value(value)?;
        self.insert(written);
        Ok(())
    }

    /// The set of what `change` makes of each attribute.
    pub fn map(&self, change: impl FnMut(&Attribute) -> Result<Attribute>) -> Result<Self> {
        let attributes = self.attributes.iter().map(change).collect::<Result<_>>()?;
        Ok(Self { attributes })
    }

    /// The types of the attributes.
    #[must_use]
    pub fn cast_types(&self) -> AttributeTypes {
        self.attributes
            .iter()
            .fold(AttributeTypes::new(), |types, a| {
                types.with_shared(&a.name, Arc::clone(&a.ty))
            })
    }

    fn find(&self, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|a| a.name == name)
    }

    fn loaded(&self) -> impl Iterator<Item = &Attribute> {
        self.attributes.iter().filter(|a| a.initialized())
    }
}

/// Makes an [`AttributeSet`] of what a query returned (Rails `AttributeSet::Builder`).
#[derive(Clone, Debug, Default)]
pub struct Builder {
    types: AttributeTypes,
    defaults: AttributeSet,
}

impl Builder {
    /// A builder of attributes of these types.
    #[must_use]
    pub const fn new(types: AttributeTypes) -> Self {
        Self {
            types,
            defaults: AttributeSet::new(),
        }
    }

    /// The attributes to use for the names the query does not return.
    #[must_use]
    pub fn defaults(mut self, defaults: AttributeSet) -> Self {
        self.defaults = defaults;
        self
    }

    /// The set for the returned `values`. `additional` has the types the query itself gave. A name
    /// that has a type but no value takes its default, or is uninitialized.
    pub fn build_from_database<N: AsRef<str>, V: Into<AttributeInput>>(
        &self,
        values: impl IntoIterator<Item = (N, V)>,
        additional: &AttributeTypes,
    ) -> AttributeSet {
        let mut set = AttributeSet::new();
        let ty = |name: &str| {
            Arc::clone(
                additional
                    .find(name)
                    .unwrap_or_else(|| self.types.get(name)),
            )
        };
        for (name, value) in values {
            let name = name.as_ref();
            set.insert(Attribute::from_database(name, value, ty(name)));
        }
        for name in self.types.keys() {
            if set.find(name).is_none() {
                set.insert(
                    self.defaults
                        .find(name)
                        .cloned()
                        .unwrap_or_else(|| Attribute::uninitialized(name, ty(name))),
                );
            }
        }
        set
    }
}

type Decorator = dyn Fn(&str, &Arc<dyn ValueType>) -> Option<Arc<dyn ValueType>> + Send + Sync;

#[derive(Clone)]
enum Pending {
    Type(String, Option<Arc<dyn ValueType>>),
    Default(String, UserDefault),
    Decorate(Option<Vec<String>>, Arc<Decorator>),
}

impl Pending {
    fn apply_to(&self, set: &mut AttributeSet) -> Result<()> {
        match self {
            Self::Type(name, ty) => {
                let attribute = set.attribute(name);
                let ty = ty.as_ref().unwrap_or(&attribute.ty);
                let typed = attribute.with_type(Arc::clone(ty))?;
                set.insert(typed);
            }
            Self::Default(name, default) => {
                let with_default = set.attribute(name).with_user_default(default.clone());
                set.insert(with_default);
            }
            Self::Decorate(names, decorator) => {
                let all = || set.keys().into_iter().map(str::to_owned).collect();
                for name in names.clone().unwrap_or_else(all) {
                    let attribute = set.attribute(&name);
                    if let Some(ty) = decorator(&name, &attribute.ty) {
                        let typed = attribute.with_type(ty)?;
                        set.insert(typed);
                    }
                }
            }
        }
        Ok(())
    }
}

/// The attributes a program declares while it runs: their types, defaults and decorators (Rails
/// `ActiveModel::AttributeRegistration`). Clones share the declarations.
#[derive(Clone, Default)]
pub struct AttributeRegistration(Arc<Registered>);

#[derive(Default)]
struct Registered {
    parent: Option<AttributeRegistration>,
    pending: RwLock<Vec<Pending>>,
    aliases: RwLock<BTreeMap<String, String>>,
}

impl fmt::Debug for AttributeRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("AttributeRegistration")
            .field(&self.default_attributes())
            .finish()
    }
}

impl AttributeRegistration {
    /// No attributes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declarations that start from these, as a subclass starts from its superclass. What is declared
    /// here later is inherited too, and what the child declares wins.
    #[must_use]
    pub fn inherit(&self) -> Self {
        Self(Arc::new(Registered {
            parent: Some(self.clone()),
            ..Registered::default()
        }))
    }

    /// Declares an attribute (Rails `attribute :name, type`). Declaring it again replaces its type and
    /// drops its decorators; its default stays.
    pub fn attribute(&self, name: &str, ty: impl ValueType) -> &Self {
        self.attribute_shared(name, Arc::new(ty))
    }

    /// [`attribute`](Self::attribute) with a type that is already shared, such as one a
    /// [`TypeRegistry`](crate::types::registry::TypeRegistry) looked up by name.
    pub fn attribute_shared(&self, name: &str, ty: Arc<dyn ValueType>) -> &Self {
        self.push(Pending::Type(name.to_owned(), Some(ty)))
    }

    /// Declares an attribute without a type (Rails `attribute :name`): it keeps the type it has, or is a
    /// [`Value`].
    #[allow(clippy::must_use_candidate, reason = "called for its effect")]
    pub fn attribute_untyped(&self, name: &str) -> &Self {
        self.push(Pending::Type(name.to_owned(), None))
    }

    /// Declares the default of an attribute (Rails `attribute :name, default: ..`). Its type stays.
    pub fn default_value(&self, name: &str, default: impl Into<UserDefault>) -> &Self {
        self.push(Pending::Default(name.to_owned(), default.into()))
    }

    /// Wraps the types of the attributes called `names`, or of all of them, in what `decorator` makes
    /// of the name and the type. `None` leaves a type as it is.
    pub fn decorate_attributes(
        &self,
        names: Option<&[&str]>,
        decorator: impl Fn(&str, &Arc<dyn ValueType>) -> Option<Arc<dyn ValueType>>
            + Send
            + Sync
            + 'static,
    ) -> &Self {
        let names = names.map(|names| names.iter().map(|n| (*n).to_owned()).collect());
        self.push(Pending::Decorate(names, Arc::new(decorator)))
    }

    /// A new set of the declared attributes, with their defaults.
    #[must_use]
    pub fn default_attributes(&self) -> AttributeSet {
        let mut set = self
            .0
            .parent
            .as_ref()
            .map(Self::default_attributes)
            .unwrap_or_default();
        let pending = self
            .0
            .pending
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for change in pending {
            // Only a value changed in place can fail to take a type, and nothing here changed one.
            let applied = change.apply_to(&mut set);
            debug_assert!(applied.is_ok(), "{applied:?}");
        }
        set
    }

    /// The types of the declared attributes.
    #[must_use]
    pub fn attribute_types(&self) -> AttributeTypes {
        self.default_attributes().cast_types()
    }

    /// Gives an attribute a second name (Rails `alias_attribute :alias, :name`), which
    /// [`type_for_attribute`](Self::type_for_attribute) also takes.
    pub fn alias_attribute(&self, alias: &str, name: &str) -> &Self {
        self.0
            .aliases
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(alias.to_owned(), name.to_owned());
        self
    }

    /// The type of an attribute or an alias of one; [`Value`] when it is not declared.
    #[must_use]
    pub fn type_for_attribute(&self, name: &str) -> Arc<dyn ValueType> {
        let target = self.aliased(name);
        Arc::clone(
            self.attribute_types()
                .get(target.as_deref().unwrap_or(name)),
        )
    }

    /// The attribute `alias` names, here or in a parent.
    fn aliased(&self, alias: &str) -> Option<String> {
        let own = self
            .0
            .aliases
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(alias)
            .cloned();
        own.or_else(|| self.0.parent.as_ref()?.aliased(alias))
    }

    fn push(&self, change: Pending) -> &Self {
        self.0
            .pending
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(change);
        self
    }
}
