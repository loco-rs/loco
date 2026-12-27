//! Raw SQL: the escape hatch for statements the typed API does not
//! cover. The text is sent as written, with the dialect's own placeholders (`?` on
//! SQLite, `$1` on PostgreSQL); values are always binds.
//!
//! Like the typed API, a raw statement is built first and ends in a terminal that
//! takes the executor: `run` for a statement, `all` / `first` / `one` for rows.
// Schema statements belong in a migration (`loco_orm::migrate`); `execute` is for the rest.
// Rows are read all at once: there is no `stream`.

pub mod quoting;

use std::fmt::{self, Write as _};
use std::marker::PhantomData;

use crate::ast::Statement;
use crate::driver::Row;
use crate::error::{Asked, Error, Result};
use crate::exec::{Executor, Primary, Unsent};
use crate::model::Model;
use crate::names::{last, Names, MISSING};
use crate::types::{decode_nullable, decode_required, Bind, SqlType};

fn raw_label(name: Option<&'static str>) -> Option<&'static crate::ast::Label> {
    name.map(|n| crate::ast::Label::new(n, crate::ast::StatementKind::Raw))
}

/// The placeholder builders every raw statement shares; `portable` adds `bind_null` and
/// [`portable`](RawExecute::portable), `named` adds [`named`](RawExecute::named).
macro_rules! binders {
    (named $($rest:tt)*) => {
        binders!($($rest)*);

        /// Log the statement under `name` (Rails' `name` argument: `select_rows(sql, "foo")`): a statement
        /// event's [`name`](crate::exec::StatementEvent::name) answers it.
        #[must_use]
        pub const fn named(mut self, name: &'static str) -> Self {
            self.name = Some(name);
            self
        }
    };
    () => {
        /// Bind the next placeholder.
        #[allow(clippy::needless_pass_by_value)]
        #[must_use]
        pub fn bind<V: crate::types::IntoBind>(mut self, value: V) -> Self {
            self.binds.push(value.into_bind());
            self
        }
    };
    (portable) => {
        binders!();

        /// Bind NULL of the type of `V` to the next placeholder.
        #[must_use]
        pub fn bind_null<V: SqlType>(mut self) -> Self {
            self.binds.push(Bind::Null(V::LOGICAL));
            self
        }

        /// Write the text with `?` placeholders on every dialect; they are numbered `$1..` for
        /// PostgreSQL when the statement runs. See [`portable_sql`] for what is rewritten.
        #[must_use]
        pub const fn portable(mut self) -> Self {
            self.portable = true;
            self
        }
    };
}

/// A raw statement that returns no rows; built by [`execute`].
#[derive(Clone)]
pub struct RawExecute {
    sql: String,
    binds: Vec<Bind>,
    portable: bool,
    name: Option<&'static str>,
}

impl fmt::Debug for RawExecute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("RawExecute")
            .field(&Unsent(&self.sql, &self.binds))
            .finish()
    }
}

/// Start a raw statement that returns no rows: `raw::execute(text).bind(v).run().on(&db)`.
#[must_use]
pub fn execute(text: &str) -> RawExecute {
    RawExecute {
        sql: text.into(),
        binds: Vec::new(),
        portable: false,
        name: None,
    }
}

#[loco_orm_macros::terminals]
impl RawExecute {
    binders!(named portable);

    /// Run the statement and return the number of affected rows. A statement that
    /// may write needs the primary: this does not compile on a `Replica`.
    pub async fn run<E: Primary>(mut self, db: &E) -> Result<u64> {
        if self.portable {
            self.sql = portable_sql(&self.sql, db.dialect());
        }
        let defines_type = db.dialect() == crate::error::Dialect::Postgres && {
            let head = self.sql.trim_start().to_ascii_uppercase();
            head.starts_with("CREATE TYPE") || head.starts_with("DROP TYPE")
        };
        let ran = db
            .__execute(Statement {
                label: raw_label(self.name),
                ..Statement::raw(self.sql, self.binds)
            })
            .await?;
        if defines_type {
            reload_type_map(db).await?;
        }
        Ok(ran)
    }
}

/// Rails' `reload_type_map`: PostgreSQL's types are read again, after a type was created or dropped and once for each
/// result type the adapter does not recognize.
async fn reload_type_map<E: Executor>(db: &E) -> Result<()> {
    db.__fetch(Statement::raw(
        "SELECT t.oid, t.typname, t.typelem, t.typdelim, t.typtype FROM pg_type AS t",
        Vec::new(),
    ))
    .await?;
    Ok(())
}

/// Whether a result column type is one the adapter reads as text and so reloads its type map for.
fn unrecognized_type(name: &str) -> bool {
    name.starts_with("reg") || name == "anyarray"
}

/// The text of a portable raw statement for `dialect`: SQLite keeps it as written; PostgreSQL
/// numbers each `?` as `$1`, `$2`, .... A `?` inside a single-quoted string, a double-quoted
/// identifier or a `--` comment is left alone, and `??` is a literal `?` (the JSON operators).
#[must_use]
pub fn portable_sql(text: &str, dialect: crate::error::Dialect) -> String {
    if dialect != crate::error::Dialect::Postgres {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut n = 0_u32;
    let mut chars = text.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    out.push(c);
                }
                '-' if chars.peek() == Some(&'-') => {
                    out.push(c);
                    for d in chars.by_ref() {
                        out.push(d);
                        if d == '\n' {
                            break;
                        }
                    }
                }
                '?' if chars.peek() == Some(&'?') => {
                    chars.next();
                    out.push('?');
                }
                '?' => {
                    n += 1;
                    out.push('$');
                    out.push_str(&n.to_string());
                }
                _ => out.push(c),
            },
        }
    }
    out
}

/// What [`query`] can read a row into: a model or a `#[derive(Row)]` struct, whose columns are found
/// by name, or a tuple of column values, by position.
#[doc(hidden)]
pub trait FromRow: Sized + Send + 'static {
    /// Named in `Error::NotFound` and `Error::MultipleRows`.
    const NAME: &'static str;
    /// Whether reading a row runs the application's callbacks.
    #[doc(hidden)]
    const HOOKED: bool = false;
    /// Whether the columns are found by name ([`FromRow::__places`]) and not read as they come.
    #[doc(hidden)]
    const NAMED: bool = false;
    /// How many columns a type read by position takes.
    #[doc(hidden)]
    const WIDTH: usize = 0;
    /// Where the columns of this type stand among `names`, in the order `__from_raw` reads them.
    #[doc(hidden)]
    fn __places(names: &[String]) -> Result<Vec<usize>> {
        // By position: the last columns, after those of a model.
        Ok((0..Self::WIDTH)
            .map(|i| {
                (names.len() + i)
                    .checked_sub(Self::WIDTH)
                    .unwrap_or(MISSING)
            })
            .collect())
    }
    /// Read the columns that stand from `start` on.
    #[doc(hidden)]
    fn __from_raw(row: &Row, start: usize) -> Result<Self>;
}

impl<M: Model> FromRow for M {
    const NAME: &'static str = M::NAME;
    const HOOKED: bool = <M as Model>::HOOKED;
    const NAMED: bool = true;
    fn __places(names: &[String]) -> Result<Vec<usize>> {
        Ok(M::COLUMNS.iter().map(|c| last(names, c.name)).collect())
    }
    fn __from_raw(row: &Row, start: usize) -> Result<Self> {
        M::__found(row, start)
    }
}

/// A model and extra columns beside it (Rails' virtual attributes): `SELECT firms.*,
/// AVG(accounts.credit_limit) AS avg`. The model's columns are found by name. The extra values are
/// a tuple, which takes the last columns of the statement, or a `#[derive(Row)]` struct, whose
/// columns are found by name too. `raw::query::<WithValues<Firm, (f64,)>>(text)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithValues<M, V> {
    /// The model.
    pub model: M,
    /// The extra values: a tuple of 1 to 8 (`T`, or `Option<T>` for NULL), or a `#[derive(Row)]`
    /// struct.
    pub values: V,
}

/// What can stand beside the model in [`WithValues`]: a tuple or a `#[derive(Row)]` struct.
#[doc(hidden)]
pub trait ExtraValues: FromRow {}

impl<M: Model, V: ExtraValues> FromRow for WithValues<M, V> {
    const NAME: &'static str = M::NAME;
    const HOOKED: bool = <M as Model>::HOOKED;
    const NAMED: bool = true;
    fn __places(names: &[String]) -> Result<Vec<usize>> {
        let mut places = <M as FromRow>::__places(names)?;
        let extra = V::__places(names)?;
        // `SELECT 1, firms.*`: the last column is one of the model's, not an extra value.
        if !V::NAMED
            && let Some(name) = extra
                .iter()
                .filter(|place| places.contains(place))
                .find_map(|place| names.get(*place))
        {
            return Err(Error::Configuration(format!(
                "`WithValues<{}, _>` reads the last {} column(s) of the statement as extra values, \
                 and `{name}` among them is a column of the model: select the extra values after the \
                 model's columns, or read them into a `#[derive(Row)]` struct",
                M::NAME,
                V::WIDTH,
            )));
        }
        places.extend(extra);
        Ok(places)
    }
    fn __from_raw(row: &Row, start: usize) -> Result<Self> {
        Ok(Self {
            model: M::__found(row, start)?,
            values: V::__from_raw(row, start + M::COLUMNS.len())?,
        })
    }
}

/// One value of a raw row: `T` for a column that is never NULL, `Option<T>` otherwise.
#[doc(hidden)]
pub trait RawValue: Sized + Send + 'static {
    #[doc(hidden)]
    fn __read(row: &Row, index: usize) -> Result<Self>;
}

impl<T: SqlType> RawValue for T {
    fn __read(row: &Row, index: usize) -> Result<Self> {
        decode_required(
            row,
            index,
            "row",
            POSITIONS.get(index).copied().unwrap_or("#"),
        )
    }
}

impl<T: SqlType> RawValue for Option<T> {
    fn __read(row: &Row, index: usize) -> Result<Self> {
        decode_nullable(
            row,
            index,
            "row",
            POSITIONS.get(index).copied().unwrap_or("#"),
        )
    }
}

/// Read the column called `name`, which stands at `index`, of a raw row (what `#[derive(Row)]`
/// expands to): `T` for a column that is never NULL, `Option<T>` otherwise. A statement without
/// that column is a `Decode` error naming it.
#[doc(hidden)]
pub fn read_named<T: RawValue>(
    row: &Row,
    index: usize,
    row_name: &'static str,
    name: &'static str,
) -> Result<T> {
    T::__read(row, index).map_err(|e| e.in_column(row_name, name))
}

/// Where each of `columns` stands among `names` (what `#[derive(Row)]` expands to).
#[doc(hidden)]
#[must_use]
pub fn places(names: &[String], columns: &[&str]) -> Vec<usize> {
    columns.iter().map(|column| last(names, column)).collect()
}

