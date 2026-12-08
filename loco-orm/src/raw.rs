//! Raw SQL (SPEC §4.12): the escape hatch for statements the typed API does not
//! cover. The text is sent as written, with the dialect's own placeholders (`?` on
//! SQLite, `$1` on PostgreSQL); values are always binds.
//!
//! Like the typed API, a raw statement is built first and ends in a terminal that
//! takes the executor: `run` for a statement, `all` / `first` / `one` for rows.
// TODO(spec §4.12): raw fragments inside typed conditions, `#[derive(Row)]`, `stream`.
// Schema statements belong in a migration (`loco_orm::migrate`, SPEC §10); `execute` is for the rest.

use std::marker::PhantomData;

use crate::ast::Statement;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::exec::{Executor, Primary};
use crate::model::Model;
use crate::types::{decode_nullable, decode_required, Bind, SqlType};

/// A raw statement that returns no rows; built by [`execute`].
#[derive(Clone, Debug)]
pub struct RawExecute {
    sql: String,
    binds: Vec<Bind>,
}

/// Start a raw statement that returns no rows: `raw::execute(text).bind(v).run(db)`.
#[must_use]
pub fn execute(text: &str) -> RawExecute {
    RawExecute {
        sql: text.into(),
        binds: Vec::new(),
    }
}

impl RawExecute {
    /// Bind the next placeholder.
    #[allow(clippy::needless_pass_by_value)]
    pub fn bind<T: SqlType>(mut self, value: T) -> Self {
        self.binds.push(value.to_bind());
        self
    }

    /// Bind NULL of the type of `T` to the next placeholder.
    #[must_use]
    pub fn bind_null<T: SqlType>(mut self) -> Self {
        self.binds.push(Bind::Null(T::LOGICAL));
        self
    }

    /// Run the statement and return the number of affected rows. A statement that
    /// may write needs the primary: this does not compile on a `Replica`.
    pub async fn run<E: Primary>(self, db: &E) -> Result<u64> {
        db.__execute(Statement {
            reports: Vec::new(),
            skip_cache: false,
            asynchronous: false,
            internal: false,
            sql: self.sql.into(),
            binds: self.binds,
        })
        .await
    }
}

/// What [`query`] can read a row into: a model (its columns, in declaration order)
/// or a tuple of column values, by position.
#[doc(hidden)]
pub trait FromRow: Sized {
    /// Named in `Error::NotFound` and `Error::MultipleRows`.
    const NAME: &'static str;
    #[doc(hidden)]
    fn __from_raw(row: &Row) -> Result<Self>;
}

impl<M: Model> FromRow for M {
    const NAME: &'static str = M::NAME;
    fn __from_raw(row: &Row) -> Result<Self> {
        M::__found(row, 0)
    }
}

/// A model followed by extra columns (Rails' virtual attributes, D198): `SELECT firms.*,
/// AVG(accounts.credit_limit) AS avg` read as the model's columns, then the extra values by
/// position. `raw::query::<WithValues<Firm, (f64,)>>(text)`.
#[derive(Clone, Debug, PartialEq)]
pub struct WithValues<M, V> {
    /// The row's model columns, which must come first, in the model's declaration order.
    pub model: M,
    /// The columns after them, as a tuple of 1 to 4 values (`T`, or `Option<T>` for NULL).
    pub values: V,
}

macro_rules! with_values_from_row {
    ($($t:ident $i:tt),+) => {
        impl<M: Model, $($t: RawValue),+> FromRow for WithValues<M, ($($t,)+)> {
            const NAME: &'static str = M::NAME;
            fn __from_raw(row: &Row) -> Result<Self> {
                let start = M::COLUMNS.len();
                Ok(Self {
                    model: M::__found(row, 0)?,
                    values: ($($t::__read(row, start + $i)?,)+),
                })
            }
        }
    };
}

with_values_from_row!(A 0);
with_values_from_row!(A 0, B 1);
with_values_from_row!(A 0, B 1, C 2);
with_values_from_row!(A 0, B 1, C 2, D 3);

/// One value of a raw row: `T` for a column that is never NULL, `Option<T>` otherwise.
#[doc(hidden)]
pub trait RawValue: Sized {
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

/// How a decode error names a position of a raw row.
const POSITIONS: [&str; 8] = ["#0", "#1", "#2", "#3", "#4", "#5", "#6", "#7"];

macro_rules! tuple_from_row {
    ($($t:ident $i:tt),+) => {
        impl<$($t: RawValue),+> FromRow for ($($t,)+) {
            const NAME: &'static str = "row";
            fn __from_raw(row: &Row) -> Result<Self> {
                Ok(($($t::__read(row, $i)?,)+))
            }
        }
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
    _row: PhantomData<fn() -> T>,
}

/// Start a raw statement whose rows are read, by position, into `T`: a model or a
/// tuple of column values (`(i64,)` for a single column).
/// `raw::query::<(String, i64)>(text).bind(v).all(db)`.
#[must_use]
pub fn query<T: FromRow>(text: &str) -> RawQuery<T> {
    RawQuery {
        sql: text.into(),
        binds: Vec::new(),
        _row: PhantomData,
    }
}

impl<T: FromRow> RawQuery<T> {
    /// Bind the next placeholder.
    #[allow(clippy::needless_pass_by_value)]
    pub fn bind<V: SqlType>(mut self, value: V) -> Self {
        self.binds.push(value.to_bind());
        self
    }

    /// Bind NULL of the type of `V` to the next placeholder.
    #[must_use]
    pub fn bind_null<V: SqlType>(mut self) -> Self {
        self.binds.push(Bind::Null(V::LOGICAL));
        self
    }

    /// Every row the statement returns.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<T>> {
        let rows = db
            .__fetch(Statement {
                reports: Vec::new(),
                skip_cache: false,
                asynchronous: false,
                internal: false,
                sql: self.sql.into(),
                binds: self.binds,
            })
            .await?;
        rows.iter().map(T::__from_raw).collect()
    }

    /// The names of the result's columns, in order (Rails' `select_all(..).columns`). A statement
    /// that returns no row has no row to read them from: the list is empty.
    pub async fn columns<E: Executor>(self, db: &E) -> Result<Vec<String>> {
        let rows = db
            .__fetch(Statement {
                reports: Vec::new(),
                skip_cache: false,
                asynchronous: false,
                internal: false,
                sql: self.sql.into(),
                binds: self.binds,
            })
            .await?;
        Ok(rows.first().map(crate::driver::Row::column_names).unwrap_or_default())
    }

    /// The first row the statement returns. The text is sent as written: no `LIMIT`
    /// is added.
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<T>> {
        Ok(self.all(db).await?.into_iter().next())
    }

    /// Exactly one row: `Error::NotFound` for none, `Error::MultipleRows` for more.
    pub async fn one<E: Executor>(self, db: &E) -> Result<T> {
        let mut rows = self.all(db).await?;
        match rows.len() {
            1 => rows.pop().ok_or(Error::NotFound { model: T::NAME }),
            0 => Err(Error::NotFound { model: T::NAME }),
            _ => Err(Error::MultipleRows { model: T::NAME }),
        }
    }
}
