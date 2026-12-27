//! Records as the YAML list that their `Deserialize` reads back.
//!
//! A model says how it is read and not how it is written: one with a password digest has no `Serialize`, because that
//! would send the digest to every client. So a row is written from its columns, and the text is read back
//! before it is handed over. A column that does not come back as it was is an error.

use std::cell::{Cell, RefCell};

use serde::de::{
    DeserializeOwned, DeserializeSeed, Deserializer, IntoDeserializer, MapAccess, Visitor,
};
use serde_yaml::Value;

use crate::error::{Error, Result};
use crate::exec::Db;
use crate::facts::facts;
use crate::model::{ColumnInfo, Model};
use crate::query::Query;
use crate::types::Bind;

/// Writes records of `M` as YAML that `Vec<M>` deserializes from.
pub struct Rows {
    /// The way the value of each column was last written, by position.
    ways: Vec<usize>,
}

impl Default for Rows {
    fn default() -> Self {
        Self::new()
    }
}

impl Rows {
    #[must_use]
    pub const fn new() -> Self {
        Self { ways: Vec::new() }
    }

    /// Every row `M` reads in the order of its key, soft-deleted ones too and without a default scope:
    /// `each` gets the text of some at a time, and ends the walk with an error by `false`. One statement
    /// reads them all, so the text is of one moment, and holds a connection of the pool meanwhile.
    ///
    /// # Errors
    ///
    /// When the query fails, and as [`write`](Self::write).
    pub async fn each_batch<M: Model + DeserializeOwned>(
        mut self,
        db: &Db,
        mut each: impl FnMut(&str) -> bool + Send,
    ) -> Result<()> {
        const AT_ONCE: usize = 1000;
        let mut stream = Query::<M>::whole_table().__in_stream(db).await?;
        let mut records = Vec::with_capacity(AT_ONCE);
        loop {
            let next = stream.next().await?;
            let ended = next.is_none();
            records.extend(next);
            if !records.is_empty() && (ended || records.len() == AT_ONCE) {
                if !each(&self.write(&records)?) {
                    return Err(Error::Configuration("the walk was ended".to_owned()));
                }
                records.clear();
            }
            if ended {
                return Ok(());
            }
        }
    }

    /// Whether a row that [`each_batch`](Self::each_batch) reads has a value in `column`, which `M` need not declare.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn hold<M: Model>(db: &Db, column: &str) -> Result<bool> {
        let table = crate::render::ddl::quote_table(M::TABLE);
        let column = crate::render::ddl::quote(column);
        Query::<M>::whole_table()
            .filter(crate::raw::condition(&format!(
                "{table}.{column} IS NOT NULL"
            )))
            .__in_exists(db)
            .await
    }

    /// The items of a YAML list, one for each record.
    ///
    /// # Errors
    ///
    /// `Error::Configuration` naming the column whose value the model's `Deserialize` does not
    /// give back.
    pub fn write<M: Model + DeserializeOwned>(&mut self, records: &[M]) -> Result<String> {
        if records.is_empty() {
            return Ok(String::new());
        }
        let rows = records
            .iter()
            .map(|record| self.row(record))
            .collect::<Result<Vec<_>>>()?;
        let text = serde_yaml::to_string(&rows).map_err(|e| unreadable::<M>(&e))?;
        // What the file says, not what was meant to go in it.
        let read: Vec<M> = serde_yaml::from_str(&text).map_err(|e| unreadable::<M>(&e))?;
        for (record, read) in records.iter().zip(&read) {
            if let Some(at) = changed(record, read) {
                return Err(lost::<M>(&M::COLUMNS[at]));
            }
        }
        Ok(text)
    }

    /// The mapping of one record.
    fn row<M: Model + DeserializeOwned>(&mut self, record: &M) -> Result<Value> {
        let binds = record.__binds();
        self.ways.resize(M::COLUMNS.len(), 0);
        let variants = RefCell::new(vec![&[] as &[&str]; M::COLUMNS.len()]);
        // The way that worked for the row before comes first; each column then has every way once.
        let first = self.ways.clone();
        let mut tries = vec![0; M::COLUMNS.len()];
        let mut values: Vec<Value> = binds
            .iter()
            .zip(&first)
            .map(|(bind, way)| {
                let mut ways = ways_of(bind);
                ways.swap_remove((*way).min(ways.len() - 1))
            })
            .collect();
        loop {
            let at = Cell::new(None);
            let read = M::deserialize(RowOf {
                columns: M::COLUMNS,
                values: &values,
                at: &at,
                variants: &variants,
            });
            let wrong = match read {
                Ok(read) => match changed(record, &read) {
                    None => break,
                    Some(wrong) => wrong,
                },
                Err(error) => at.get().ok_or_else(|| unreadable::<M>(&error))?,
            };
            let mut ways = ways_of(&binds[wrong]);
            ways.extend(variants.borrow()[wrong].iter().map(|name| (*name).into()));
            let way = tries[wrong];
            tries[wrong] += 1;
            if way >= ways.len() {
                return Err(lost::<M>(&M::COLUMNS[wrong]));
            }
            if way < ways_of(&binds[wrong]).len() && !matches!(binds[wrong], Bind::Null(_)) {
                self.ways[wrong] = way;
            }
            values[wrong] = ways.swap_remove(way);
        }
        Ok(Value::Mapping(
            M::COLUMNS
                .iter()
                .zip(values)
                .map(|(column, value)| (column.field.into(), value))
                .collect(),
        ))
    }
}