/// How a decode error names a position of a raw row.
const POSITIONS: [&str; 8] = ["#0", "#1", "#2", "#3", "#4", "#5", "#6", "#7"];

macro_rules! tuple_from_row {
    ($($t:ident $i:tt),+) => {
        impl<$($t: RawValue),+> FromRow for ($($t,)+) {
            const NAME: &'static str = "row";
            const WIDTH: usize = [$($i),+].len();
            fn __from_raw(row: &Row, start: usize) -> Result<Self> {
                Ok(($($t::__read(row, start + $i)?,)+))
            }
        }

        impl<$($t: RawValue),+> ExtraValues for ($($t,)+) {}
    };
}

tuple_from_row!(A 0);
tuple_from_row!(A 0, B 1);
tuple_from_row!(A 0, B 1, C 2);
tuple_from_row!(A 0, B 1, C 2, D 3);
tuple_from_row!(A 0, B 1, C 2, D 3, F 4);
tuple_from_row!(A 0, B 1, C 2, D 3, F 4, G 5);
tuple_from_row!(A 0, B 1, C 2, D 3, F 4, G 5, H 6);
tuple_from_row!(A 0, B 1, C 2, D 3, F 4, G 5, H 6, I 7);

/// A raw statement that returns rows of `T`; built by [`query`].
pub struct RawQuery<T> {
    sql: String,
    binds: Vec<Bind>,
    portable: bool,
    _row: PhantomData<fn() -> T>,
}

/// Start a raw statement whose rows are read into `T`: a model or a `#[derive(Row)]` struct, whose
/// columns are found by name, or a tuple of column values by position (`(i64,)` for a single
/// column).
///
/// By name as Rails' `find_by_sql` does it: the order of the columns and other columns beside them do
/// not matter, a column of the struct the statement did not return is an [`Error::Decode`] that names
/// it, and of two columns with one name (`SELECT * FROM posts JOIN comments ..`) the last is read:
/// select `posts.*`, or `comments.*, posts.*`, for a `Post`.
///
/// `raw::query::<(String, i64)>(text).bind(v).all().on(&db)`.
#[must_use]
pub fn query<T: FromRow>(text: &str) -> RawQuery<T> {
    RawQuery {
        sql: text.into(),
        binds: Vec::new(),
        portable: false,
        _row: PhantomData,
    }
}

#[loco_orm_macros::terminals]
impl<T: FromRow> RawQuery<T> {
    binders!(portable);

    /// Every row the statement returns.
    pub async fn all<E: Executor>(mut self, db: &E) -> Result<Vec<T>> {
        if self.portable {
            self.sql = portable_sql(&self.sql, db.dialect());
        }
        let statement = Statement::raw(self.sql, self.binds);
        let names = Names::raw::<T>();
        if T::HOOKED {
            // A callback is the application's code: it runs once the statement is over.
            let rows = db.__fetch(statement).await?;
            let rows = names.rows(rows)?;
            return rows.iter().map(|row| T::__from_raw(row, 0)).collect();
        }
        crate::exec::receive::records(statement, None, names, db, |row| T::__from_raw(&row, 0))
            .await
    }

    /// The first row the statement returns. The text is sent as written: no `LIMIT`
    /// is added.
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<T>> {
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// Exactly one row (Rails `sole`): `Error::NotFound` for none, `Error::MultipleRows`
    /// for more.
    pub async fn sole<E: Executor>(self, db: &E) -> Result<T> {
        self.__in_one(db).await
    }

    /// Exactly one row, like [`sole`](Self::sole).
    pub async fn one<E: Executor>(self, db: &E) -> Result<T> {
        let mut rows = self.__in_all(db).await?;
        match rows.len() {
            1 => rows.pop().ok_or(Error::not_found(T::NAME)),
            0 => Err(Error::not_found(T::NAME)),
            _ => Err(Error::MultipleRows {
                model: T::NAME,
                query: Asked::default(),
            }),
        }
    }
}

// ---- the result object ---------------------------------------------------------

/// One value of a [`ResultSet`] row.
#[derive(Clone, Debug, PartialEq)]
pub enum Cast {
    /// SQL `NULL` (Ruby `nil`).
    Null,
    /// An integer (Ruby `Integer`).
    Int(i64),
    /// A floating-point number (Ruby `Float`).
    Float(f64),
    /// Text, or any value no cast type applies to (Ruby `String`).
    Text(String),
}

/// What a result column's raw text is read as by [`ResultSet::cast_values`]
/// (Rails `Type::Integer`, `Type::Float`); a column without one is read as is
/// (Rails' identity `Type::Value`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastType {
    /// Read with Ruby's `to_i` (Rails `Type::Integer`): leading digits, `0` when none.
    Integer,
    /// SQLite's integer column type (Rails `SQLite3Adapter::SQLite3Integer`).
    Sqlite3Integer,
    /// A `date` column.
    Date,
    /// A `datetime` / `timestamp` column.
    DateTime,
    /// Read as a float (Rails `Type::Float`); `0.0` when it does not parse.
    Float,
    /// A PostgreSQL enum type (Rails `OID::Enum`): the label, unchanged.
    Enum,
    /// The value, unchanged.
    Identity,
}

impl CastType {
    /// Read `value` as this type (Rails `type.cast` / `deserialize`).
    #[must_use]
    pub fn cast(self, value: &Cast) -> Cast {
        let text = match value {
            Cast::Null => return Cast::Null,
            Cast::Int(i) => i.to_string(),
            Cast::Float(f) => f.to_string(),
            Cast::Text(t) => t.clone(),
        };
        match self {
            Self::Identity | Self::Date | Self::DateTime | Self::Enum => value.clone(),
            // Ruby's `to_i`: an optional sign and the leading digits (`"1.1"` is 1, `"1-2"` is 1,
            // `"abc"` is 0).
            Self::Integer | Self::Sqlite3Integer => {
                let t = text.trim_start();
                let (sign, digits) = match t.strip_prefix('-') {
                    Some(rest) => (-1, rest),
                    None => (1, t.strip_prefix('+').unwrap_or(t)),
                };
                let end = digits
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(digits.len());
                Cast::Int(digits[..end].parse::<i64>().map_or(0, |n| sign * n))
            }
            Self::Float => text.trim().parse().map_or(Cast::Float(0.0), Cast::Float),
        }
    }
}

/// The rows of a statement with their column names and cast types
/// (`ActiveRecord::Result`): built by [`select_all`] or by hand with [`ResultSet::new`].
///
/// A statement that returns no row has no columns here (the driver reads the names off a row).
#[derive(Clone, PartialEq)]
pub struct ResultSet {
    columns: Vec<String>,
    rows: Vec<Vec<Cast>>,
    types: Vec<Option<CastType>>,
    /// The driver's declared type of each column (`INTEGER`, `DATE`, ..), empty when the result was built by hand.
    declared: Vec<String>,
    /// Whether the driver says each column is of an enum type; empty as `declared` is.
    enums: Vec<bool>,
    affected_rows: Option<usize>,
}

impl fmt::Debug for ResultSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let row = |row: &Vec<Cast>| -> Vec<String> {
            (self.columns.iter().zip(row))
                .map(|(name, value)| format!("{:?}", crate::filter::Named(name, value)))
                .collect()
        };
        f.debug_struct("ResultSet")
            .field("columns", &self.columns)
            .field("rows", &self.rows.iter().map(row).collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// One row of a [`ResultSet`] as Rails' row hash: column name to value, in column order.
/// When two columns share a name the later value wins and the key keeps its first place.
#[derive(Clone, PartialEq)]
pub struct ResultRow {
    cells: Vec<(String, Cast)>,
}

impl fmt::Debug for ResultRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = |(name, value): &(String, Cast)| {
            (
                name.clone(),
                format!("{:?}", crate::filter::Named(name, value)),
            )
        };
        f.debug_map().entries(self.cells.iter().map(shown)).finish()
    }
}

impl ResultRow {
    /// The column names, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<&str> {
        self.cells.iter().map(|(k, _)| k.as_str()).collect()
    }

    /// The value of column `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Cast> {
        self.cells.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// Number of distinct columns.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.cells.len()
    }

    /// True when the row has no column.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The `(column, value)` pairs, in order.
    #[must_use]
    pub fn cells(&self) -> &[(String, Cast)] {
        &self.cells
    }
}

impl ResultSet {
    /// A result over `columns` and `rows`; `types[i]` casts column `i` (`None`, or a column past
    /// the end of `types`, is read as is).
    #[must_use]
    pub const fn new(
        columns: Vec<String>,
        rows: Vec<Vec<Cast>>,
        types: Vec<Option<CastType>>,
    ) -> Self {
        Self {
            columns,
            rows,
            types,
            declared: Vec::new(),
            enums: Vec::new(),
            affected_rows: None,
        }
    }

    /// Record the number of rows the statement touched (`Result.new(.., affected_rows: n)`).
    #[must_use]
    pub const fn with_affected_rows(mut self, n: usize) -> Self {
        self.affected_rows = Some(n);
        self
    }

    /// Rows the statement touched, when known.
    #[must_use]
    pub const fn affected_rows(&self) -> Option<usize> {
        self.affected_rows
    }

    /// `includes_column?`: is there a column named `name`.
    #[must_use]
    pub fn includes_column(&self, name: &str) -> bool {
        self.columns.iter().any(|c| c == name)
    }

    /// Column name to its position; when a name repeats, the last position (a Ruby hash).
    #[must_use]
    pub fn column_indexes(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for (i, name) in self.columns.iter().enumerate() {
            match out.iter_mut().find(|(k, _)| k == name) {
                Some(slot) => slot.1 = i,
                None => out.push((name.clone(), i)),
            }
        }
        out
    }

    /// The type of the column the driver declared (Rails `result.column_types[name]`): `None` for an unknown column or one whose
    /// declared type is none of `CastType`'s.
    #[must_use]
    pub fn declared_type(&self, name: &str) -> Option<CastType> {
        let at = self.columns.iter().position(|c| c == name)?;
        self.declared_type_at(at)
    }

    /// Whether every value of column `at` is a `YYYY-MM-DD HH:MM:SS[.f]` text and at least one is not null.
    fn column_looks_like_datetime(&self, at: usize) -> bool {
        let shape = |t: &str| {
            let b = t.as_bytes();
            b.len() >= 19
                && b[4] == b'-'
                && b[7] == b'-'
                && b[10] == b' '
                && b[13] == b':'
                && b[16] == b':'
                && b[..4].iter().all(u8::is_ascii_digit)
        };
        let mut seen = false;
        for row in &self.rows {
            match row.get(at) {
                Some(Cast::Text(t)) if shape(t) => seen = true,
                Some(Cast::Null) | None => {}
                _ => return false,
            }
        }
        seen
    }

