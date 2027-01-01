//! Cache keys and `to_param`: Rails' `ActiveRecord::Integration` and
//! `ActiveRecord::Relation#cache_key` / `cache_version`.
//!
//! A model's settings are consts the `#[model(..)]` macro writes (`cache_versioning`,
//! `collection_cache_versioning`, `cache_timestamp_format`, `cache_key`, `to_param`,
//! `param_delimiter`); the timestamp columns are the fields marked `#[timestamp(updated)]`.

use std::fmt::Write as _;
use std::marker::PhantomData;

use chrono::NaiveTime;
use md5::{Digest, Md5};

use crate::ast::SelectAst;
use crate::ast::{Func, Node};
use crate::error::{Error, Result};
use crate::exec::Executor;
use crate::model::{Column, Keyed, Model};
use crate::query::{Query, Select};
use crate::types::{Bind, Date, LogicalType, NaiveDateTime, SqlType, Timestamp};
use crate::write::Built;

/// How a cache key writes its timestamp (Rails `cache_timestamp_format`, `to_fs(:usec)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CacheFormat {
    /// `20260108123456123456`: `%Y%m%d%H%M%S%6N`, Rails' default.
    Usec,
    /// `20260108123456`: seconds (`:number`).
    Number,
    /// `20260108123456123456000`: nanoseconds (`:nsec`).
    Nsec,
    /// `2026-01-08 12:34:56` (`:db`).
    Db,
}

impl CacheFormat {
    /// The timestamp as a cache key writes it, in UTC.
    #[must_use]
    pub fn format(self, at: Timestamp) -> String {
        let pattern = match self {
            Self::Usec => "%Y%m%d%H%M%S%6f",
            Self::Number => "%Y%m%d%H%M%S",
            Self::Nsec => "%Y%m%d%H%M%S%9f",
            Self::Db => "%Y-%m-%d %H:%M:%S",
        };
        at.format(pattern).to_string()
    }
}

/// A column value a cache key reads as a timestamp: `Timestamp`, `NaiveDateTime` (UTC), `Date`
/// (midnight UTC), and an `Option` of each (NULL is no timestamp).
#[doc(hidden)]
pub trait CacheStamp {
    /// The value as a UTC instant.
    fn cache_stamp(&self) -> Option<Timestamp>;
}

impl CacheStamp for Timestamp {
    fn cache_stamp(&self) -> Option<Timestamp> {
        Some(*self)
    }
}

impl CacheStamp for NaiveDateTime {
    fn cache_stamp(&self) -> Option<Timestamp> {
        Some(self.and_utc())
    }
}

impl CacheStamp for Date {
    fn cache_stamp(&self) -> Option<Timestamp> {
        Some(self.and_time(NaiveTime::MIN).and_utc())
    }
}

impl<T: CacheStamp> CacheStamp for Option<T> {
    fn cache_stamp(&self) -> Option<Timestamp> {
        self.as_ref().and_then(CacheStamp::cache_stamp)
    }
}

// ---- records ---------------------------------------------------------------------------------

/// The key of a record as `to_param` and a cache key write it: a composite key's parts joined by
/// `delimiter`.
fn key_text(bind: &Bind, delimiter: &str) -> Option<String> {
    Some(match bind {
        Bind::Text(v) => v.clone(),
        Bind::I16(v) => v.to_string(),
        Bind::I32(v) => v.to_string(),
        Bind::I64(v) => v.to_string(),
        Bind::Uuid(v) => v.to_string(),
        Bind::Row(parts) => parts
            .iter()
            .map(|p| key_text(p, delimiter))
            .collect::<Option<Vec<_>>>()?
            .join(delimiter),
        _ => return None,
    })
}

/// `model_name.cache_key`, the record's key and its timestamp: Rails' `cache_key`,
/// `cache_version` and `cache_key_with_version`.
pub trait CacheKey: Keyed {
    /// `"<name>/<id>-<timestamp>"`; with `#[model(cache_versioning)]` or without a timestamp,
    /// `"<name>/<id>"`.
    fn cache_key(&self) -> String {
        let id = key_text(&self.key().to_bind(), "/").unwrap_or_default();
        let base = format!("{}/{id}", Self::CACHE_KEY_NAME);
        if Self::CACHE_VERSIONING {
            return base;
        }
        match self.__cache_timestamp() {
            Some(at) => format!("{base}-{}", Self::CACHE_FORMAT.format(at)),
            None => base,
        }
    }