/// The first column whose value differs in `read`.
fn changed<M: Model>(record: &M, read: &M) -> Option<usize> {
    let (had, has) = (record.__binds(), read.__binds());
    (0..M::COLUMNS.len()).find(|at| {
        !crate::write::same_value(facts::<M>(), M::COLUMNS[*at].name, &had[*at], &has[*at])
    })
}

/// The error names no value: the message of a `Deserialize` may quote the one it refuses, and an error goes to the log.
fn lost<M: Model>(column: &ColumnInfo) -> Error {
    Error::Configuration(format!(
        "`{}.{}` cannot be written to a file and read back through the `Deserialize` of `{}`",
        M::TABLE,
        column.name,
        M::NAME
    ))
}

/// As [`lost`]. What serde says of a missing field is its name.
fn unreadable<M: Model>(error: &serde_yaml::Error) -> Error {
    let why = error.to_string();
    let why = why.find("missing field `").map_or_else(String::new, |at| {
        let name = why[at..].split('`').nth(1).unwrap_or_default();
        format!(": it wants a field `{name}`, which is no column")
    });
    Error::Configuration(format!(
        "a row of `{}` cannot be read back through the `Deserialize` of `{}`{why}",
        M::TABLE,
        M::NAME
    ))
}

/// What a stored value may be in YAML, the likeliest first. Never empty.
fn ways_of(bind: &Bind) -> Vec<Value> {
    let text = |text: String| Value::String(text);
    let json = |json: &serde_json::Value| serde_yaml::to_value(json).unwrap_or(Value::Null);
    match bind {
        // The last two have no value a column could hold, so they are found to be lost.
        Bind::Null(_) | Bind::Unencodable(_) | Bind::Held(_) => vec![Value::Null],
        Bind::Bool(v) => vec![(*v).into()],
        Bind::I16(v) => vec![(*v).into(), text(v.to_string())],
        Bind::I32(v) => vec![(*v).into(), text(v.to_string())],
        Bind::I64(v) => vec![(*v).into(), text(v.to_string())],
        Bind::F32(v) => vec![(*v).into(), text(v.to_string())],
        Bind::F64(v) => vec![(*v).into(), text(v.to_string())],
        // A `text` column may hold a document of its own (`Coded`, `Serialized`).
        Bind::Text(v) | Bind::Enum(_, v) => std::iter::once(text(v.clone()))
            .chain(serde_json::from_str(v).ok().as_ref().map(json))
            .chain(serde_yaml::from_str::<Value>(v).ok())
            .collect(),
        Bind::Bytes(v) => std::iter::once(Value::Sequence(v.iter().map(|b| (*b).into()).collect()))
            .chain(String::from_utf8(v.clone()).ok().map(text))
            .chain(serde_json::from_slice(v).ok().as_ref().map(json))
            .collect(),
        Bind::Timestamp(v) => vec![
            text(v.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)),
            text(v.naive_utc().format("%Y-%m-%dT%H:%M:%S%.f").to_string()),
            v.timestamp().into(),
        ],
        Bind::NaiveDateTime(v) => vec![
            text(v.format("%Y-%m-%dT%H:%M:%S%.f").to_string()),
            text(
                v.and_utc()
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
            ),
        ],
        Bind::Date(v) => vec![text(v.to_string())],
        Bind::Time(v) => vec![text(v.format("%H:%M:%S%.f").to_string())],
        Bind::Uuid(v) => vec![text(v.to_string())],
        Bind::Decimal(v) => numeric(&v.to_string()),
        Bind::Numeric(v) => numeric(v),
        Bind::Json(v) => vec![json(v), text(v.to_string())],
        Bind::Array(_, items) => {
            let ways: Vec<_> = items.iter().map(ways_of).collect();
            let most = ways.iter().map(Vec::len).max().unwrap_or(1);
            (0..most)
                .map(|way| {
                    let item = |ways: &Vec<Value>| ways[way.min(ways.len() - 1)].clone();
                    Value::Sequence(ways.iter().map(item).collect())
                })
                .collect()
        }
        Bind::Pg(_, held) => (held.json().as_ref().map(json).into_iter())
            .chain(std::iter::once(text(held.message().to_owned())))
            .chain(serde_json::from_str(held.message()).ok().as_ref().map(json))
            .collect(),
        Bind::Row(items) => vec![Value::Sequence(
            items
                .iter()
                .map(|item| ways_of(item).swap_remove(0))
                .collect(),
        )],
    }
}