    /// [`declared_type`](Self::declared_type) by position (Rails `result.column_types[0]`).
    #[must_use]
    pub fn declared_type_at(&self, at: usize) -> Option<CastType> {
        if self.enums.get(at) == Some(&true) {
            return Some(CastType::Enum);
        }
        let declared = self.declared.get(at)?.to_ascii_uppercase();
        // `datetime(6)` is a `DATETIME` with a precision.
        match declared.split('(').next().unwrap_or_default().trim() {
            "INTEGER" | "INT" => Some(CastType::Sqlite3Integer),
            "INT2" | "INT4" | "INT8" | "SMALLINT" | "BIGINT" => Some(CastType::Integer),
            "DATE" => Some(CastType::Date),
            "DATETIME" | "TIMESTAMP" | "TIMESTAMPTZ" => Some(CastType::DateTime),
            // sqlx names a SQLite column declared `datetime(6)` `NULL`: the declared type is read off the values.
            "NULL" if self.column_looks_like_datetime(at) => Some(CastType::DateTime),
            "REAL" | "FLOAT4" | "FLOAT8" | "DOUBLE" => Some(CastType::Float),
            _ => None,
        }
    }

    /// Column name to the type it was given; a column without one is left out (Rails' `{}`).
    #[must_use]
    pub fn column_types(&self) -> Vec<(String, CastType)> {
        self.columns
            .iter()
            .zip(&self.types)
            .filter_map(|(c, t)| t.map(|t| (c.clone(), t)))
            .collect()
    }

    fn row_hash(&self, row: &[Cast]) -> ResultRow {
        let mut cells: Vec<(String, Cast)> = Vec::new();
        for (name, value) in self.columns.iter().zip(row) {
            match cells.iter_mut().find(|(k, _)| k == name) {
                Some(slot) => slot.1 = value.clone(),
                None => cells.push((name.clone(), value.clone())),
            }
        }
        ResultRow { cells }
    }

    /// Every row as a row hash (`to_a`).
    #[must_use]
    pub fn to_a(&self) -> Vec<ResultRow> {
        self.iter().collect()
    }

    /// Each row as a row hash (`each`); the iterator knows its length (a sized enumerator).
    #[must_use = "the iterator is lazy"]
    pub fn iter(&self) -> impl ExactSizeIterator<Item = ResultRow> + '_ {
        self.rows.iter().map(|r| self.row_hash(r))
    }

    /// The first row (`first`).
    #[must_use]
    pub fn first(&self) -> Option<ResultRow> {
        self.rows.first().map(|r| self.row_hash(r))
    }

    /// The first `n` rows (`first(n)`).
    #[must_use]
    pub fn first_n(&self, n: usize) -> Vec<ResultRow> {
        self.rows.iter().take(n).map(|r| self.row_hash(r)).collect()
    }

    /// The last row (`last`).
    #[must_use]
    pub fn last(&self) -> Option<ResultRow> {
        self.rows.last().map(|r| self.row_hash(r))
    }

    /// The last `n` rows, in order (`last(n)`).
    #[must_use]
    pub fn last_n(&self, n: usize) -> Vec<ResultRow> {
        let skip = self.rows.len().saturating_sub(n);
        self.rows
            .iter()
            .skip(skip)
            .map(|r| self.row_hash(r))
            .collect()
    }

    /// The column names, in order.
    #[must_use]
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// The rows as they came.
    #[must_use]
    pub fn rows(&self) -> &[Vec<Cast>] {
        &self.rows
    }

    /// Number of rows.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.rows.len()
    }

    /// True when there are no rows.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The cast type of column `name`: `Identity` for one with no type given.
    #[must_use]
    pub fn column_type(&self, name: &str) -> Option<CastType> {
        let index = self.columns.iter().position(|c| c == name)?;
        Some(
            self.types
                .get(index)
                .copied()
                .flatten()
                .unwrap_or(CastType::Identity),
        )
    }

    /// Every row with each value cast by its column's type.
    #[must_use]
    pub fn cast_values(&self) -> Vec<Vec<Cast>> {
        self.cast_with(&[])
    }

    /// [`cast_values`](Self::cast_values), with `overrides` (`(column, type)`) used instead of the
    /// column's own type.
    #[must_use]
    pub fn cast_values_with(&self, overrides: &[(&str, CastType)]) -> Vec<Vec<Cast>> {
        self.cast_with(overrides)
    }

    /// The cast values of a one-column result, flat (Rails returns a one-dimensional array for it);
    /// `None` when the result has another number of columns.
    #[must_use]
    pub fn cast_column(&self) -> Option<Vec<Cast>> {
        (self.columns.len() == 1).then(|| {
            self.cast_with(&[])
                .into_iter()
                .filter_map(|mut row| row.pop())
                .collect()
        })
    }

    fn cast_with(&self, overrides: &[(&str, CastType)]) -> Vec<Vec<Cast>> {
        let types: Vec<CastType> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, name)| {
                overrides
                    .iter()
                    .find(|(c, _)| c == name)
                    .map(|(_, t)| *t)
                    .or_else(|| self.types.get(i).copied().flatten())
                    .unwrap_or(CastType::Identity)
            })
            .collect();
        self.rows
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(i, v)| types.get(i).copied().unwrap_or(CastType::Identity).cast(v))
                    .collect()
            })
            .collect()
    }
}

/// A raw statement whose rows come back as a [`ResultSet`]; built by [`select_all`].
#[doc(hidden)]
pub struct SelectAll {
    sql: String,
    binds: Vec<Bind>,
    dirties: bool,
    name: Option<&'static str>,
}

/// `connection.select_all(text)`: run `text` and keep every row with its column names.
#[must_use]
pub fn select_all(text: &str) -> SelectAll {
    SelectAll {
        sql: text.into(),
        binds: Vec::new(),
        dirties: false,
        name: None,
    }
}

#[loco_orm_macros::terminals]
impl SelectAll {
    binders!(named);

    /// `connection.exec_query(text)`: the statement reads, but the query cache treats it as a
    /// write and forgets every cached read before it is sent (Rails cannot tell what
    /// `exec_query` runs).
    #[must_use]
    pub const fn dirties_cache(mut self) -> Self {
        self.dirties = true;
        self
    }

    /// Run it. Values are read as integer, then float, then text.
    pub async fn run<E: Executor>(self, db: &E) -> Result<ResultSet> {
        if self.dirties {
            db.__dirty_cache();
        }
        let rows = db
            .__fetch(Statement {
                skip_cache: self.dirties,
                label: raw_label(self.name),
                ..Statement::raw(self.sql.clone(), self.binds.clone())
            })
            .await?;
        let declared = rows
            .first()
            .map(super::driver::Row::column_type_names)
            .unwrap_or_default();
        let enums = rows
            .first()
            .map(super::driver::Row::enum_columns)
            .unwrap_or_default();
        if db.dialect() == crate::error::Dialect::Postgres {
            reload_unrecognized_types(db, &declared).await?;
        }
        let columns = match rows.first() {
            Some(row) => row.column_names(),
            None if reads(&self.sql) => probe_columns(db, &self.sql, &self.binds).await?,
            None => Vec::new(),
        };
        let rows = rows
            .iter()
            .map(|row| (0..row.len()).map(|i| cast_value(row, i)).collect())
            .collect();
        Ok(ResultSet {
            columns,
            rows,
            types: Vec::new(),
            declared,
            enums,
            affected_rows: None,
        })
    }
}

/// The PostgreSQL step of [`SelectAll::run`]: the type map reloaded once per declared type it
/// does not know.
async fn reload_unrecognized_types<E: Executor>(db: &E, declared: &[String]) -> Result<()> {
    for name in declared {
        let name = name.to_ascii_lowercase();
        if unrecognized_type(&name) && crate::driver::warnings::first_reload_of_type(&name) {
            reload_type_map(db).await?;
        }
    }
    Ok(())
}

/// The value at `i` of a row [`SelectAll::run`] read, as integer, then float, then text.
fn cast_value(row: &Row, i: usize) -> Cast {
    // By the storage class the value holds: SQLite reads text as 0
    // through an integer getter when the column's declared type is unknown.
    if let Ok(key) = row.get_key(i) {
        match key {
            None => return Cast::Null,
            Some(Bind::I64(v)) => return Cast::Int(v),
            Some(Bind::F64(v)) => return Cast::Float(v),
            Some(Bind::Text(v)) => return Cast::Text(v),
            Some(Bind::Json(v)) => return Cast::Text(v.to_string()),
            Some(_) => {}
        }
    }
    if let Ok(v) = row.get_i64(i) {
        v.map_or(Cast::Null, Cast::Int)
    } else if let Ok(v) = row.get_f64(i) {
        v.map_or(Cast::Null, Cast::Float)
    } else if let Ok(v) = row.get_string(i) {
        v.map_or(Cast::Null, Cast::Text)
    } else {
        cast_temporal(row, i)
    }
}

/// The tail of [`cast_value`]: a boolean, decimal, date, time, timestamp or JSON value as text,
/// else NULL.
fn cast_temporal(row: &Row, i: usize) -> Cast {
    if let Ok(Some(v)) = row.get_date(i) {
        // A date, time or timestamp column the server does not send as
        // text: its ISO text (Rails with `decode_dates` off).
        Cast::Text(v.to_string())
    } else if let Ok(Some(v)) = row.get_naive_datetime(i) {
        Cast::Text(v.format("%Y-%m-%d %H:%M:%S%.f").to_string())
    } else if let Ok(Some(v)) = row.get_time(i) {
        Cast::Text(v.format("%H:%M:%S%.f").to_string())
    } else if let Ok(Some(v)) = row.get_timestamp(i) {
        Cast::Text(v.format("%Y-%m-%d %H:%M:%S%.f+00").to_string())
    } else if let Ok(Some(v)) = row.get_bool(i) {
        Cast::Text(v.to_string())
    } else if let Ok(Some(v)) = row.get_decimal(i) {
        Cast::Text(v.to_string())
    } else if let Ok(Some(v)) = row.get_json(i) {
        Cast::Text(v.to_string())
    } else {
        Cast::Null
    }
}

/// Does `text` read rows (`SELECT`, `WITH`, `VALUES`, `PRAGMA`, `SHOW`)?
fn reads(text: &str) -> bool {
    let head = text.trim_start();
    ["select", "with", "values", "pragma", "show"]
        .iter()
        .any(|w| {
            head.get(..w.len())
                .is_some_and(|h| h.eq_ignore_ascii_case(w))
        })
}