    /// The timestamp, only with `#[model(cache_versioning)]` (and a timestamp to write).
    fn cache_version(&self) -> Option<String> {
        if Self::CACHE_VERSIONING {
            self.__cache_timestamp()
                .map(|at| Self::CACHE_FORMAT.format(at))
        } else {
            None
        }
    }

    /// The key and the version, whatever the setting: `"<name>/<id>-<timestamp>"` either way.
    fn cache_key_with_version(&self) -> String {
        match self.cache_version() {
            Some(version) => format!("{}-{version}", self.cache_key()),
            None => self.cache_key(),
        }
    }
}

impl<M: Keyed> CacheKey for M {}

// ---- to_param ---------------------------------------------------------------------------------

/// A field `#[model(to_param = field)]` can name: `String` or `Option<String>`.
#[doc(hidden)]
pub trait ParamText {
    /// The text, `None` for NULL.
    fn param_text(&self) -> Option<String>;
}

impl ParamText for String {
    fn param_text(&self) -> Option<String> {
        Some(self.clone())
    }
}

impl ParamText for Option<String> {
    fn param_text(&self) -> Option<String> {
        self.clone()
    }
}

/// Rails' `ActiveSupport::Inflector.transliterate` with the table of the `i18n` gem: a character
/// that is not in it becomes `?`.
fn transliterate(c: char) -> &'static str {
    upper_latin(c).or_else(|| lower_latin(c)).unwrap_or("?")
}

/// The ASCII form of a capital Latin letter with a diacritic.
const fn upper_latin(c: char) -> Option<&'static str> {
    Some(match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'Æ' => "AE",
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => "I",
        'Ð' | 'Ď' | 'Đ' => "D",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'Ǫ' | 'Ǭ' => "O",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => "U",
        'Ý' | 'Ŷ' | 'Ÿ' => "Y",
        'Þ' => "Th",
        'ẞ' => "SS",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
        'Ĥ' | 'Ħ' => "H",
        'Ĳ' => "IJ",
        'Ĵ' => "J",
        'Ķ' => "K",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => "L",
        'Ŋ' => "NG",
        'Œ' => "OE",
        'Ŕ' | 'Ŗ' | 'Ř' => "R",
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => "S",
        'Ţ' | 'Ť' | 'Ŧ' => "T",
        'Ŵ' => "W",
        'Ź' | 'Ż' | 'Ž' => "Z",
        _ => return None,
    })
}

/// The ASCII form of a small Latin letter with a diacritic (and of `×`).
const fn lower_latin(c: char) -> Option<&'static str> {
    Some(match c {
        '×' => "x",
        'ß' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ð' | 'ď' | 'đ' => "d",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǫ' | 'ǭ' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'þ' => "th",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' | 'ĸ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ŉ' => "'n",
        'ŋ' => "ng",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ŵ' => "w",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// Rails `String#parameterize`: lower case, each run outside `a-z 0-9 _` becomes one `-`,
/// no leading or trailing `-`.
#[must_use]
pub fn parameterize(text: &str) -> String {
    let mut ascii = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            ascii.push(c);
        } else if matches!(c, '\u{300}'..='\u{36f}')
            && ascii.ends_with(|l: char| l.is_ascii_alphabetic())
        {
            // `é` written as `e` and an accent of its own; Rails joins the two first.
        } else {
            ascii.push_str(transliterate(c));
        }
    }
    let mut out = String::with_capacity(ascii.len());
    let mut pending = false;
    for c in ascii.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if pending && !out.is_empty() {
                out.push('-');
            }
            pending = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending = true;
        }
    }
    out
}

/// Rails `truncate(length, separator: /-/, omission: "")`: past `length` characters, cut at the
/// last `-` at or before that position (or at `length` when there is none).
#[must_use]
pub fn truncate_words(text: &str, length: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= length {
        return text.to_owned();
    }
    let upto = length.min(chars.len() - 1);
    let stop = chars[..=upto]
        .iter()
        .rposition(|c| *c == '-')
        .unwrap_or(length);
    chars[..stop].iter().collect()
}

fn with_suffix(id: String, suffix: Option<String>) -> String {
    let param = suffix
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .map(|text| truncate_words(&parameterize(&text), 20))
        .filter(|text| !text.is_empty());
    match param {
        Some(param) => format!("{id}-{param}"),
        None => id,
    }
}

/// The parts of a key: one for an ordinary key, each column's for a composite one.
fn key_parts(bind: Bind) -> Vec<Bind> {
    match bind {
        Bind::Row(parts) => parts,
        one => vec![one],
    }
}