/// Text first: a float would round it.
fn numeric(number: &str) -> Vec<Value> {
    let mut ways = vec![Value::String(number.to_owned())];
    if let Ok(v) = number.parse::<i64>() {
        ways.push(v.into());
    }
    if let Ok(v) = number.parse::<f64>() {
        ways.push(v.into());
    }
    ways
}

/// One row as a map, which notes the column it is at and the names an enum offers there.
struct RowOf<'a> {
    columns: &'static [ColumnInfo],
    values: &'a [Value],
    at: &'a Cell<Option<usize>>,
    variants: &'a RefCell<Vec<&'static [&'static str]>>,
}

impl<'de> Deserializer<'de> for RowOf<'_> {
    type Error = serde_yaml::Error;

    fn deserialize_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_map(Walk { row: self, next: 0 })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

struct Walk<'a> {
    row: RowOf<'a>,
    next: usize,
}

impl<'de> MapAccess<'de> for Walk<'_> {
    type Error = serde_yaml::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> std::result::Result<Option<K::Value>, Self::Error> {
        let Some(column) = self.row.columns.get(self.next) else {
            self.row.at.set(None);
            return Ok(None);
        };
        self.row.at.set(Some(self.next));
        seed.deserialize(column.field.into_deserializer()).map(Some)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let at = self.next;
        self.next += 1;
        seed.deserialize(Field {
            value: self.row.values[at].clone(),
            at,
            variants: self.row.variants,
        })
    }
}

/// The value of one column.
struct Field<'a> {
    value: Value,
    at: usize,
    variants: &'a RefCell<Vec<&'static [&'static str]>>,
}

macro_rules! as_the_value_does {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
            self.value.$method(visitor)
        }
    )*};
}

impl<'de> Deserializer<'de> for Field<'_> {
    type Error = serde_yaml::Error;

    as_the_value_does! {
        deserialize_any deserialize_bool deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_i128 deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64 deserialize_u128
        deserialize_f32 deserialize_f64 deserialize_char deserialize_str deserialize_string
        deserialize_bytes deserialize_byte_buf deserialize_unit deserialize_seq deserialize_map
        deserialize_identifier deserialize_ignored_any
    }

    fn deserialize_option<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if self.value.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.variants.borrow_mut()[self.at] = variants;
        self.value.deserialize_enum(name, variants, visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.value.deserialize_unit_struct(name, visitor)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.value.deserialize_tuple(len, visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.value.deserialize_tuple_struct(name, len, visitor)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.value.deserialize_struct(name, fields, visitor)
    }
}