/// The column names of a `SELECT` that returned no row: the same text is run as
/// `SELECT q.* FROM (SELECT 1) d LEFT OUTER JOIN (<text>) q ON 1 = 0`, which yields exactly one row of
/// NULLs that carries the names. (`PRAGMA` and `SHOW` cannot be a subquery and keep no columns.)
async fn probe_columns<E: Executor>(db: &E, text: &str, binds: &[Bind]) -> Result<Vec<String>> {
    let head = text.trim_start();
    let subquery = ["select", "with", "values"].iter().any(|w| {
        head.get(..w.len())
            .is_some_and(|h| h.eq_ignore_ascii_case(w))
    });
    if !subquery {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT q.* FROM (SELECT 1) d LEFT OUTER JOIN ({}) q ON 1 = 0",
        text.trim().trim_end_matches(';')
    );
    let rows = db
        .__fetch(Statement {
            skip_cache: true,
            internal: true,
            ..Statement::raw(sql, binds.to_vec())
        })
        .await?;
    Ok(rows.first().map(Row::column_names).unwrap_or_default())
}

/// `connection.exec_query(text)`: a statement of any kind, answered as a [`ResultSet`]. A read
/// keeps its columns even when it returns no row; a write has no columns and carries
/// [`ResultSet::affected_rows`]; a write with `RETURNING` carries the returned rows too.
/// Built by [`exec_query`].
#[derive(Clone)]
pub struct ExecQuery {
    sql: String,
    binds: Vec<Bind>,
}

impl fmt::Debug for ExecQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ExecQuery")
            .field(&Unsent(&self.sql, &self.binds))
            .finish()
    }
}

/// Start `exec_query`: `raw::exec_query("UPDATE t SET a = ?").bind(1_i64).run().on(&db)`.
#[must_use]
pub fn exec_query(text: &str) -> ExecQuery {
    ExecQuery {
        sql: text.into(),
        binds: Vec::new(),
    }
}

#[loco_orm_macros::terminals]
impl ExecQuery {
    binders!();

    /// Run it. Like Rails, the query cache treats `exec_query` as a write and forgets what it
    /// cached, so this needs the primary.
    pub async fn run<E: Primary>(self, db: &E) -> Result<ResultSet> {
        let is_read = reads(&self.sql);
        let returning = self.sql.to_ascii_lowercase().contains(" returning ");
        if is_read || returning {
            let mut set = SelectAll {
                sql: self.sql,
                binds: self.binds,
                dirties: true,
                name: None,
            }
            .__in_run(db)
            .await?;
            // PostgreSQL answers a `SELECT` with the row count as its command tag (`PG::Result#cmd_tuples`), which
            // Rails reports as `affected_rows`; SQLite has no count for a read (0).
            if !is_read || db.dialect() == crate::error::Dialect::Postgres {
                set.affected_rows = Some(set.rows.len());
            }
            Ok(set)
        } else {
            db.__dirty_cache();
            let n = db
                .__execute(Statement {
                    skip_cache: true,
                    ..Statement::raw(self.sql, self.binds)
                })
                .await?;
            Ok(ResultSet::new(Vec::new(), Vec::new(), Vec::new())
                .with_affected_rows(usize::try_from(n).unwrap_or(usize::MAX)))
        }
    }
}

/// An `INSERT` that answers with the new row's id (`exec_insert` / `insert` / `create`);
/// built by [`insert`].
#[derive(Clone)]
pub struct RawInsert {
    sql: String,
    binds: Vec<Bind>,
    returning: Option<String>,
    sequence: Option<(String, String)>,
    id_value: Option<i64>,
    /// An id of any type the caller chose (`insert(sql, nil, nil, "vuvuzela")`), handed back by `run_value`.
    id_bind: Option<Bind>,
    name: Option<&'static str>,
    discover_key: bool,
}

impl fmt::Debug for RawInsert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("RawInsert")
            .field(&Unsent(&self.sql, &self.binds))
            .finish()
    }
}

/// Start a raw `INSERT`:
/// `raw::insert("INSERT INTO t (a) VALUES (?)").bind(1_i64).returning("id").run().on(&db)`.
#[must_use]
pub fn insert(text: &str) -> RawInsert {
    RawInsert {
        sql: text.into(),
        binds: Vec::new(),
        returning: None,
        sequence: None,
        id_value: None,
        id_bind: None,
        name: None,
        discover_key: false,
    }
}

#[loco_orm_macros::terminals]
impl RawInsert {
    binders!(named);

    /// `insert(sql, name)` with no key given: read the table's primary key first (Rails asks the schema,
    /// `PRAGMA table_xinfo` and the table's `sqlite_master` row on SQLite, both named `SCHEMA`) and take it as
    /// the `RETURNING` column.
    #[must_use]
    pub const fn returning_primary_key(mut self) -> Self {
        self.discover_key = true;
        self
    }

    /// Ask the database for column `pk` of the new row (`RETURNING "pk"`, the adapter's default).
    #[must_use]
    pub fn returning(mut self, pk: &str) -> Self {
        self.returning = Some(pk.into());
        self
    }

    /// The adapter with `insert_returning: false`: the id is read after the insert from the
    /// connection's own counter: SQLite `last_insert_rowid()`, PostgreSQL
    /// `currval(pg_get_serial_sequence(table, pk))`. The counter belongs to the connection, so on a
    /// pool the insert and the read run in one transaction; on a pinned `Connection` or
    /// inside a transaction they share the connection already. A statement that took no id from
    /// the sequence answers `None` on PostgreSQL.
    #[must_use]
    pub fn read_back(mut self, table: &str, pk: &str) -> Self {
        self.sequence = Some((table.into(), pk.into()));
        self
    }

    /// The id the caller already chose (`insert(sql, id_value)`): the insert runs and this is what
    /// comes back.
    #[must_use]
    pub const fn id_value(mut self, id: i64) -> Self {
        self.id_value = Some(id);
        self
    }

    /// The id the caller already chose, of any type (`insert(sql, nil, nil, "vuvuzela")`): the insert runs and
    /// [`run_value`](Self::run_value) answers it as given. Where the id is a number, [`id_value`](Self::id_value)
    /// and `run` do the same.
    #[must_use]
    pub fn id_value_of<V: crate::types::IntoBind>(mut self, id: V) -> Self {
        self.id_bind = Some(id.into_bind());
        self
    }

    /// [`run`](Self::run), answering the id as a [`Cast`]: the one [`id_value_of`](Self::id_value_of) chose, whatever
    /// its type, else the new row's id as an integer.
    pub async fn run_value<E: Primary>(self, db: &E) -> Result<Option<Cast>> {
        let chosen = self.id_bind.clone();
        let id = self.__in_run(db).await?;
        Ok(match chosen {
            Some(Bind::Text(t)) => Some(Cast::Text(t)),
            Some(Bind::I64(n)) => Some(Cast::Int(n)),
            Some(Bind::I32(n)) => Some(Cast::Int(i64::from(n))),
            Some(Bind::I16(n)) => Some(Cast::Int(i64::from(n))),
            Some(Bind::F64(f)) => Some(Cast::Float(f)),
            Some(_) => None,
            None => id.map(Cast::Int),
        })
    }

    /// Run it and answer the new id.
    pub async fn run<E: Primary>(self, db: &E) -> Result<Option<i64>> {
        // `read_back` reads the connection's own counter: on a pool the insert and the read
        // must share one connection, so they run in a transaction (Rails' `insert` is
        // `INSERT .. RETURNING` and has no such hazard).
        if self.sequence.is_some()
            && self.returning.is_none()
            && self.id_value.is_none()
            && let Some(pool) = db.__pool()
        {
            return pool
                .transaction(async |tx| self.clone().run_here(tx).await)
                .await;
        }
        self.run_here(db).await
    }

    async fn run_here<E: Primary>(mut self, db: &E) -> Result<Option<i64>> {
        let statement = |sql: String, binds: Vec<Bind>| Statement {
            label: raw_label(self.name),
            ..Statement::raw(sql, binds)
        };
        if self.discover_key && self.returning.is_none() {
            self.returning = discover_key(db, &self.sql).await?;
        }
        if let Some(pk) = &self.returning {
            let sql = format!(
                "{} RETURNING {}",
                self.sql.trim_end().trim_end_matches(';'),
                crate::render::quote::ident(pk)
            );
            let rows = db.__fetch(statement(sql, self.binds)).await?;
            let id = match rows.first() {
                Some(row) => row.get_i64(0)?,
                None => None,
            };
            return Ok(self.id_value.or(id));
        }
        db.__execute(statement(self.sql, self.binds)).await?;
        if let Some(id) = self.id_value {
            return Ok(Some(id));
        }
        read_back(db, self.name, self.sequence).await
    }
}