/// Rails `to_key` and `to_param` of a stored record.
pub trait ToParam: Keyed {
    /// The key's values (Rails `to_key`): one, or each column's of a composite key.
    fn to_key(&self) -> Vec<Bind> {
        key_parts(self.key().to_bind())
    }

    /// The key as text (a composite key joined by `#[model(param_delimiter = ..)]`, `_` by
    /// default); with `#[model(to_param = field)]`, `"<key>-<field parameterized, 20 characters>"`.
    fn to_param(&self) -> String {
        let id = key_text(&self.key().to_bind(), Self::PARAM_DELIMITER).unwrap_or_default();
        with_suffix(id, self.__param_suffix())
    }
}

impl<M: Keyed> ToParam for M {}

impl<M: Keyed> Built<M> {
    /// Rails `to_key` of a record from `new`: `None` until a key column is set; a part of a
    /// composite key that is not set is NULL.
    #[must_use]
    pub fn to_key(&self) -> Option<Vec<Bind>> {
        let part = |column: &&str| {
            let mut values = self.values().iter().rev();
            let bind = values.find(|(name, _)| name == column).map(|(_, b)| b)?;
            (!matches!(bind, Bind::Null(_))).then(|| bind.clone())
        };
        let parts: Vec<Option<Bind>> = M::KEY_COLUMNS.iter().map(part).collect();
        parts.iter().any(Option::is_some).then(|| {
            let or_null =
                |part: Option<Bind>| part.unwrap_or(Bind::Null(crate::types::LogicalType::Text));
            parts.into_iter().map(or_null).collect()
        })
    }

    /// Rails `to_param` of a record from `new`: `None` until every key column is set.
    #[must_use]
    pub fn to_param(&self) -> Option<String> {
        let mut parts = Vec::new();
        for column in M::KEY_COLUMNS {
            let (_, bind) = self
                .values()
                .iter()
                .rev()
                .find(|(name, _)| name == column)?;
            parts.push(key_text(bind, Self::delimiter())?);
        }
        Some(parts.join(M::PARAM_DELIMITER))
    }

    const fn delimiter() -> &'static str {
        M::PARAM_DELIMITER
    }
}

// ---- collections ------------------------------------------------------------------------------