/// The tail of [`RawInsert::run_here`] for an insert with no `RETURNING` and no given id: the
/// new id read back from the connection's own counter for `sequence` (`(table, key column)`).
async fn read_back<E: Primary>(
    db: &E,
    name: Option<&'static str>,
    sequence: Option<(String, String)>,
) -> Result<Option<i64>> {
    let statement = |sql: String, binds: Vec<Bind>| Statement {
        label: raw_label(name),
        ..Statement::raw(sql, binds)
    };
    let Some((table, pk)) = sequence else {
        return Ok(None);
    };
    let read = if db.dialect() == crate::error::Dialect::Postgres {
        statement(
            "SELECT currval(pg_get_serial_sequence($1, $2))".into(),
            vec![Bind::Text(table), Bind::Text(pk)],
        )
    } else {
        statement("SELECT last_insert_rowid()".into(), Vec::new())
    };
    match db.__fetch(read).await {
        Ok(rows) => Ok(match rows.first() {
            Some(row) => row.get_i64(0)?,
            None => None,
        }),
        Err(Error::Database(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The primary key column of the table an `INSERT INTO <table>` names, read as Rails does on SQLite.
async fn discover_key<E: Primary>(db: &E, sql: &str) -> Result<Option<String>> {
    let rest = sql.trim_start()[6.min(sql.trim_start().len())..].trim_start();
    let rest = rest
        .get(4..)
        .filter(|_| rest.to_ascii_lowercase().starts_with("into"))
        .unwrap_or(rest)
        .trim_start();
    let table: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '(')
        .collect::<String>()
        .trim_matches(|c| c == '"' || c == '`')
        .to_owned();
    let schema = |sql: String| Statement {
        skip_cache: true,
        label: Some(crate::ast::Label::new(
            "",
            crate::ast::StatementKind::Schema,
        )),
        ..Statement::raw(sql, Vec::new())
    };
    if db.dialect() == crate::error::Dialect::Postgres {
        let keys = crate::migrate::reflect::Reflect::schema(db)
            .primary_key(&table)
            .await?;
        return Ok(keys.into_iter().next());
    }
    let info = db
        .__fetch(schema(format!(
            "PRAGMA table_xinfo({})",
            crate::render::quote::ident(&table)
        )))
        .await?;
    db.__fetch(schema(format!(
        "SELECT sql FROM (SELECT * FROM sqlite_master UNION ALL SELECT * FROM sqlite_temp_master) WHERE type = 'table' AND name = {}",
        crate::render::quote::text(&table)
    )))
    .await?;
    let mut key = None;
    for row in &info {
        if row.get_i64(5)?.unwrap_or(0) > 0 && key.is_none() {
            key = row.get_string(1)?;
        }
    }
    Ok(key)
}

/// One value of a row of [`insert_values`]: a bound value or SQL text written as is.
#[derive(Clone, Debug, PartialEq)]
pub enum InsertValue {
    /// A bound value (`?` / `$n`).
    Bound(Bind),
    /// SQL text, never escaped (`Arel.sql("DEFAULT")`, `Arel.sql("*")`).
    Literal(String),
}

impl InsertValue {
    /// A bound value, sent with the type it has in Rust: PostgreSQL refuses a text for an integer column. An untyped
    /// `'1'`, which takes the type of the column, is a [`literal`](Self::literal);
    /// [`quote_string`](quoting::quote_string) escapes one.
    #[must_use]
    pub fn bound<V: crate::types::IntoBind>(value: V) -> Self {
        Self::Bound(value.into_bind())
    }

    /// A boolean written as Rails' abstract `Quoting` writes it, in place: `'t'` or `'f'` (`quoted_true` / `quoted_false`).
    #[must_use]
    pub fn abstract_bool(value: bool) -> Self {
        Self::Literal(if value { "'t'" } else { "'f'" }.to_owned())
    }

    /// SQL text written as is: `InsertValue::literal("DEFAULT")`.
    #[must_use]
    pub fn literal(sql: impl Into<String>) -> Self {
        Self::Literal(sql.into())
    }
}

/// `INSERT INTO t (cols) VALUES (..), (..)` where a value may be SQL text written unescaped
/// (Rails `create_values_list([[1, Arel.sql("DEFAULT")]])`); built by [`insert_values`].
/// The typed `insert_all` binds every value of its column type; this is the escape hatch.
#[derive(Clone, PartialEq)]
pub struct RawInsertValues {
    table: String,
    columns: Vec<String>,
    rows: Vec<Vec<InsertValue>>,
    select: Option<String>,
}

impl fmt::Debug for RawInsertValues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let row = |row: &Vec<InsertValue>| -> Vec<String> {
            (self.columns.iter().zip(row))
                .map(|(name, value)| format!("{:?}", crate::filter::Named(name, value)))
                .collect()
        };
        f.debug_struct("RawInsertValues")
            .field("table", &self.table)
            .field("columns", &self.columns)
            .field("rows", &self.rows.iter().map(row).collect::<Vec<_>>())
            .field("select", &self.select)
            .finish()
    }
}

/// Start a raw `INSERT .. VALUES` into `table`:
/// `raw::insert_values("users").columns(["name"]).row([InsertValue::literal("DEFAULT")])`.
#[must_use]
pub fn insert_values(table: &str) -> RawInsertValues {
    RawInsertValues {
        table: table.into(),
        columns: Vec::new(),
        rows: Vec::new(),
        select: None,
    }
}

#[loco_orm_macros::terminals]
impl RawInsertValues {
    /// The columns every row names (none: `INSERT INTO t VALUES (..)`).
    #[must_use]
    pub fn columns<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.columns = names.into_iter().map(str::to_owned).collect();
        self
    }

    /// Take the rows from a `SELECT` written as SQL text, in place of `VALUES` (Arel `InsertManager#select`):
    /// `INSERT INTO t (cols) (SELECT ..)`.
    #[must_use]
    pub fn select_sql(mut self, text: &str) -> Self {
        self.select = Some(text.to_owned());
        self
    }

    /// Append a row.
    #[must_use]
    pub fn row(mut self, values: impl IntoIterator<Item = InsertValue>) -> Self {
        self.rows.push(values.into_iter().collect());
        self
    }

    fn statement(&self, dialect: crate::error::Dialect) -> (String, Vec<Bind>) {
        let mut sql = format!("INSERT INTO {}", quoting::quote_table_name(&self.table));
        if !self.columns.is_empty() {
            let cols: Vec<String> = self
                .columns
                .iter()
                .map(|c| quoting::quote_column_name(c))
                .collect();
            let _ = write!(sql, " ({})", cols.join(", "));
        }
        let mut binds = Vec::new();
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|row| {
                let items: Vec<String> = row
                    .iter()
                    .map(|v| match v {
                        InsertValue::Literal(text) => text.clone(),
                        InsertValue::Bound(b) => {
                            binds.push(b.clone());
                            if dialect == crate::error::Dialect::Postgres {
                                format!("${}", binds.len())
                            } else {
                                "?".to_owned()
                            }
                        }
                    })
                    .collect();
                format!("({})", items.join(", "))
            })
            .collect();
        if let Some(select) = &self.select {
            let _ = write!(sql, " ({select})");
        } else if !rows.is_empty() {
            sql.push_str(" VALUES ");
            sql.push_str(&rows.join(", "));
        }
        (sql, binds)
    }

    /// The statement and the values bound to its placeholders, without running it.
    pub fn to_sql_with_binds(
        &self,
        dialect: crate::error::Dialect,
    ) -> Result<(String, Vec<crate::types::Value>)> {
        let (sql, binds) = self.statement(dialect);
        let values = binds
            .into_iter()
            .map(|b| match b {
                Bind::Unencodable(message) => Err(Error::Configuration(message)),
                Bind::Held(held) => Err(Error::Configuration(held.message().to_owned())),
                other => other.into_value().ok_or_else(|| {
                    Error::Configuration("a bound value cannot be encoded".to_owned())
                }),
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((sql, values))
    }

    /// Run it and answer the number of rows inserted.
    pub async fn run<E: Primary>(self, db: &E) -> Result<u64> {
        let (sql, binds) = self.statement(db.dialect());
        db.__execute(Statement::raw(sql, binds)).await
    }
}

/// `UPDATE t SET <text>` where the assignment is SQL text written as is (Rails
/// `UpdateManager#set(Arel.sql("foo = bar"))`); built by [`update`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawUpdate {
    table: String,
    assignments: Vec<String>,
    wheres: Vec<String>,
    orders: Vec<String>,
    limit: Option<u64>,
    key: Option<String>,
}

/// Start a raw `UPDATE` of `table`: `raw::update("users").set_sql("name = 'x'")`.
#[must_use]
pub fn update(table: &str) -> RawUpdate {
    RawUpdate {
        table: table.into(),
        assignments: Vec::new(),
        wheres: Vec::new(),
        orders: Vec::new(),
        limit: None,
        key: None,
    }
}

#[loco_orm_macros::terminals]
impl RawUpdate {
    /// An ordering written as SQL text (Rails `UpdateManager#order`); several are joined with `, `.
    #[must_use]
    pub fn order_sql(mut self, text: &str) -> Self {
        self.orders.push(text.to_owned());
        self
    }

    /// `LIMIT n` (Rails `UpdateManager#take`).
    #[must_use]
    pub const fn limit(mut self, n: u64) -> Self {
        self.limit = Some(n);
        self
    }

    /// The key column the update selects its rows by (Rails `UpdateManager#key`): with an order or a
    /// limit the statement is `UPDATE t SET .. WHERE key IN (SELECT key FROM t WHERE .. ORDER BY .. LIMIT n)`.
    #[must_use]
    pub fn key_sql(mut self, text: &str) -> Self {
        self.key = Some(text.to_owned());
        self
    }

    /// An assignment written as is; several are joined with `, `.
    #[must_use]
    pub fn set_sql(mut self, text: &str) -> Self {
        self.assignments.push(text.to_owned());
        self
    }

    /// A condition written as SQL text, `AND`ed with the others.
    #[must_use]
    pub fn where_sql(mut self, text: &str) -> Self {
        self.wheres.push(text.to_owned());
        self
    }

    /// [`to_sql`](Self::to_sql), refusing a statement with no table (Rails' `UpdateManager` that never had `table`
    /// called raises `UnsupportedVisitError` when it compiles).
    ///
    /// # Errors
    /// `Unsupported` when the table is blank.
    pub fn try_to_sql(&self, dialect: crate::error::Dialect) -> crate::error::Result<String> {
        if self.table.trim().is_empty() {
            return Err(crate::error::Error::Unsupported {
                feature: "UPDATE without a table",
                dialect,
            });
        }
        Ok(self.to_sql())
    }

    /// The statement, without running it.
    #[must_use]
    pub fn to_sql(&self) -> String {
        let mut sql = format!("UPDATE {}", quoting::quote_table_name(&self.table));
        if !self.assignments.is_empty() {
            sql.push_str(" SET ");
            sql.push_str(&self.assignments.join(", "));
        }
        let mut inner = String::new();
        if !self.wheres.is_empty() {
            inner.push_str(" WHERE ");
            inner.push_str(&self.wheres.join(" AND "));
        }
        let ordered = !self.orders.is_empty() || self.limit.is_some();
        if let (Some(key), true) = (&self.key, ordered) {
            let table = quoting::quote_table_name(&self.table);
            let _ = write!(sql, " WHERE {key} IN (SELECT {key} FROM {table}{inner}");
            if !self.orders.is_empty() {
                let _ = write!(sql, " ORDER BY {}", self.orders.join(", "));
            }
            if let Some(n) = self.limit {
                let _ = write!(sql, " LIMIT {n}");
            }
            sql.push(')');
        } else {
            sql.push_str(&inner);
            if !self.orders.is_empty() {
                let _ = write!(sql, " ORDER BY {}", self.orders.join(", "));
            }
            if let Some(n) = self.limit {
                let _ = write!(sql, " LIMIT {n}");
            }
        }
        sql
    }

    /// Run it and answer the number of rows changed.
    pub async fn run<E: Primary>(self, db: &E) -> Result<u64> {
        db.__execute(Statement::raw(self.to_sql(), Vec::new()))
            .await
    }
}

/// `DELETE FROM t [WHERE ..]` written from SQL text (Rails `DeleteManager`); built by [`delete_from`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawDelete {
    table: String,
    wheres: Vec<String>,
}

/// Start a raw `DELETE` from `table`.
#[must_use]
pub fn delete_from(table: &str) -> RawDelete {
    RawDelete {
        table: table.into(),
        wheres: Vec::new(),
    }
}

impl RawDelete {
    /// A condition written as SQL text, `AND`ed with the others.
    #[must_use]
    pub fn where_sql(mut self, text: &str) -> Self {
        self.wheres.push(text.to_owned());
        self
    }

    /// The statement, without running it.
    #[must_use]
    pub fn to_sql(&self) -> String {
        let mut sql = format!("DELETE FROM {}", quoting::quote_table_name(&self.table));
        if !self.wheres.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&self.wheres.join(" AND "));
        }
        sql
    }
}

/// A `SELECT` written from parts of SQL text with no model behind it (Rails `SelectManager` with a
/// `StringJoin` and no table: `SELECT FROM 'foo'`); built by [`select_text`].
#[derive(Clone, Debug, Default)]
pub struct RawSelect {
    projections: Vec<String>,
    from: Option<String>,
    joins: Vec<String>,
    wheres: Vec<String>,
    groups: Vec<String>,
    orders: Vec<String>,
    havings: Vec<String>,
    limit: Option<u64>,
    offset: Option<u64>,
    lock: bool,
    distinct: bool,
    distinct_on: Option<String>,
    comment: Option<String>,
}

/// Start a raw `SELECT`: `raw::select_text().joins_sql("'foo'")` is `SELECT FROM 'foo'`.
#[must_use]
pub fn select_text() -> RawSelect {
    RawSelect::default()
}

impl RawSelect {
    /// A projection written as is.
    #[must_use]
    pub fn project(mut self, text: &str) -> Self {
        self.projections.push(text.to_owned());
        self
    }

    /// The source after `FROM`, written as is.
    #[must_use]
    pub fn from_sql(mut self, text: &str) -> Self {
        self.from = Some(text.to_owned());
        self
    }

    /// A join written as SQL text (Rails `StringJoin`), after the source as given.
    #[must_use]
    pub fn joins_sql(mut self, text: &str) -> Self {
        self.joins.push(text.to_owned());
        self
    }

    /// A condition written as SQL text, `AND`ed with the others (Arel `where`).
    #[must_use]
    pub fn where_sql(mut self, text: &str) -> Self {
        self.wheres.push(text.to_owned());
        self
    }

    /// A grouping key written as SQL text.
    #[must_use]
    pub fn group_sql(mut self, text: &str) -> Self {
        self.groups.push(text.to_owned());
        self
    }

    /// An ordering term written as SQL text.
    #[must_use]
    pub fn order_sql(mut self, text: &str) -> Self {
        self.orders.push(text.to_owned());
        self
    }

    /// A `HAVING` condition written as SQL text, `AND`ed with the others.
    #[must_use]
    pub fn having_sql(mut self, text: &str) -> Self {
        self.havings.push(text.to_owned());
        self
    }

    /// Replace the projections (Arel `projections=`).
    #[must_use]
    pub fn set_projections<'a>(mut self, texts: impl IntoIterator<Item = &'a str>) -> Self {
        self.projections = texts.into_iter().map(str::to_owned).collect();
        self
    }

    /// `OFFSET n`.
    #[must_use]
    pub const fn offset(mut self, n: u64) -> Self {
        self.offset = Some(n);
        self
    }

    /// `FOR UPDATE` (written on PostgreSQL only, as SQLite has no row locks).
    #[must_use]
    pub const fn lock(mut self) -> Self {
        self.lock = true;
        self
    }

    /// `LIMIT n`.
    #[must_use]
    pub const fn limit(mut self, n: u64) -> Self {
        self.limit = Some(n);
        self
    }

    /// `SELECT DISTINCT`.
    #[must_use]
    pub const fn distinct(mut self) -> Self {
        self.distinct = true;
        self
    }

    /// `DISTINCT ON ( text )` (PostgreSQL; Arel `DistinctOn`), the text written as is.
    #[must_use]
    pub fn distinct_on_sql(mut self, text: &str) -> Self {
        self.distinct_on = Some(text.to_owned());
        self
    }

    /// `to_sql_for`, refusing what the dialect has no spelling for: `DISTINCT ON` is PostgreSQL's.
    ///
    /// # Errors
    /// `Unsupported` for `DISTINCT ON` on SQLite.
    pub fn try_to_sql_for(&self, dialect: crate::error::Dialect) -> crate::error::Result<String> {
        if self.distinct_on.is_some() && dialect == crate::error::Dialect::Sqlite {
            return Err(crate::error::Error::Unsupported {
                feature: "DISTINCT ON",
                dialect,
            });
        }
        Ok(self.to_sql_for(dialect))
    }

    /// A trailing `/* comment */` after the select keyword (Arel `comment`).
    #[must_use]
    pub fn comment(mut self, text: &str) -> Self {
        self.comment = Some(text.to_owned());
        self
    }

    /// The statement as SQLite writes it, without running it.
    #[must_use]
    pub fn to_sql(&self) -> String {
        self.to_sql_for(crate::error::Dialect::Sqlite)
    }

    /// The statement on `dialect`, without running it: an `OFFSET` with no `LIMIT` is `LIMIT -1 OFFSET n` on SQLite;
    /// `FOR UPDATE` is written on PostgreSQL only.
    #[must_use]
    pub(crate) fn to_sql_for(&self, dialect: crate::error::Dialect) -> String {
        let mut sql = "SELECT".to_owned();
        self.push_select_from(&mut sql);
        if !self.wheres.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&self.wheres.join(" AND "));
        }
        if !self.groups.is_empty() {
            sql.push_str(" GROUP BY ");
            sql.push_str(&self.groups.join(", "));
        }
        if !self.havings.is_empty() {
            sql.push_str(" HAVING ");
            sql.push_str(&self.havings.join(" AND "));
        }
        if !self.orders.is_empty() {
            sql.push_str(" ORDER BY ");
            sql.push_str(&self.orders.join(", "));
        }
        self.push_limit_lock(&mut sql, dialect);
        sql
    }

    /// The `/* comment */`, `DISTINCT`, projections and `FROM` of [`Self::to_sql_for`].
    fn push_select_from(&self, sql: &mut String) {
        if let Some(comment) = &self.comment {
            let comment = crate::render::select::comment_text(comment);
            let _ = write!(sql, " /* {comment} */");
        }
        if let Some(on) = &self.distinct_on {
            let _ = write!(sql, " DISTINCT ON ( {on} )");
        } else if self.distinct {
            sql.push_str(" DISTINCT");
        }
        if !self.projections.is_empty() {
            sql.push(' ');
            sql.push_str(&self.projections.join(", "));
        }
        let mut sources: Vec<&str> = Vec::new();
        if let Some(from) = &self.from {
            sources.push(from);
        }
        sources.extend(self.joins.iter().map(String::as_str));
        if !sources.is_empty() {
            sql.push_str(" FROM ");
            sql.push_str(&sources.join(" "));
        }
    }

    /// The `LIMIT`, `OFFSET` and `FOR UPDATE` of [`Self::to_sql_for`].
    fn push_limit_lock(&self, sql: &mut String, dialect: crate::error::Dialect) {
        if let Some(n) = self.limit {
            let _ = write!(sql, " LIMIT {n}");
        } else if self.offset.is_some() && dialect == crate::error::Dialect::Sqlite {
            sql.push_str(" LIMIT -1");
        }
        if let Some(n) = self.offset {
            let _ = write!(sql, " OFFSET {n}");
        }
        if self.lock && dialect == crate::error::Dialect::Postgres {
            sql.push_str(" FOR UPDATE");
        }
    }
}

/// A run of SQL fragments joined by spaces (Arel's `Nodes::Fragments`, what `Arel.sql("a") + Arel.sql("b")` builds):
/// compared by what it renders.
#[derive(Clone, Debug, PartialEq)]
pub struct Fragments {
    parts: Vec<RawCond>,
}

impl Fragments {
    /// The fragments in order.
    #[must_use]
    pub fn new(parts: impl IntoIterator<Item = RawCond>) -> Self {
        Self {
            parts: parts.into_iter().collect(),
        }
    }

    /// The text of each fragment (Arel `Fragments#values`).
    #[must_use]
    pub fn values(&self) -> Vec<&str> {
        self.parts.iter().map(RawCond::text).collect()
    }

    /// The fragments joined with a space.
    #[must_use]
    pub fn to_sql(&self) -> String {
        self.values().join(" ")
    }
}

impl std::ops::Add<Self> for RawCond {
    type Output = Fragments;
    fn add(self, rhs: Self) -> Fragments {
        Fragments {
            parts: vec![self, rhs],
        }
    }
}

impl std::ops::Add<RawCond> for Fragments {
    type Output = Self;
    fn add(mut self, rhs: RawCond) -> Self {
        self.parts.push(rhs);
        self
    }
}

impl RawCond {
    /// The SQL text as written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// A raw SQL fragment usable as a condition (Rails `where("a = ?", v)`); built by [`condition`].
/// Each `?` outside a quoted string takes the next bound value.
#[derive(Clone, PartialEq)]
pub struct RawCond {
    text: String,
    /// What each positional `?` takes, in order: one value, or a list (`IN (?)`).
    pieces: Vec<Piece>,
    /// `Arel.sql(text, retryable: true)`: a read carrying it may be retried after a connection error.
    retryable: bool,
    /// Values for `:name` markers (Rails `where("a > :min", min: 1)`).
    named: Vec<(String, Piece)>,
}

impl fmt::Debug for RawCond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (text, binds) = self.clone().expand(", ");
        f.debug_tuple("RawCond")
            .field(&Unsent(&text, &binds))
            .finish()
    }
}

#[derive(Clone, PartialEq)]
enum Piece {
    One(Bind),
    List(Vec<Bind>),
    /// SQL written as it is (a relation's `to_sql`, an `Arel.sql`).
    Sql(String),
    /// A list whose items are values or bound fragments of their own (Rails
    /// `Arel.sql("?", [1, 2, Arel.sql("?", 3)])`), each fragment already expanded.
    Items(Vec<(String, Vec<Bind>)>),
}

/// One piece of [`RawCond::expand`] written in place: `?` for each value, `NULL` for an empty list.
fn put_piece(out: &mut String, binds: &mut Vec<Bind>, piece: Piece, list_sep: &str) {
    match piece {
        Piece::One(bind) => {
            out.push('?');
            binds.push(bind);
        }
        Piece::List(list) if list.is_empty() => out.push_str("NULL"),
        Piece::Items(items) if items.is_empty() => out.push_str("NULL"),
        Piece::Sql(sql) => out.push_str(&sql),
        Piece::Items(items) => {
            for (n, (text, item_binds)) in items.into_iter().enumerate() {
                if n > 0 {
                    out.push_str(list_sep);
                }
                out.push_str(&text);
                binds.extend(item_binds);
            }
        }
        Piece::List(list) => {
            for (n, bind) in list.into_iter().enumerate() {
                if n > 0 {
                    out.push_str(list_sep);
                }
                out.push('?');
                binds.push(bind);
            }
        }
    }
}

/// The `:name` at `chars[i]` of [`RawCond::expand`]: its value written in place, else the name
/// as written; the index after the name.
fn put_named(
    chars: &[char],
    i: usize,
    named: &[(String, Piece)],
    out: &mut String,
    binds: &mut Vec<Bind>,
    list_sep: &str,
) -> usize {
    let start = i + 1;
    let mut end = start;
    while chars
        .get(end)
        .is_some_and(|n| n.is_ascii_alphanumeric() || *n == '_')
    {
        end += 1;
    }
    let name: String = chars[start..end].iter().collect();
    if let Some((_, piece)) = named.iter().find(|(n, _)| *n == name) {
        put_piece(out, binds, piece.clone(), list_sep);
    } else {
        out.push(':');
        out.push_str(&name);
    }
    end
}