fn hexdigest(sql: &str) -> String {
    let mut out = String::with_capacity(32);
    for byte in Md5::digest(sql.as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn collection_key<M: Model>(digest: &str, size: usize, at: Option<Timestamp>) -> String {
    let mut key = format!("{}/query-{digest}", M::CACHE_KEY_NAME);
    if !M::COLLECTION_CACHE_VERSIONING {
        match at {
            Some(at) => {
                let _ = write!(key, "-{size}-{}", M::CACHE_FORMAT.format(at));
            }
            None => {
                let _ = write!(key, "-{size}");
            }
        }
    }
    key
}

fn version<M: Model>(size: usize, at: Option<Timestamp>) -> String {
    match at {
        Some(at) => format!("{size}-{}", M::CACHE_FORMAT.format(at)),
        None => size.to_string(),
    }
}

/// A query's rows read once and kept (Rails `relation.load`): `cache_key` reads them and sends
/// nothing. `T` is what the query returns per row: the record, or the record with what it loaded.
#[derive(Clone, Debug)]
pub struct KeyedRows<M: Model, T = M> {
    rows: Vec<T>,
    digest: String,
    latest: Option<Timestamp>,
    model: PhantomData<fn() -> M>,
}

impl<M: Model, T> KeyedRows<M, T> {
    /// The rows.
    #[must_use]
    pub fn rows(&self) -> &[T] {
        &self.rows
    }

    /// `"<name>/query-<digest>-<size>-<timestamp>"` from the rows in memory.
    #[must_use]
    pub fn cache_key(&self) -> String {
        collection_key::<M>(&self.digest, self.rows.len(), self.latest)
    }

    /// `"<size>-<timestamp>"` with `#[model(collection_cache_versioning)]`.
    #[must_use]
    pub fn cache_version(&self) -> Option<String> {
        M::COLLECTION_CACHE_VERSIONING.then(|| version::<M>(self.rows.len(), self.latest))
    }
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Query<M, S, L> {
    /// Read the rows and keep them with the query's digest (Rails `load`, then `cache_key`). What the query loads
    /// comes with each row.
    pub async fn load_keyed<E: Executor>(self, db: &E) -> Result<KeyedRows<M, L::Output>>
    where
        L: crate::load::LoadSet<M>,
    {
        let digest = hexdigest(&inline_sql::<M>(self.ast_ref(), db.dialect())?);
        let mut latest = None;
        let mut rows = Vec::new();
        for row in self.__in_all(db).await? {
            let (record, loaded) = L::unwrap(row);
            latest = latest.max(M::__collection_timestamp(&record));
            rows.push(L::wrap(record, loaded));
        }
        Ok(KeyedRows {
            rows,
            digest,
            latest,
            model: PhantomData,
        })
    }
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Rows of this query that are already in memory, such as a preloaded association, as `load_keyed` returns
    /// them: `post.related(Post::comments).keyed(post.comments(), db.dialect())`.
    ///
    /// # Errors
    /// The query cannot be written in `dialect`.
    pub fn keyed(
        &self,
        rows: impl Into<Vec<M>>,
        dialect: crate::exec::Dialect,
    ) -> Result<KeyedRows<M>> {
        let rows = rows.into();
        Ok(KeyedRows {
            digest: hexdigest(&inline_sql::<M>(self.ast_ref(), dialect)?),
            latest: rows.iter().filter_map(M::__collection_timestamp).max(),
            rows,
            model: PhantomData,
        })
    }
}

fn inline_sql<M: Model>(ast: &SelectAst, dialect: crate::exec::Dialect) -> Result<String> {
    let mut ast = ast.clone();
    let table = crate::render::quote::ident(M::TABLE);
    let star = format!("{table}.{}", crate::render::quote::ident("\u{0}"));
    if !M::IGNORED_COLUMNS
        && ast.columns == crate::query::model_columns_of(crate::facts::facts::<M>())
    {
        ast.columns = vec![Node::column(M::TABLE, "\u{0}")];
    }
    Ok(crate::render::select_inline(&ast, dialect)?.replace(&star, &format!("{table}.*")))
}

fn default_stamp<M: Model>() -> Result<(&'static str, LogicalType)> {
    let name = M::UPDATED_AT.first().copied().ok_or_else(|| {
        Error::Configuration(format!(
            "`{}` has no `#[timestamp(updated)]` column to build a cache key from",
            M::NAME
        ))
    })?;
    let logical =
        crate::model::column_info(M::COLUMNS, name).map_or(LogicalType::Timestamp, |c| c.logical);
    Ok((name, logical))
}

/// The query reshaped to `COUNT(*)` and `MAX(column)` over its rows: wrapped as a derived table when it has a
/// limit, an offset, `DISTINCT`, a `GROUP BY` or set operations, which a plain aggregate would change.
fn stats_select<M: Model>(mut ast: SelectAst, column: &'static str) -> SelectAst {
    let windowed = ast.limit.is_some()
        || ast.offset.is_some()
        || ast.distinct
        || !ast.group_by.is_empty()
        || !ast.set_ops.is_empty();
    let max =
        |table: &'static str, column| Node::Func(Func::Max, vec![Node::column(table, column)]);
    if windowed {
        let alias = "subquery_for_cache_key";
        let whole = crate::query::model_columns_of(crate::facts::facts::<M>());
        // A select list of its own stays: the order may name what it selects.
        if ast.columns != whole && ast.set_ops.is_empty() {
            let stamp = "collection_cache_key_timestamp";
            let read = Node::column(M::TABLE, column);
            ast.columns.push(Node::Aliased(Box::new(read), stamp));
            return ast.wrapped(alias, vec![Node::CountStar, max(alias, stamp)]);
        }
        ast.columns = if ast.distinct {
            whole
        } else {
            vec![Node::column(M::TABLE, column)]
        };
        ast.wrapped(alias, vec![Node::CountStar, max(alias, column)])
    } else {
        ast.columns = vec![Node::CountStar, max(M::TABLE, column)];
        ast.order.clear();
        ast
    }
}

/// One statement: `COUNT(*)` and `MAX(timestamp)` of the rows the query selects (a derived
/// table when the query has a limit, an offset, `DISTINCT` or a `GROUP BY`).
async fn stats_of<M: Model, E: Executor>(
    mut ast: SelectAst,
    column: &'static str,
    logical: LogicalType,
    db: &E,
) -> Result<(usize, Option<Timestamp>)> {
    crate::query::resolve_disabled(&mut ast, db).await?;
    if ast.is_empty_set() {
        return Ok((0, None));
    }
    let ast = stats_select::<M>(ast, column);
    let statement = crate::render::select(&ast, db.dialect())?;
    let rows = db.__fetch(statement).await?;
    let Some(row) = rows.first() else {
        return Ok((0, None));
    };
    let size =
        <i64 as SqlType>::decode(row, 0)?.ok_or_else(|| Error::decode(0, "COUNT returned NULL"))?;
    let at = match logical {
        LogicalType::Date => <Date as SqlType>::decode(row, 1)?.and_then(|v| v.cache_stamp()),
        LogicalType::NaiveDateTime => {
            <NaiveDateTime as SqlType>::decode(row, 1)?.and_then(|v| v.cache_stamp())
        }
        _ => <Timestamp as SqlType>::decode(row, 1)?,
    };
    Ok((usize::try_from(size).unwrap_or(0), at))
}

async fn key_of<M: Model, E: Executor>(
    ast: &SelectAst,
    stamp: Option<(&'static str, LogicalType)>,
    db: &E,
) -> Result<String> {
    let digest = hexdigest(&inline_sql::<M>(ast, db.dialect())?);
    if M::COLLECTION_CACHE_VERSIONING {
        return Ok(collection_key::<M>(&digest, 0, None));
    }
    let (name, logical) = stamp.map_or_else(default_stamp::<M>, Ok)?;
    let (size, at) = stats_of::<M, E>(ast.clone(), name, logical, db).await?;
    Ok(collection_key::<M>(&digest, size, at))
}

async fn version_of<M: Model, E: Executor>(ast: &SelectAst, db: &E) -> Result<Option<String>> {
    if !M::COLLECTION_CACHE_VERSIONING {
        return Ok(None);
    }
    let (name, logical) = default_stamp::<M>()?;
    let (size, at) = stats_of::<M, E>(ast.clone(), name, logical, db).await?;
    Ok(Some(version::<M>(size, at)))
}

async fn key_with_version_of<M: Model, E: Executor>(ast: &SelectAst, db: &E) -> Result<String> {
    let digest = hexdigest(&inline_sql::<M>(ast, db.dialect())?);
    let (name, logical) = default_stamp::<M>()?;
    let (size, at) = stats_of::<M, E>(ast.clone(), name, logical, db).await?;
    let mut key = format!("{}/query-{digest}", M::CACHE_KEY_NAME);
    let _ = match at {
        Some(at) => write!(key, "-{size}-{}", M::CACHE_FORMAT.format(at)),
        None => write!(key, "-{size}"),
    };
    Ok(key)
}

macro_rules! collection_cache_api {
    ([$($generics:tt)*] $ty:ty) => {
        #[loco_orm_macros::terminals]
        impl<$($generics)*> $ty {
        /// Rails `relation.cache_key`: `"<name>/query-<md5 of the SQL>-<size>-<timestamp>"`, one
        /// statement; with `#[model(collection_cache_versioning)]` the key is
        /// `"<name>/query-<md5>"` and nothing is sent. A query over no row ends at `-0`.
        ///
        /// # Errors
        /// The model has no `#[timestamp(updated)]` column, or the statement failed.
        pub async fn cache_key<E: Executor>(&self, db: &E) -> Result<String> {
            key_of::<M, E>(self.ast_ref(), None, db).await
        }

        /// [`cache_key`](Self::cache_key) over another timestamp column of the model
        /// (Rails `cache_key(:written_on)`). A column of another model does not compile.
        pub async fn cache_key_with<C, E>(&self, _column: C, db: &E) -> Result<String>
        where
            C: Column<Model = M>,
            C::Type: CacheStamp,
            E: Executor,
        {
            key_of::<M, E>(
                self.ast_ref(),
                Some((C::NAME, <C::Type as SqlType>::LOGICAL)),
                db,
            )
            .await
        }

        /// Rails `relation.cache_version`: `"<size>-<timestamp>"` with
        /// `#[model(collection_cache_versioning)]`, `None` without.
        ///
        /// # Errors
        /// The model has no `#[timestamp(updated)]` column, or the statement failed.
        pub async fn cache_version<E: Executor>(&self, db: &E) -> Result<Option<String>> {
            version_of::<M, E>(self.ast_ref(), db).await
        }

        /// Rails `relation.cache_key_with_version`: the key with its size and timestamp, whatever
        /// the versioning setting.
        ///
        /// # Errors
        /// The model has no `#[timestamp(updated)]` column, or the statement failed.
        pub async fn cache_key_with_version<E: Executor>(&self, db: &E) -> Result<String> {
            key_with_version_of::<M, E>(self.ast_ref(), db).await
        }
        }
    };
}

collection_cache_api!([M: Model, S: Sync, L: Sync] Query<M, S, L>);
collection_cache_api!([M: Model, T: Sync] Select<M, T>);