/// The values [`RawCond::expand`] had no `?` for, kept in order.
fn keep_leftover(binds: &mut Vec<Bind>, positional: std::vec::IntoIter<Piece>) {
    for piece in positional {
        match piece {
            Piece::One(bind) => binds.push(bind),
            Piece::List(list) => binds.extend(list),
            Piece::Sql(_) => binds.push(Bind::Null(crate::types::LogicalType::Text)),
            Piece::Items(items) => binds.extend(items.into_iter().flat_map(|(_, b)| b)),
        }
    }
}

/// One value of [`RawCond::bound`] as a literal in the dialect's quoting (a list joined with `,`,
/// an empty one `NULL`).
fn quote_piece(piece: &Piece, dialect: crate::error::Dialect) -> crate::error::Result<String> {
    match piece {
        Piece::One(bind) => {
            crate::render::sanitize_fragment("?", std::slice::from_ref(bind), dialect)
        }
        Piece::Sql(sql) => Ok(sql.clone()),
        Piece::List(list) if list.is_empty() => Ok("NULL".into()),
        Piece::Items(items) if items.is_empty() => Ok("NULL".into()),
        Piece::Items(items) => items
            .iter()
            .map(|(text, b)| crate::render::sanitize_fragment(text, b, dialect))
            .collect::<crate::error::Result<Vec<_>>>()
            .map(|v| v.join(",")),
        Piece::List(list) => list
            .iter()
            .map(|b| crate::render::sanitize_fragment("?", std::slice::from_ref(b), dialect))
            .collect::<crate::error::Result<Vec<_>>>()
            .map(|v| v.join(",")),
    }
}

/// [`RawCond::bound`] by position: every `?` of `text` takes the next of `pieces`, whose count
/// must match.
fn bound_positional(
    text: &str,
    pieces: &[Piece],
    dialect: crate::error::Dialect,
) -> crate::error::Result<String> {
    let mut out = String::with_capacity(text.len());
    let wanted = text.matches('?').count();
    if wanted != pieces.len() {
        return Err(crate::error::Error::Configuration(format!(
            "wrong number of bind variables ({} for {wanted}) in: {text}",
            pieces.len()
        )));
    }
    let mut pieces = pieces.iter();
    for c in text.chars() {
        // The count was checked: every `?` has its value.
        match (c, c == '?' && pieces.len() > 0) {
            ('?', true) => {
                if let Some(piece) = pieces.next() {
                    out.push_str(&quote_piece(piece, dialect)?);
                }
            }
            (c, _) => out.push(c),
        }
    }
    Ok(out)
}

/// The `:name` at `chars[i]` of [`RawCond::bound`]: its value as a literal, or the "missing
/// value" error; the index after the name.
fn bound_named(
    chars: &[char],
    i: usize,
    named: &[(String, Piece)],
    text: &str,
    dialect: crate::error::Dialect,
    out: &mut String,
) -> crate::error::Result<usize> {
    let start = i + 1;
    let mut end = start;
    while chars
        .get(end)
        .is_some_and(|n| n.is_ascii_alphanumeric() || *n == '_')
    {
        end += 1;
    }
    let name: String = chars[start..end].iter().collect();
    let piece = named
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| p)
        .ok_or_else(|| {
            crate::error::Error::Configuration(format!("missing value for :{name} in {text}"))
        })?;
    out.push_str(&quote_piece(piece, dialect)?);
    Ok(end)
}

/// One item of [`RawCond::bind_items`]: a value, or a raw condition with its own binds.
#[derive(Clone)]
pub struct ListItem(String, Vec<Bind>);

impl fmt::Debug for ListItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ListItem")
            .field(&Unsent(&self.0, &self.1))
            .finish()
    }
}

impl<T: SqlType> From<T> for ListItem {
    fn from(value: T) -> Self {
        // A nested array is one placeholder, as Rails writes it (`id IN (?, ?)` for `[1, [2, 3]]`): bound as
        // its PostgreSQL text form, so no array type is needed to write the statement on either database.
        let bind = match value.to_bind() {
            Bind::Array(element, items) => crate::render::sql::array_literal(&items)
                .map_or_else(|_| Bind::Array(element, items), Bind::Text),
            other => other,
        };
        Self("?".into(), vec![bind])
    }
}

impl From<RawCond> for ListItem {
    fn from(fragment: RawCond) -> Self {
        let (text, binds) = fragment.expand(", ");
        Self(text, binds)
    }
}

/// Start a raw condition: `Post::filter(raw::condition("views > ?").bind(10_i64))`.
#[must_use]
pub fn condition(text: &str) -> RawCond {
    RawCond {
        text: text.into(),
        pieces: Vec::new(),
        named: Vec::new(),
        retryable: false,
    }
}

impl RawCond {
    /// Rails `Arel.sql(text, retryable: true)`: a read with this condition may be retried after a connection error (a raw
    /// fragment is not, by default).
    #[must_use]
    pub const fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    /// Bind the next `?`.
    #[allow(clippy::needless_pass_by_value)]
    #[must_use]
    pub fn bind<T: SqlType>(mut self, value: T) -> Self {
        self.pieces.push(Piece::One(value.to_bind()));
        self
    }

    /// Bind the next `?` to NULL (Rails `where("a = ?", nil)`, written `NULL`).
    #[must_use]
    pub fn bind_null(mut self) -> Self {
        // As text: a parameter needs a type, and nothing here says which.
        self.pieces.push(Piece::Sql("NULL".to_owned()));
        self
    }

    /// Bind the next `?` to a list: it becomes `?, ?, ?` (Rails `where("id IN (?)", [1, 2, 3])`,
    /// written `1, 2, 3` in a condition and `1,2,3` by `sanitized`); an empty list is `NULL`.
    #[must_use]
    pub fn bind_list<T: SqlType>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.pieces.push(Piece::List(
            values.into_iter().map(|v| v.to_bind()).collect(),
        ));
        self
    }

    /// Bind the next `?` to a list whose items are values or raw conditions with binds of their
    /// own (Rails `Arel.sql("?", [1, 2, Arel.sql("?", 3)])`, written `?, ?, ?`): each value is a
    /// `?`, each condition its text, and the binds follow in order. An empty list is `NULL`.
    #[must_use]
    pub fn bind_items<I: Into<ListItem>>(mut self, items: impl IntoIterator<Item = I>) -> Self {
        self.pieces.push(Piece::Items(
            items
                .into_iter()
                .map(|item| {
                    let ListItem(text, binds) = item.into();
                    (text, binds)
                })
                .collect(),
        ));
        self
    }

    /// Fill the next `?` with SQL written as it is, not quoted: Rails passing a relation
    /// (`sanitize_sql_array(["id in (?)", posts])` writes `posts.to_sql`) or an `Arel.sql` as a
    /// value. Give a typed query as `query.to_sql_inline(dialect)?`.
    #[must_use]
    pub fn bind_sql(mut self, sql: impl Into<String>) -> Self {
        self.pieces.push(Piece::Sql(sql.into()));
        self
    }

    /// [`bind_sql`](Self::bind_sql) for the marker `:name`.
    #[must_use]
    pub fn bind_named_sql(mut self, name: &str, sql: impl Into<String>) -> Self {
        self.named.push((name.to_owned(), Piece::Sql(sql.into())));
        self
    }

    /// Bind the marker `:name` (Rails `where("qty > :min", min: 1)`); a `::` cast is left alone and
    /// a name used twice takes the value twice.
    #[allow(clippy::needless_pass_by_value)]
    #[must_use]
    pub fn bind_named<T: SqlType>(mut self, name: &str, value: T) -> Self {
        self.named
            .push((name.to_owned(), Piece::One(value.to_bind())));
        self
    }

    /// Bind the marker `:name` to NULL.
    #[must_use]
    pub fn bind_named_null(mut self, name: &str) -> Self {
        self.named
            .push((name.to_owned(), Piece::Sql("NULL".to_owned())));
        self
    }

    /// Bind the marker `:name` to a list (`:ids` in `id IN (:ids)`); an empty list is `NULL`.
    #[must_use]
    pub fn bind_named_list<T: SqlType>(
        mut self,
        name: &str,
        values: impl IntoIterator<Item = T>,
    ) -> Self {
        self.named.push((
            name.to_owned(),
            Piece::List(values.into_iter().map(|v| v.to_bind()).collect()),
        ));
        self
    }

    /// The text with every `:name` written as `?` and every list expanded, and the binds in
    /// the order the `?` appear.
    fn expand(self, list_sep: &str) -> (String, Vec<Bind>) {
        let Self {
            text,
            pieces,
            named,
            ..
        } = self;
        let mut out = String::with_capacity(text.len());
        let mut binds = Vec::new();
        let mut positional = pieces.into_iter();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        let mut quote: Option<char> = None;
        let put = |out: &mut String, binds: &mut Vec<Bind>, piece: Piece| {
            put_piece(out, binds, piece, list_sep);
        };
        while i < chars.len() {
            let c = chars[i];
            if let Some(q) = quote {
                out.push(c);
                if c == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            match c {
                '\'' | '"' => {
                    quote = Some(c);
                    out.push(c);
                }
                '?' => match positional.next() {
                    Some(piece) => put(&mut out, &mut binds, piece),
                    // too few binds: leave the `?`; the renderer reports it
                    None => out.push('?'),
                },
                ':' if chars.get(i + 1) == Some(&':') => {
                    out.push_str("::");
                    i += 1;
                }
                ':' if chars
                    .get(i + 1)
                    .is_some_and(|n| n.is_ascii_alphabetic() || *n == '_') =>
                {
                    i = put_named(&chars, i, &named, &mut out, &mut binds, list_sep);
                    continue;
                }
                _ => out.push(c),
            }
            i += 1;
        }
        // Values left over (Rails' `where("id=?", 2, 3, 4)`): kept, so the renderer reports
        // "too many binds" (Rails' `PreparedStatementInvalid`) instead of dropping them.
        keep_leftover(&mut binds, positional);
        (out, binds)
    }

    /// Rails `sanitize_sql_array`: the text with every value written in place as a literal, in
    /// the dialect's quoting, no parentheses. For logs, tests and `order` fragments; never to run.
    ///
    /// As Rails picks the form: with named values, [`bound`](Self::bound) by name; else a text
    /// with a `?`, [`bound`](Self::bound) by position; else a blank text as it is; else Ruby's
    /// `statement % values`, each `%s` taking the next value's text with its quotes escaped and
    /// no quotes around it (`"name='%s'"`).
    ///
    /// # Errors
    /// `Error::Configuration` (Rails' `PreparedStatementInvalid`) for a value count that does not
    /// match the text, or a `:name` with no value.
    pub fn sanitized(self, dialect: crate::error::Dialect) -> crate::error::Result<String> {
        if self.named.is_empty() && !self.text.contains('?') {
            if self.text.trim().is_empty() {
                return Ok(self.text);
            }
            if !self.pieces.is_empty() {
                return self.interpolated(dialect);
            }
        }
        self.bound(dialect)
    }

    /// Rails `replace_bind_variables` / `replace_named_bind_variables`, what a condition with
    /// values goes through: by name when any named value is given, else by position.
    ///
    /// By position every `?` takes the next value, and the count must match: else
    /// "wrong number of bind variables (given for wanted) in: text". By name every `:name`
    /// takes its value, a `::cast` stays, `\:name` is the literal `:name`, and a `:name` with no
    /// value is "missing value for :name in text". A list is its values joined with `,` (an
    /// empty one `NULL`). Values are written as literals in the dialect's quoting.
    ///
    /// # Errors
    /// `Error::Configuration` (Rails' `PreparedStatementInvalid`) as above.
    pub fn bound(self, dialect: crate::error::Dialect) -> crate::error::Result<String> {
        let text = &self.text;
        if self.named.is_empty() {
            return bound_positional(text, &self.pieces, dialect);
        }
        let mut out = String::with_capacity(text.len());
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let starts_name = |at: usize| {
                chars.get(at) == Some(&':')
                    && chars.get(at + 1).is_some_and(char::is_ascii_alphabetic)
            };
            if (c == ':' || c == '\\') && starts_name(i + 1) {
                // `::cast` stays as written; `\:name` is the literal `:name`.
                if c == ':' {
                    out.push(':');
                }
                out.push(':');
                i += 2;
                while let Some(n) = chars
                    .get(i)
                    .filter(|n| n.is_ascii_alphanumeric() || **n == '_')
                {
                    out.push(*n);
                    i += 1;
                }
                continue;
            }
            if starts_name(i) {
                i = bound_named(&chars, i, &self.named, text, dialect, &mut out)?;
                continue;
            }
            out.push(c);
            i += 1;
        }
        Ok(out)
    }

    /// Rails `Arel::Nodes::BoundSqlLiteral.new(text, positional, named)`: the checks that node makes when it is built,
    /// with its messages (the text is `inspect`ed): positional and named values cannot be mixed, a positional
    /// count must match the `?`s, and every `:name` needs a value (excess named values are ignored).
    ///
    /// # Errors
    /// `Error::Configuration` (Rails' `Arel::BindError`) as above.
    pub fn literal(self) -> crate::error::Result<Self> {
        let text = &self.text;
        let bind_error = |message: String| {
            Err(crate::error::Error::Configuration(format!(
                "{message} in: {text:?}"
            )))
        };
        if !self.pieces.is_empty() && !self.named.is_empty() {
            return bind_error("cannot mix positional and named binds".to_owned());
        }
        if self.pieces.is_empty() {
            let chars: Vec<char> = text.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                let name_at = |at: usize| {
                    chars.get(at) == Some(&':')
                        && chars.get(at + 1).is_some_and(char::is_ascii_alphabetic)
                };
                if (c == ':' || c == '\\') && name_at(i + 1) {
                    // `::cast` and `\:name` are not placeholders.
                    i += 2;
                    continue;
                }
                if name_at(i) {
                    let start = i + 1;
                    let mut end = start;
                    while chars
                        .get(end)
                        .is_some_and(|n| n.is_ascii_alphanumeric() || *n == '_')
                    {
                        end += 1;
                    }
                    let name: String = chars[start..end].iter().collect();
                    if !self.named.iter().any(|(n, _)| *n == name) {
                        return bind_error(format!("missing value for :{name}"));
                    }
                    i = end;
                    continue;
                }
                i += 1;
            }
        } else {
            let wanted = text.matches('?').count();
            if wanted != self.pieces.len() {
                return bind_error(format!(
                    "wrong number of bind variables ({} for {wanted})",
                    self.pieces.len()
                ));
            }
        }
        Ok(self)
    }

    /// Ruby's `statement % values` with each value's text quote-escaped (Rails
    /// `connection.quote_string(value.to_s)`).
    fn interpolated(self, dialect: crate::error::Dialect) -> crate::error::Result<String> {
        let mut values = self.pieces.iter();
        let mut out = String::with_capacity(self.text.len());
        let mut chars = self.text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' && chars.peek() == Some(&'s') {
                chars.next();
                let piece = values.next().ok_or_else(|| {
                    crate::error::Error::Configuration(format!(
                        "too few arguments for `{}`",
                        self.text
                    ))
                })?;
                let bind = match piece {
                    Piece::One(bind) => bind,
                    Piece::Sql(sql) => {
                        out.push_str(sql);
                        continue;
                    }
                    Piece::List(_) | Piece::Items(_) => {
                        return Err(crate::error::Error::Configuration(
                            "`%s` takes one value, not a list".into(),
                        ));
                    }
                };
                let literal =
                    crate::render::sanitize_fragment("?", std::slice::from_ref(bind), dialect)?;
                // The quoted text without its quotes: `quote_string`, which only escapes.
                let inner = literal
                    .strip_prefix('\'')
                    .and_then(|l| l.strip_suffix('\''))
                    .map_or_else(|| literal.clone(), str::to_owned);
                out.push_str(&inner);
            } else {
                out.push(c);
            }
        }
        Ok(out)
    }

    /// The text with its values as a select-list or `ORDER BY` expression of Rust type `T` (Rails
    /// `Arel.sql("REPLACE(title, ?, ?)", "misc", "zzzz")` in `order`, `pluck` or `select`). A read that carries it is
    /// not retryable unless [`retryable`](Self::retryable) was called.
    #[must_use]
    pub fn expr<T: SqlType>(self) -> crate::expr::Expr<(), T, crate::types::Nullable> {
        crate::expr::Expr::from_node(self.into_node())
    }

    pub(crate) fn into_node(self) -> crate::ast::Node {
        // Rails `where("")` (and `where([])`, `where({})`, `where(nil)`): a blank condition adds
        // nothing.
        if self.text.trim().is_empty() && self.pieces.is_empty() && self.named.is_empty() {
            return crate::ast::Node::Const(true);
        }
        let retryable = self.retryable;
        let (text, binds) = self.expand(", ");
        crate::ast::Node::Fragment {
            text,
            binds,
            retryable,
        }
    }

    /// The condition as a [`Cond`](crate::expr::Cond) of scope `S`, to combine with `&` / `|`.
    #[must_use]
    pub fn cond<S>(self) -> crate::expr::Cond<S> {
        crate::expr::Cond::from_node(self.into_node())
    }
}

#[cfg(test)]
mod portable_tests {
    use super::portable_sql;
    use crate::error::Dialect;

    #[test]
    fn sqlite_is_unchanged() {
        let t = "SELECT ? , '?' FROM t WHERE a = ?";
        assert_eq!(portable_sql(t, Dialect::Sqlite), t);
    }

    #[test]
    fn postgres_numbers_placeholders_outside_literals() {
        assert_eq!(
            portable_sql(
                "INSERT INTO t (a, b, c) VALUES (?, 'x?y', ?) -- ok? \n RETURNING \"q?\", ?",
                Dialect::Postgres
            ),
            "INSERT INTO t (a, b, c) VALUES ($1, 'x?y', $2) -- ok? \n RETURNING \"q?\", $3"
        );
    }

    #[test]
    fn double_question_mark_is_literal() {
        assert_eq!(
            portable_sql("SELECT j ?? 'k' FROM t WHERE a = ?", Dialect::Postgres),
            "SELECT j ? 'k' FROM t WHERE a = $1"
        );
    }
}

/// Rails `extract_table_ref_from_insert_sql`: the table an `INSERT INTO <table> ..` writes to, a quoted name
/// (`"table-with-hyphen"`) read whole and unquoted. `None` when the text is no insert.
#[must_use]
pub fn extract_table_ref_from_insert_sql(sql: &str) -> Option<String> {
    let rest = sql.trim_start();
    let rest = rest.get(..6).filter(|w| w.eq_ignore_ascii_case("insert"))?;
    let _ = rest;
    let after_insert = sql.trim_start()[6..].trim_start();
    let after_into = after_insert
        .get(..4)
        .filter(|w| w.eq_ignore_ascii_case("into"))
        .map(|_| after_insert[4..].trim_start())?;
    if let Some(quoted) = after_into.strip_prefix('"') {
        let mut name = String::new();
        let mut chars = quoted.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    name.push('"');
                    continue;
                }
                return Some(name);
            }
            name.push(c);
        }
        return None;
    }
    let end = after_into
        .find(|c: char| c.is_whitespace() || c == '(')
        .unwrap_or(after_into.len());
    (end > 0).then(|| after_into[..end].to_owned())
}

/// Rails `Arel::Nodes::Union` / `UnionAll` over SQL texts: `( left UNION right UNION topright )`. A union of unions of
/// the same kind is one list, not nested parentheses (`visit_Arel_Nodes_Union` squashes them); built by [`compound`].
#[derive(Clone, Debug)]
pub struct RawCompound {
    op: &'static str,
    parts: Vec<Self>,
    text: Option<String>,
}

/// A statement written as text, to be joined with `union` / `union_all`.
#[must_use]
pub fn compound(text: &str) -> RawCompound {
    RawCompound {
        op: "",
        parts: Vec::new(),
        text: Some(text.to_owned()),
    }
}

impl RawCompound {
    fn join(self, other: Self, op: &'static str) -> Self {
        let mut parts = Vec::new();
        for side in [self, other] {
            if side.op == op {
                parts.extend(side.parts);
            } else {
                parts.push(side);
            }
        }
        Self {
            op,
            parts,
            text: None,
        }
    }

    /// `self UNION other`.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        self.join(other, "UNION")
    }

    /// `self UNION ALL other`.
    #[must_use]
    pub fn union_all(self, other: Self) -> Self {
        self.join(other, "UNION ALL")
    }

    fn body(&self) -> String {
        match &self.text {
            Some(text) => text.clone(),
            None => self
                .parts
                .iter()
                .map(|p| {
                    if p.text.is_some() {
                        p.body()
                    } else {
                        format!("( {} )", p.body())
                    }
                })
                .collect::<Vec<_>>()
                .join(&format!(" {} ", self.op)),
        }
    }

    /// The SQL text: a set operation is enclosed in parentheses.
    #[must_use]
    pub fn to_sql(&self) -> String {
        match &self.text {
            Some(text) => text.clone(),
            None => format!("( {} )", self.body()),
        }
    }
}
