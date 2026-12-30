//! The SQL buffer and the bind sink of loco-orm's own writer.
//!

use std::fmt::Write as _;
use std::marker::PhantomData;

use super::dialect::{with_digits, SqlDialect};
use crate::ast::{SqlText, Statement};
use crate::error::{Dialect, Error, Result};
use crate::types::{Bind, Element, LogicalType};

/// Where a writer puts SQL text and binds. One generic walker serves a full render
/// ([`SqlBuf`]) and the binds-only cache-hit path ([`BindsOnly`]).
pub trait Sink {
    const WRITES_SQL: bool;
    const DIALECT: Dialect;
    /// Keywords and punctuation, verbatim.
    fn push(&mut self, s: &str);
    fn push_char(&mut self, c: char);
    /// A placeholder (plus `CAST(.. AS t[])` for an array) and the normalised bind.
    fn bind(&mut self, b: &Bind) -> Result<()>;
    /// Like [`Sink::bind`] for a value the caller just built: heap payloads move in
    /// instead of being cloned.
    fn bind_owned(&mut self, b: Bind) -> Result<()> {
        self.bind(&b)
    }
    /// A `LIMIT`/`OFFSET` value: a bind that must fit `i64` (it was `BigUnsigned`).
    fn bind_u64(&mut self, n: u64) -> Result<()> {
        self.bind(&Bind::I64(i64::try_from(n).map_err(|_| out_of_range(n))?))
    }
    /// Like [`Sink::bind_u64`], but an out-of-range value is reported at the end of the
    /// statement, where sea-query converted its values (after every expression error).
    /// Sinks that do not collect (the default) fail at once.
    fn bind_u64_deferred(&mut self, n: u64) -> Result<()> {
        self.bind_u64(n)
    }
    /// Write the values of an `IN` list as literals (a statement that would bind more
    /// variables than the driver accepts).
    fn inline_lists(&self) -> bool {
        false
    }
    /// Write every value from here on as a literal; answers the previous setting. A sink that
    /// cannot keeps `false`.
    fn set_literals(&mut self, _on: bool) -> bool {
        false
    }
    /// Write the integer operands of arithmetic as literals (a grouped statement).
    fn arith_inline(&self) -> bool {
        false
    }
    /// What the next binds do for the clauses that repeat an expression ([`Repeats`]); answers what they did.
    fn set_repeats(&mut self, _repeats: Repeats) -> Repeats {
        Repeats::default()
    }
    /// Set [`Sink::arith_inline`]; answers the previous value. A sink that cannot inline keeps `false`.
    fn set_arith_inline(&mut self, _on: bool) -> bool {
        false
    }
}

/// The binds of the expressions a `DISTINCT` or grouped select may repeat in `GROUP BY`, `HAVING` or `ORDER BY`.
/// PostgreSQL takes `coalesce(name, $1)` and `coalesce(name, $2)` for two expressions, so the repeated one
/// is written with the placeholder of the first.
#[derive(Default)]
pub struct Repeats {
    /// Where the binds written so far are kept.
    kept: Vec<usize>,
    /// Keep the binds that are written.
    keep: bool,
    /// Use a kept bind again for an equal value.
    again: bool,
}

impl Repeats {
    /// The clause that is written next keeps its binds, and uses those of the clauses before it.
    pub const fn next(mut self, keep: bool) -> Self {
        self.keep = keep;
        self.again = true;
        self
    }

    /// For the select list, which has nothing before it.
    pub const fn first() -> Self {
        Self {
            kept: Vec::new(),
            keep: true,
            again: false,
        }
    }

    /// Neither.
    pub const fn pause(mut self) -> Self {
        self.keep = false;
        self.again = false;
        self
    }
}

/// SQL text plus binds. `D` fixes the placeholder style at compile time.
pub struct SqlBuf<D: SqlDialect> {
    sql: String,
    binds: Vec<Bind>,
    /// The first out-of-range `LIMIT`/`OFFSET` ([`Sink::bind_u64_deferred`]).
    deferred: Option<Error>,
    /// `IN` lists are written as literals ([`Sink::inline_lists`]).
    inline: bool,
    /// Every value with an exact literal form is written as one ([`Sink::set_literals`]).
    literals: bool,
    /// Integer operands of arithmetic are written as literals ([`Sink::arith_inline`]).
    arith: bool,
    repeats: Repeats,
    _d: PhantomData<D>,
}

impl<D: SqlDialect> Default for SqlBuf<D> {
    fn default() -> Self {
        Self::with_capacity(0, 0)
    }
}

thread_local! {
    /// The last statement's text buffer, kept for the next render on this thread: a repeated shape
    /// writes into warm memory and only the shared copy the statement keeps is allocated.
    static SCRATCH: std::cell::Cell<String> = const { std::cell::Cell::new(String::new()) };
}

/// Largest buffer kept for reuse; a huge statement does not pin its memory.
const SCRATCH_KEEP: usize = 16 * 1024;

/// An empty buffer with room for `sql` bytes, reusing the kept scratch when there is one.
fn take_scratch(sql: usize) -> String {
    let mut buf = SCRATCH.take();
    buf.clear();
    buf.reserve(sql);
    buf
}

/// Keep `buf` for the next render.
fn give_scratch(buf: String) {
    if buf.capacity() <= SCRATCH_KEEP {
        SCRATCH.set(buf);
    }
}

impl<D: SqlDialect> SqlBuf<D> {
    /// `sql` bytes and `binds` entries reserved up front.
    pub fn with_capacity(sql: usize, binds: usize) -> Self {
        Self {
            sql: take_scratch(sql),
            binds: Vec::with_capacity(binds),
            deferred: None,
            inline: false,
            literals: false,
            arith: false,
            repeats: Repeats::default(),
            _d: PhantomData,
        }
    }

    /// The statement; `reports` and `skip_cache` are set by the caller.
    pub fn finish(self) -> Statement {
        Statement::new(
            {
                let text = SqlText::from(self.sql.as_str());
                give_scratch(self.sql);
                text
            },
            self.binds,
        )
    }

    /// A buffer that writes `IN` lists as literals.
    pub fn inlining() -> Self {
        Self {
            inline: true,
            ..Self::default()
        }
    }

    /// A buffer that writes every value as a literal: for a statement still past the driver's
    /// variable limit with its `IN` lists inlined (many composite keys, a long `OR` chain).
    pub fn all_literals() -> Self {
        Self {
            literals: true,
            ..Self::inlining()
        }
    }

    /// How many binds the statement has so far.
    pub const fn bind_count(&self) -> usize {
        self.binds.len()
    }

    /// The deferred error, if a `LIMIT`/`OFFSET` was out of range.
    pub const fn take_deferred(&mut self) -> Option<Error> {
        self.deferred.take()
    }

    /// Bytes of text and number of binds so far: the next buffer's capacity hint.
    pub const fn sizes(&self) -> (usize, usize) {
        (self.sql.len(), self.binds.len())
    }

    pub fn as_sql(&self) -> &str {
        &self.sql
    }
}

impl<D: SqlDialect> Sink for SqlBuf<D> {
    const WRITES_SQL: bool = true;
    const DIALECT: Dialect = D::DIALECT;
    fn arith_inline(&self) -> bool {
        self.arith
    }
    fn set_arith_inline(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.arith, on)
    }
    fn set_repeats(&mut self, repeats: Repeats) -> Repeats {
        std::mem::replace(&mut self.repeats, repeats)
    }
    fn inline_lists(&self) -> bool {
        self.inline
    }
    fn set_literals(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.literals, on)
    }
    fn push(&mut self, s: &str) {
        self.sql.push_str(s);
    }
    fn push_char(&mut self, c: char) {
        self.sql.push(c);
    }
    fn bind(&mut self, b: &Bind) -> Result<()> {
        let (bind, cast) = normalise(b, D::DIALECT)?;
        self.push_bind(bind, cast);
        Ok(())
    }
    fn bind_owned(&mut self, b: Bind) -> Result<()> {
        // The common value moves straight into the bind list: no `Result<(Bind, _)>` round trip.
        if !needs_normalise(&b) {
            self.push_bind(b, None);
            return Ok(());
        }
        let (bind, cast) = normalise(&b, D::DIALECT)?;
        self.push_bind(bind, cast);
        Ok(())
    }
    fn bind_u64_deferred(&mut self, n: u64) -> Result<()> {
        if let Ok(v) = i64::try_from(n) {
            self.bind_owned(Bind::I64(v))
        } else {
            self.deferred.get_or_insert_with(|| out_of_range(n));
            self.bind_owned(Bind::I64(0))
        }
    }
}

impl<D: SqlDialect> SqlBuf<D> {
    #[inline]
    fn push_bind(&mut self, bind: Bind, cast: Option<&'static str>) {
        if self.literals
            && let Some(literal) = exact_literal(&bind, D::DIALECT, cast.is_some())
        {
            push_cast(&mut self.sql, cast, |sql| {
                super::lex::push_literal(sql, &literal);
            });
            return;
        }
        if self.repeats.again
            && let Some(at) = self
                .repeats
                .kept
                .iter()
                .find(|at| self.binds.get(**at) == Some(&bind))
        {
            let n = at + 1;
            push_cast(&mut self.sql, cast, |sql| D::placeholder(sql, n));
            return;
        }
        if self.repeats.keep {
            self.repeats.kept.push(self.binds.len());
        }
        // Count after the checks: a failed bind writes nothing.
        let n = self.binds.len() + 1;
        push_cast(&mut self.sql, cast, |sql| D::placeholder(sql, n));
        self.binds.push(bind);
    }
}

/// Write a statement that binds more variables than the driver takes again: with its `IN` lists
/// as literals, and when that is not enough with every value as one.
pub fn within_limit<D: SqlDialect>(
    write: impl Fn(&mut SqlBuf<D>) -> Result<()>,
) -> Result<Statement> {
    let mut out = SqlBuf::<D>::inlining();
    write(&mut out)?;
    if out.bind_count() > D::BIND_LIMIT {
        out = SqlBuf::<D>::all_literals();
        write(&mut out)?;
    }
    match out.take_deferred() {
        Some(error) => Err(error),
        None => Ok(out.finish()),
    }
}

/// `value` under the cast its kind needs.
#[inline]
pub fn push_cast(sql: &mut String, cast: Option<&'static str>, value: impl FnOnce(&mut String)) {
    match cast {
        // `money` reads its text by `lc_monetary`; a number goes through `numeric`.
        Some("money") => {
            sql.push_str("CAST(CAST(");
            value(sql);
            sql.push_str(" AS numeric) AS money)");
        }
        // sqlx cannot describe a multirange type, so the text goes in as `text`.
        Some(ty) if ty.ends_with("multirange") => {
            sql.push_str("CAST(CAST(");
            value(sql);
            sql.push_str(" AS text) AS ");
            sql.push_str(ty);
            sql.push(')');
        }
        Some(ty) => {
            sql.push_str("CAST(");
            value(sql);
            sql.push_str(" AS ");
            sql.push_str(ty);
            sql.push(')');
        }
        None => value(sql),
    }
}

/// The literal the database reads as the very value the driver would bind for `bind`, or `None`
/// when there is none (it stays a bind). Unlike [`super::ddl::literal`] it carries the bind's
/// type on PostgreSQL and the driver's storage form on SQLite. `under_cast`: the caller writes
/// a cast around it.
fn exact_literal(bind: &Bind, dialect: Dialect, under_cast: bool) -> Option<String> {
    use chrono::Datelike as _;
    // PostgreSQL does not read chrono's text of a year outside these.
    let plain_year = |year: i32| (1..=9999).contains(&year);
    match bind {
        // SQL text ends at a NUL.
        Bind::Text(v) if v.contains('\0') => return None,
        Bind::Date(v) if !plain_year(v.year()) => return None,
        Bind::NaiveDateTime(v) if !plain_year(v.year()) => return None,
        Bind::Timestamp(v) if !plain_year(v.year()) => return None,
        _ => {}
    }
    if dialect == Dialect::Sqlite {
        return match bind {
            Bind::F32(v) => Some(sqlite_real(f64::from(*v))),
            Bind::F64(v) => Some(sqlite_real(*v)),
            Bind::Decimal(v) => Some(match crate::driver::sqlite_decimal::whole(v) {
                Some(whole) => whole.to_string(),
                None => crate::driver::sqlite_decimal::as_real(v)
                    .map_or_else(|| super::quote::text(&v.to_string()), sqlite_real),
            }),
            Bind::Numeric(v) => Some(super::quote::text(v)),
            _ => super::ddl::literal(bind, dialect).ok(),
        };
    }
    let (text, ty) = match bind {
        Bind::F32(v) => (format!("{v:?}"), "real"),
        Bind::F64(v) => (format!("{v:?}"), "double precision"),
        Bind::Decimal(v) => (v.to_string(), "numeric"),
        Bind::Numeric(v) => (v.clone(), "numeric"),
        Bind::Json(v) => (crate::types::jsonb_text(v), "jsonb"),
        Bind::Uuid(v) => (v.hyphenated().to_string(), "uuid"),
        Bind::Date(v) => (v.format("%Y-%m-%d").to_string(), "date"),
        Bind::Time(v) => (v.format("%H:%M:%S%.6f").to_string(), "time"),
        Bind::NaiveDateTime(v) => (v.format("%Y-%m-%d %H:%M:%S%.6f").to_string(), "timestamp"),
        Bind::Timestamp(v) => (
            v.format("%Y-%m-%d %H:%M:%S%.6f+00").to_string(),
            "timestamptz",
        ),
        Bind::Bytes(_) => {
            return Some(format!(
                "{}::bytea",
                super::ddl::literal(bind, dialect).ok()?
            ))
        }
        // Numbers, booleans, NULL, and text (which takes the type of what it meets, or of the cast).
        _ => return super::ddl::literal(bind, dialect).ok(),
    };
    let text = super::quote::text(&text);
    Some(if under_cast {
        text
    } else {
        format!("{text}::{ty}")
    })
}

/// A float as SQLite stores a bound one: a NaN is NULL, an infinity a literal past the range.
fn sqlite_real(v: f64) -> String {
    if v.is_nan() {
        return "NULL".to_owned();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-9e999" } else { "9e999" }.to_owned();
    }
    format!("{v:?}")
}

/// SQL text with every value written in place as a literal (Rails `to_sql`): for logs and
/// tests, never sent to a database.
pub struct Inline<D: SqlDialect> {
    sql: String,
    deferred: Option<Error>,
    /// Rails' `sanitize_sql_array` quoting (`quote_bound_value`): a decimal without trailing zeros,
    /// a time without a zero fraction.
    sanitize: bool,
    _d: PhantomData<D>,
}

impl<D: SqlDialect> Inline<D> {
    pub fn new() -> Self {
        Self {
            sql: String::with_capacity(160),
            deferred: None,
            sanitize: false,
            _d: PhantomData,
        }
    }

    /// An inline sink that quotes as `sanitize_sql_array` does.
    pub fn sanitizing() -> Self {
        Self {
            sanitize: true,
            ..Self::new()
        }
    }

    pub fn finish(self) -> Result<String> {
        match self.deferred {
            Some(error) => Err(error),
            None => Ok(self.sql),
        }
    }
}

impl<D: SqlDialect> Sink for Inline<D> {
    const WRITES_SQL: bool = true;
    const DIALECT: Dialect = D::DIALECT;
    fn push(&mut self, s: &str) {
        self.sql.push_str(s);
    }
    fn push_char(&mut self, c: char) {
        self.sql.push(c);
    }
    fn bind(&mut self, b: &Bind) -> Result<()> {
        let (bind, _) = normalise(b, D::DIALECT)?;
        // Rails' `quote`, on SQLite too: `TRUE` / `FALSE` and a bare decimal, where the values sent are `1` / `0` and text.
        if let Bind::Bool(v) = bind {
            self.sql.push_str(if v { "TRUE" } else { "FALSE" });
            return Ok(());
        }
        if self.sanitize {
            match &bind {
                Bind::Decimal(v) => {
                    super::lex::push_literal(&mut self.sql, &v.normalize().to_string());
                    return Ok(());
                }
                Bind::Timestamp(v) if v.timestamp_subsec_micros() == 0 => {
                    let _ = write!(self.sql, "'{}'", v.format("%Y-%m-%d %H:%M:%S"));
                    return Ok(());
                }
                _ => {}
            }
        }
        if let Bind::Decimal(v) = &bind {
            super::lex::push_literal(&mut self.sql, &v.to_string());
            return Ok(());
        }
        super::lex::push_literal(&mut self.sql, &super::ddl::literal(&bind, D::DIALECT)?);
        Ok(())
    }
    fn bind_u64_deferred(&mut self, n: u64) -> Result<()> {
        if let Ok(v) = i64::try_from(n) {
            self.bind(&Bind::I64(v))
        } else {
            self.deferred.get_or_insert_with(|| out_of_range(n));
            self.bind(&Bind::I64(0))
        }
    }
}

/// Collects binds only: the cache-hit path. Writes no text. Test-only: nothing in the
/// shipped renderer takes this path.
#[cfg(test)]
pub struct BindsOnly(pub Vec<Bind>);

#[cfg(test)]
impl Sink for BindsOnly {
    const WRITES_SQL: bool = false;
    const DIALECT: Dialect = Dialect::Postgres;
    fn push(&mut self, _: &str) {}
    fn push_char(&mut self, _: char) {}
    fn bind(&mut self, b: &Bind) -> Result<()> {
        // The dialect was checked when the cached text was rendered.
        let (bind, _) = normalise(b, Dialect::Postgres)?;
        self.0.push(bind);
        Ok(())
    }
}

/// Helpers on any sink; all write from `&str`, no intermediate `String`.
pub trait SinkExt: Sink {
    /// `"na""me"`.
    fn ident(&mut self, name: &str) {
        if !Self::WRITES_SQL {
            return;
        }
        self.push_char('"');
        if name.as_bytes().contains(&b'"') {
            for (i, part) in name.split('"').enumerate() {
                if i > 0 {
                    self.push("\"\"");
                }
                self.push(part);
            }
        } else {
            self.push(name);
        }
        self.push_char('"');
    }
    /// `schema.t` is `"schema"."t"`, one quoted identifier per dot-separated part
    /// (what `ddl::quote_table` does).
    #[cfg(test)]
    fn table(&mut self, name: &str) {
        if !Self::WRITES_SQL {
            return;
        }
        for (i, part) in name.split('.').enumerate() {
            if i > 0 {
                self.push_char('.');
            }
            self.ident(part);
        }
    }
    /// `schema.t` as ONE identifier, `"schema.t"`.
    fn table_one(&mut self, name: &str) {
        self.ident(name);
    }
    /// `"t"."c"`, or `"s"."t"."c"` for a schema-qualified table.
    #[cfg(test)]
    fn column(&mut self, table: &str, column: &str) {
        self.table(table);
        self.push_char('.');
        self.ident(column);
    }
    /// `"a", "b"`.
    fn idents(&mut self, names: &[&str]) {
        for (i, name) in names.iter().enumerate() {
            if i > 0 {
                self.push(", ");
            }
            self.ident(name);
        }
    }
    /// Decimal digits, through a stack buffer.
    fn uint(&mut self, n: u64) {
        if Self::WRITES_SQL {
            with_digits(n, |d| self.push(d));
        }
    }
    /// `'it''s'` (DDL only).
    #[cfg(test)]
    fn text_literal(&mut self, s: &str) {
        if !Self::WRITES_SQL {
            return;
        }
        self.push_char('\'');
        for (i, part) in s.split('\'').enumerate() {
            if i > 0 {
                self.push("''");
            }
            self.push(part);
        }
        self.push_char('\'');
    }
    #[cfg(test)]
    fn list<T>(
        &mut self,
        items: &[T],
        sep: &str,
        mut f: impl FnMut(&mut Self, &T) -> Result<()>,
    ) -> Result<()> {
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.push(sep);
            }
            f(self, item)?;
        }
        Ok(())
    }
    #[cfg(test)]
    fn parens(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        self.push_char('(');
        f(self)?;
        self.push_char(')');
        Ok(())
    }
}

impl<S: Sink> SinkExt for S {}

fn out_of_range(n: u64) -> Error {
    Error::ValueOutOfRange {
        column: None,
        message: format!("{n} does not fit a 64-bit signed integer"),
    }
}

/// The `bind_to_value` / `value_to_bind` round trip, applied directly. An array
/// becomes its PostgreSQL text form (the cast name is returned beside it); a null array
/// becomes `Null(Text)` under the cast; `Unencodable` is a configuration error; an
/// array on SQLite is `Unsupported`, before anything is written.
/// An array bind as its text literal under the array type's cast (a null array stays null); an
/// error on SQLite. `b` is an array or a null array.
fn array_normalised(b: &Bind, dialect: Dialect) -> Result<(Bind, Option<&'static str>)> {
    // The text form is built first, so a bad element is a configuration
    // error even on SQLite.
    let (bind, element) = match b {
        Bind::Array(element, items) => {
            if *element != Element::Bytes
                && let Some(bytes) = items.iter().find(|i| matches!(i, Bind::Bytes(_)))
            {
                return Err(bad_element(bytes));
            }
            (Bind::Text(array_literal(items)?), *element)
        }
        Bind::Null(LogicalType::Array(element)) => (Bind::Null(LogicalType::Text), *element),
        other => return Ok((other.clone(), None)),
    };
    if dialect != Dialect::Postgres {
        return Err(Error::Unsupported {
            feature: "array columns",
            dialect,
        });
    }
    Ok((bind, Some(array_type(element))))
}

/// A PostgreSQL value-type bind as text under the kind's cast (a null stays null); an error on SQLite.
fn pg_normalised(
    kind: crate::pg_value::PgKind,
    held: Option<&crate::types::Held>,
    dialect: Dialect,
) -> Result<(Bind, Option<&'static str>)> {
    if dialect != Dialect::Postgres {
        return Err(pg_unsupported(kind, dialect));
    }
    let bind = match held {
        Some(held) => Bind::Text(held.message().to_owned()),
        None => Bind::Null(LogicalType::Text),
    };
    Ok((bind, Some(kind.cast())))
}

pub fn normalise(b: &Bind, dialect: Dialect) -> Result<(Bind, Option<&'static str>)> {
    Ok(match b {
        Bind::Array(..) | Bind::Null(LogicalType::Array(_)) => array_normalised(b, dialect)?,
        Bind::Enum(ty, label) => match dialect {
            Dialect::Postgres => (
                Bind::Text(label.clone()),
                Some(crate::pg_value::type_cast(ty)),
            ),
            _ => (Bind::Text(label.clone()), None),
        },
        Bind::Null(LogicalType::Enum(ty)) => match dialect {
            Dialect::Postgres => (
                Bind::Null(LogicalType::Text),
                Some(crate::pg_value::type_cast(ty)),
            ),
            _ => (Bind::Null(LogicalType::Text), None),
        },
        Bind::Pg(kind, held) => pg_normalised(*kind, Some(held), dialect)?,
        Bind::Null(LogicalType::Pg(kind)) => pg_normalised(*kind, None, dialect)?,
        Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
        Bind::Held(held) => return Err(Error::Configuration(held.message().to_owned())),
        other => (other.clone(), None),
    })
}

/// The binds [`normalise`] rewrites (arrays, Postgres kinds, enums, held and unencodable
/// values); every other bind is written as it is.
pub(super) const fn needs_normalise(b: &Bind) -> bool {
    matches!(
        b,
        Bind::Array(..)
            | Bind::Null(LogicalType::Array(_) | LogicalType::Enum(_) | LogicalType::Pg(_))
            | Bind::Pg(..)
            | Bind::Enum(..)
            | Bind::Unencodable(_)
            | Bind::Held(_)
    )
}

const fn pg_unsupported(kind: crate::pg_value::PgKind, dialect: Dialect) -> Error {
    Error::Unsupported {
        feature: kind.feature(),
        dialect,
    }
}

fn array_type(element: Element) -> &'static str {
    match element {
        Element::Bool => "boolean[]",
        Element::SmallInt => "smallint[]",
        Element::Integer => "integer[]",
        Element::BigInt => "bigint[]",
        Element::Real => "real[]",
        Element::Double => "double precision[]",
        Element::Date => "date[]",
        Element::Time => "time[]",
        Element::Bytes => "bytea[]",
        Element::Text => "text[]",
        Element::Uuid => "uuid[]",
        Element::NaiveDateTime => "timestamp[]",
        Element::Timestamp => "timestamptz[]",
        Element::Decimal => "numeric[]",
        Element::Json => "jsonb[]",
        Element::Enum(ty, _) => crate::pg_value::array_of(ty),
    }
}

fn bad_element(item: &Bind) -> Error {
    Error::Configuration(format!("{item:?} cannot be an array element"))
}

/// PostgreSQL's text form of an array: `{1,2}`, `{"a","b \"quoted\""}`. Bytes stand only beside bytes.
pub fn array_literal(items: &[Bind]) -> Result<String> {
    if let Some(bytes) = items.iter().find(|i| matches!(i, Bind::Bytes(_)))
        && !items
            .iter()
            .all(|i| matches!(i, Bind::Bytes(_) | Bind::Null(_)))
    {
        return Err(bad_element(bytes));
    }
    let mut out = String::from("{");
    for (n, item) in items.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        array_element(&mut out, item)?;
    }
    out.push('}');
    Ok(out)
}

/// `value` as a double-quoted array element, `"` and `\` escaped.
fn quoted_element(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
}

/// One element of an array literal.
fn array_element(out: &mut String, item: &Bind) -> Result<()> {
    // Writing to a `String` cannot fail.
    let _ = match item {
        Bind::Null(_) => write!(out, "NULL"),
        Bind::Array(_, inner) => {
            out.push_str(&array_literal(inner)?);
            Ok(())
        }
        Bind::Json(v) => {
            quoted_element(out, &crate::types::jsonb_text(v));
            Ok(())
        }
        Bind::Text(v) | Bind::Enum(_, v) => {
            quoted_element(out, v);
            Ok(())
        }
        Bind::NaiveDateTime(v) => write!(out, "\"{}\"", v.format("%Y-%m-%d %H:%M:%S%.6f")),
        Bind::Timestamp(v) => write!(out, "\"{}\"", v.format("%Y-%m-%d %H:%M:%S%.6f+00")),
        other => return scalar_element(out, other),
    };
    Ok(())
}

/// An array element that is a number, boolean, uuid or decimal.
fn scalar_element(out: &mut String, item: &Bind) -> Result<()> {
    // Writing to a `String` cannot fail.
    let _ = match item {
        Bind::Bool(v) => write!(out, "{}", if *v { 't' } else { 'f' }),
        Bind::I16(v) => write!(out, "{v}"),
        Bind::I32(v) => write!(out, "{v}"),
        Bind::I64(v) => write!(out, "{v}"),
        Bind::F32(v) if v.is_finite() => write!(out, "{v:?}"),
        Bind::F32(v) => return scalar_element(out, &Bind::F64(f64::from(*v))),
        Bind::Date(v) => write!(out, "\"{}\"", v.format("%Y-%m-%d")),
        Bind::Time(v) => write!(out, "\"{}\"", v.format("%H:%M:%S%.6f")),
        Bind::Bytes(v) => {
            out.push_str("\"\\\\x");
            for byte in v {
                let _ = write!(out, "{byte:02x}");
            }
            out.push('"');
            Ok(())
        }
        Bind::F64(v) if v.is_infinite() => {
            write!(out, "{}Infinity", if *v < 0.0 { "-" } else { "" })
        }
        Bind::F64(v) => write!(out, "{v:?}"),
        Bind::Uuid(v) => write!(out, "{}", v.hyphenated()),
        Bind::Decimal(v) => write!(out, "{v}"),
        other => return Err(bad_element(other)),
    };
    Ok(())
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::super::dialect::{Postgres, Sqlite};
    use super::*;
    use crate::types::Element;

    fn ident_of(name: &str) -> String {
        let mut b = SqlBuf::<Sqlite>::with_capacity(32, 0);
        b.ident(name);
        b.finish().sql.into()
    }

    #[test]
    fn identifiers_quote_and_double() {
        assert_eq!(ident_of("users"), r#""users""#);
        assert_eq!(ident_of(r#"na"me"#), r#""na""me""#);
        assert_eq!(ident_of(r#""""#), r#""""""""#);
        assert_eq!(ident_of(""), r#""""#);
        assert_eq!(ident_of("tåble_名前_🦀"), "\"tåble_名前_🦀\"");
    }

    #[test]
    fn tables_and_columns_split_schemas() {
        let mut b = SqlBuf::<Postgres>::default();
        b.table("schema.table");
        b.push_char(' ');
        b.table_one("schema.table");
        b.push_char(' ');
        b.column("t", "c");
        b.push_char(' ');
        b.column("s.t", r#"c"d"#);
        b.push_char(' ');
        b.idents(&["a", "b"]);
        assert_eq!(
            b.as_sql(),
            r#""schema"."table" "schema.table" "t"."c" "s"."t"."c""d" "a", "b""#
        );
    }

    #[test]
    fn helpers_write_numbers_literals_lists() {
        let mut b = SqlBuf::<Sqlite>::default();
        b.uint(0);
        b.push_char(' ');
        b.uint(u64::MAX);
        b.push_char(' ');
        b.text_literal("it's");
        b.push_char(' ');
        b.list(&[1u64, 2, 3], ", ", |s, n| {
            s.uint(*n);
            Ok(())
        })
        .unwrap();
        b.parens(|s| {
            s.push("x");
            Ok(())
        })
        .unwrap();
        assert_eq!(b.as_sql(), "0 18446744073709551615 'it''s' 1, 2, 3(x)");
    }

    // The crate forbids `unsafe`, so no counting allocator: a push that allocated would
    // move or grow the buffer, which the pointer and capacity checks catch.
    #[test]
    fn no_per_push_allocation_for_quoting() {
        let mut b = SqlBuf::<Sqlite>::with_capacity(512, 0);
        let (ptr, cap) = (b.sql.as_ptr(), b.sql.capacity());
        for _ in 0..8 {
            b.ident(r#"a"b"#);
            b.table("s.t");
            b.column("s.t", "c");
            b.text_literal("it's");
            b.uint(12345);
        }
        assert_eq!((b.sql.as_ptr(), b.sql.capacity()), (ptr, cap));
        assert!(b.sql.len() > 100 && b.sql.len() < 512);
    }

    #[test]
    fn with_capacity_reserves_both() {
        let b = SqlBuf::<Postgres>::with_capacity(100, 7);
        assert!(b.sql.capacity() >= 100 && b.binds.capacity() >= 7);
    }

    #[test]
    fn placeholders_number_in_bind_order() {
        let mut pg = SqlBuf::<Postgres>::default();
        let mut lite = SqlBuf::<Sqlite>::default();
        for i in 0..3 {
            pg.bind(&Bind::I64(i)).unwrap();
            pg.push_char(',');
            lite.bind(&Bind::I64(i)).unwrap();
            lite.push_char(',');
        }
        assert_eq!(pg.as_sql(), "$1,$2,$3,");
        assert_eq!(lite.as_sql(), "?,?,?,");
        let stmt = pg.finish();
        assert_eq!(stmt.binds, vec![Bind::I64(0), Bind::I64(1), Bind::I64(2)]);
        assert!(stmt.reports.is_empty() && !stmt.skip_cache);
    }

    #[test]
    fn placeholders_reach_seventy_thousand() {
        let mut pg = SqlBuf::<Postgres>::with_capacity(0, 70_000);
        for _ in 0..70_000 {
            pg.bind(&Bind::Bool(true)).unwrap();
            pg.push_char(' ');
        }
        assert!(pg.as_sql().ends_with("$69999 $70000 "));
        assert_eq!(pg.finish().binds.len(), 70_000);
    }

    /// A statement binds as many values as the driver takes; past that they are literals.
    #[test]
    fn values_past_the_limit_are_literals() {
        fn binds<D: SqlDialect>(count: usize) -> usize {
            let write = |out: &mut SqlBuf<D>| (0..count).try_for_each(|_| out.bind(&Bind::I64(1)));
            within_limit(write).unwrap().binds.len()
        }
        for (over, bound) in [(0, true), (1, false), (2, false)] {
            for (limit, count) in [
                (
                    Sqlite::BIND_LIMIT,
                    binds::<Sqlite>(Sqlite::BIND_LIMIT + over),
                ),
                (
                    Postgres::BIND_LIMIT,
                    binds::<Postgres>(Postgres::BIND_LIMIT + over),
                ),
            ] {
                assert_eq!(count, if bound { limit } else { 0 }, "{over}");
            }
        }
    }

    #[test]
    fn a_float_in_an_array_is_as_postgresql_reads_it() {
        for (item, text) in [
            (Bind::F32(0.1), "0.1"),
            (Bind::F32(f32::NAN), "NaN"),
            (Bind::F32(f32::NEG_INFINITY), "-Infinity"),
            (Bind::F64(0.1), "0.1"),
            (Bind::F64(f64::NAN), "NaN"),
            (Bind::F64(f64::INFINITY), "Infinity"),
        ] {
            let mut out = String::new();
            array_element(&mut out, &item).unwrap();
            assert_eq!(out, text);
        }
    }

    fn dt() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    /// Every non-array kind is what `value_to_bind(bind_to_value(b))` gives: the same
    /// bind. (This pins the identity.)
    #[test]
    fn scalar_binds_normalise_to_the_round_trip() {
        let nulls = [
            LogicalType::Bool,
            LogicalType::SmallInt,
            LogicalType::Integer,
            LogicalType::BigInt,
            LogicalType::Real,
            LogicalType::Double,
            LogicalType::Decimal,
            LogicalType::Text,
            LogicalType::Bytes,
            LogicalType::Timestamp,
            LogicalType::NaiveDateTime,
            LogicalType::Date,
            LogicalType::Time,
            LogicalType::Uuid,
            LogicalType::Json,
        ];
        let mut binds: Vec<Bind> = nulls.into_iter().map(Bind::Null).collect();
        binds.extend([
            Bind::Bool(true),
            Bind::I16(-3),
            Bind::I32(7),
            Bind::I64(i64::MIN),
            Bind::F32(1.5),
            Bind::F64(-2.25),
            Bind::Text("it's \"x\"".into()),
            Bind::Bytes(vec![0, 1, 255]),
            Bind::Timestamp(dt()),
            Bind::NaiveDateTime(dt().naive_utc()),
            Bind::Date(dt().date_naive()),
            Bind::Time(dt().time()),
            Bind::Uuid(uuid::Uuid::nil()),
            Bind::Decimal(rust_decimal::Decimal::new(12345, 2)),
            Bind::Json(serde_json::json!({"a": [1, null]})),
        ]);
        for b in binds {
            for d in [Dialect::Sqlite, Dialect::Postgres] {
                let (n, cast) = normalise(&b, d).unwrap();
                assert_eq!(n, b, "{b:?}");
                assert!(cast.is_none());
            }
            let mut buf = SqlBuf::<Sqlite>::default();
            buf.bind(&b).unwrap();
            assert_eq!(buf.as_sql(), "?");
            let mut only = BindsOnly(Vec::new());
            only.bind(&b).unwrap();
            assert_eq!(only.0, vec![b]);
        }
    }

    /// The literal of `bind` on SQLite and on PostgreSQL.
    fn literals_of(bind: &Bind) -> [Option<String>; 2] {
        [Dialect::Sqlite, Dialect::Postgres].map(|d| exact_literal(bind, d, false))
    }

    #[test]
    fn a_float_literal_is_the_float() {
        for (v, sqlite, pg) in [
            (0.0, "0.0", "0.0"),
            (-0.0, "-0.0", "-0.0"),
            (3.0, "3.0", "3.0"),
            (-2.25, "-2.25", "-2.25"),
            (0.1 + 0.2, "0.30000000000000004", "0.30000000000000004"),
            (1e300, "1e300", "1e300"),
            (
                9_007_199_254_740_993.0,
                "9007199254740992.0",
                "9007199254740992.0",
            ),
            (f64::from_bits(1), "5e-324", "5e-324"),
            (f64::MAX, "1.7976931348623157e308", "1.7976931348623157e308"),
            (f64::NAN, "NULL", "NaN"),
            (f64::INFINITY, "9e999", "inf"),
            (f64::NEG_INFINITY, "-9e999", "-inf"),
        ] {
            assert_eq!(
                literals_of(&Bind::F64(v)),
                [sqlite.to_owned(), format!("'{pg}'::double precision")].map(Some),
            );
        }
        // SQLite stores a `real` as the double it is.
        for (v, sqlite, pg) in [
            (-0.0, "-0.0", "-0.0"),
            (2.0, "2.0", "2.0"),
            (0.1, "0.10000000149011612", "0.1"),
            (f32::from_bits(1), "1.401298464324817e-45", "1e-45"),
            (f32::NAN, "NULL", "NaN"),
            (f32::INFINITY, "9e999", "inf"),
        ] {
            assert_eq!(
                literals_of(&Bind::F32(v)),
                [sqlite.to_owned(), format!("'{pg}'::real")].map(Some),
            );
        }
    }

    #[test]
    fn a_decimal_literal_is_what_the_driver_stores() {
        for (v, sqlite) in [
            ("7.00", "7"),
            ("-0.5", "-0.5"),
            ("123.45", "123.45"),
            ("9223372036854775807", "9223372036854775807"),
            // Too long for a float: text.
            ("1234567890.123456789", "'1234567890.123456789'"),
        ] {
            assert_eq!(
                literals_of(&Bind::Decimal(v.parse().unwrap())),
                [sqlite.to_owned(), format!("'{v}'::numeric")].map(Some),
            );
        }
        let long = "123456789012345678901234567890.5";
        assert_eq!(
            literals_of(&Bind::Numeric(long.into())),
            [format!("'{long}'"), format!("'{long}'::numeric")].map(Some),
        );
    }

    #[test]
    fn a_time_literal_keeps_its_microseconds() {
        let day = |y| chrono::NaiveDate::from_ymd_opt(y, 3, 5).unwrap();
        for (y, micros, sqlite, pg) in [
            (2024, 0, "2024-03-05 06:07:08", "2024-03-05 06:07:08.000000"),
            (
                2024,
                1,
                "2024-03-05 06:07:08.000001",
                "2024-03-05 06:07:08.000001",
            ),
            (
                9999,
                999_999,
                "9999-03-05 06:07:08.999999",
                "9999-03-05 06:07:08.999999",
            ),
            (
                1,
                500_000,
                "0001-03-05 06:07:08.500000",
                "0001-03-05 06:07:08.500000",
            ),
        ] {
            let at = day(y).and_hms_micro_opt(6, 7, 8, micros).unwrap();
            assert_eq!(
                literals_of(&Bind::NaiveDateTime(at)),
                [format!("'{sqlite}'"), format!("'{pg}'::timestamp")].map(Some),
            );
            assert_eq!(
                literals_of(&Bind::Timestamp(at.and_utc())),
                [format!("'{sqlite}'"), format!("'{pg}+00'::timestamptz")].map(Some),
            );
            assert_eq!(
                literals_of(&Bind::Date(at.date())),
                [
                    super::super::quote::text(&sqlite[..10]),
                    format!("'{}'::date", &pg[..10])
                ]
                .map(Some),
            );
            // SQLite keeps a time on Rails' 2000-01-01.
            assert_eq!(
                literals_of(&Bind::Time(at.time())),
                [
                    format!("'2000-01-01{}'", &sqlite[10..]),
                    format!("'{}'::time", &pg[11..])
                ]
                .map(Some),
            );
        }
    }

    #[test]
    fn a_value_without_an_exact_literal_stays_a_bind() {
        let mut binds = vec![Bind::Text("a\0b".into())];
        for year in [0, -1, 10_000] {
            let at = chrono::NaiveDate::from_ymd_opt(year, 1, 1)
                .unwrap()
                .and_time(chrono::NaiveTime::MIN);
            binds.extend([
                Bind::Date(at.date()),
                Bind::NaiveDateTime(at),
                Bind::Timestamp(at.and_utc()),
            ]);
        }
        for bind in binds {
            assert_eq!(literals_of(&bind), [None, None], "{bind:?}");
            let mut out = SqlBuf::<Postgres>::all_literals();
            out.bind(&bind).unwrap();
            assert_eq!(out.as_sql(), "$1");
            assert_eq!(out.finish().binds, [bind]);
        }
    }

    #[test]
    fn a_literal_carries_its_type_unless_a_cast_does() {
        let json = serde_json::json!({"a": "it's"});
        for (bind, text, ty) in [
            (Bind::F64(1.5), "'1.5'", "double precision"),
            (Bind::F32(1.5), "'1.5'", "real"),
            (
                Bind::Uuid(uuid::Uuid::nil()),
                "'00000000-0000-0000-0000-000000000000'",
                "uuid",
            ),
            (Bind::Json(json), r#"'{"a":"it''s"}'"#, "jsonb"),
            (
                Bind::Timestamp(dt()),
                "'2023-11-14 22:13:20.000000+00'",
                "timestamptz",
            ),
        ] {
            assert_eq!(
                exact_literal(&bind, Dialect::Postgres, false),
                Some(format!("{text}::{ty}"))
            );
            assert_eq!(
                exact_literal(&bind, Dialect::Postgres, true).as_deref(),
                Some(text)
            );
        }
        assert_eq!(
            literals_of(&Bind::Bytes(vec![0, 255])),
            ["X'00ff'", "'\\x00ff'::bytea"].map(|s| Some(s.to_owned()))
        );
        assert_eq!(
            literals_of(&Bind::I64(i64::MIN)),
            [(); 2].map(|()| Some(i64::MIN.to_string()))
        );
    }

    #[test]
    fn array_binds_go_out_as_text_under_a_cast() {
        let cases = [
            (
                Element::Bool,
                "boolean[]",
                vec![Bind::Bool(true), Bind::Bool(false)],
                "{t,f}",
            ),
            (Element::SmallInt, "smallint[]", vec![Bind::I16(1)], "{1}"),
            (
                Element::Integer,
                "integer[]",
                vec![Bind::I32(1), Bind::I32(-2)],
                "{1,-2}",
            ),
            (Element::BigInt, "bigint[]", vec![Bind::I64(9)], "{9}"),
            (
                Element::Double,
                "double precision[]",
                vec![
                    Bind::F64(1.5),
                    Bind::F64(f64::NAN),
                    Bind::F64(f64::NEG_INFINITY),
                ],
                "{1.5,NaN,-Infinity}",
            ),
            (
                Element::Text,
                "text[]",
                vec![Bind::Text("a\"b\\c".into()), Bind::Text("d".into())],
                r#"{"a\"b\\c","d"}"#,
            ),
            (
                Element::Uuid,
                "uuid[]",
                vec![Bind::Uuid(uuid::Uuid::nil())],
                "{00000000-0000-0000-0000-000000000000}",
            ),
            (Element::Integer, "integer[]", vec![], "{}"),
        ];
        for (element, ty, items, text) in cases {
            let b = Bind::Array(element, items);
            let mut buf = SqlBuf::<Postgres>::default();
            buf.bind(&b).unwrap();
            assert_eq!(buf.as_sql(), format!("CAST($1 AS {ty})"));
            assert_eq!(buf.finish().binds, vec![Bind::Text(text.into())]);

            let null = Bind::Null(LogicalType::Array(element));
            let mut buf = SqlBuf::<Postgres>::default();
            buf.bind(&null).unwrap();
            assert_eq!(buf.as_sql(), format!("CAST($1 AS {ty})"));
            assert_eq!(buf.finish().binds, vec![Bind::Null(LogicalType::Text)]);

            let mut only = BindsOnly(Vec::new());
            only.bind(&b).unwrap();
            assert_eq!(only.0, vec![Bind::Text(text.into())]);
        }
    }

    #[test]
    fn array_binds_fail_on_sqlite_before_writing() {
        for b in [
            Bind::Array(Element::Integer, vec![Bind::I32(1)]),
            Bind::Null(LogicalType::Array(Element::Text)),
        ] {
            let mut buf = SqlBuf::<Sqlite>::default();
            let err = buf.bind(&b).unwrap_err();
            assert!(matches!(
                err,
                Error::Unsupported {
                    feature: "array columns",
                    dialect: Dialect::Sqlite
                }
            ));
            assert_eq!(buf.as_sql(), "");
            assert!(buf.finish().binds.is_empty());
        }
    }

    #[test]
    fn array_error_order_on_sqlite() {
        // A bad element is a configuration error before the dialect check.
        let b = Bind::Array(Element::Integer, vec![Bind::Bytes(vec![])]);
        assert!(matches!(
            normalise(&b, Dialect::Sqlite),
            Err(Error::Configuration(_))
        ));
    }

    #[test]
    fn unencodable_and_bad_elements_are_configuration_errors() {
        let mut buf = SqlBuf::<Postgres>::default();
        let err = buf.bind(&Bind::Unencodable("nope".into())).unwrap_err();
        assert!(matches!(err, Error::Configuration(m) if m == "nope"));
        assert_eq!(buf.as_sql(), "");
        let err = buf
            .bind(&Bind::Array(Element::Integer, vec![Bind::Bytes(vec![])]))
            .unwrap_err();
        assert!(matches!(err, Error::Configuration(_)));
        assert_eq!(buf.as_sql(), "");
    }

    #[test]
    fn limit_and_offset_are_i64_binds() {
        let mut buf = SqlBuf::<Sqlite>::default();
        buf.bind_u64(10).unwrap();
        buf.bind_u64(i64::MAX as u64).unwrap();
        assert!(matches!(
            buf.bind_u64(i64::MAX as u64 + 1),
            Err(Error::ValueOutOfRange { .. })
        ));
        assert_eq!(buf.finish().binds, vec![Bind::I64(10), Bind::I64(i64::MAX)]);
    }

    #[test]
    fn binds_only_writes_no_text() {
        let mut only = BindsOnly(Vec::new());
        only.push("SELECT");
        only.push_char(' ');
        only.ident("x");
        only.uint(5);
        assert!(!BindsOnly::WRITES_SQL && only.0.is_empty());
    }

    // Edge cases of the sinks, `normalise` and `array_literal`.
    fn held(text: &str) -> crate::types::Held {
        crate::types::Held::by_text(text.to_owned(), ())
    }

    #[test]
    fn inline_sink_writes_text_and_literals() {
        let mut i = Inline::<Postgres>::new();
        i.push("a=");
        i.push_char('(');
        i.bind(&Bind::Text("it's".into())).unwrap();
        i.push_char(',');
        i.bind_owned(Bind::I64(7)).unwrap();
        i.push_char(',');
        i.bind_u64_deferred(9).unwrap();
        i.push_char(',');
        i.bind(&Bind::Array(Element::Integer, vec![Bind::I32(1)]))
            .unwrap();
        i.push_char(')');
        assert_eq!(i.finish().unwrap(), "a=('it''s',7,9,'{1}')");
        let mut i = Inline::<Sqlite>::new();
        i.bind_u64_deferred(u64::MAX).unwrap();
        i.push("x");
        assert!(matches!(i.finish(), Err(Error::ValueOutOfRange { .. })));
        let mut i = Inline::<Sqlite>::new();
        assert!(i.bind(&Bind::Array(Element::Integer, vec![])).is_err());
        assert!(i
            .bind(&Bind::Pg(crate::pg_value::PgKind::Citext, held("a")))
            .is_err());
    }

    #[test]
    fn buffer_counts_sizes_and_defers_out_of_range() {
        let mut b = SqlBuf::<Postgres>::default();
        assert!(!b.inline_lists());
        assert!(SqlBuf::<Postgres>::inlining().inline_lists());
        assert!(!SqlBuf::<Postgres>::inlining().set_literals(false));
        assert!(SqlBuf::<Postgres>::all_literals().set_literals(false));
        assert_eq!(b.bind_count(), 0);
        b.push("x ");
        b.bind_owned(Bind::I64(1)).unwrap();
        b.bind_u64_deferred(2).unwrap();
        assert_eq!(b.bind_count(), 2);
        assert!(b.take_deferred().is_none());
        assert_eq!(b.sizes(), (b.as_sql().len(), 2));
        assert!(b.sizes().0 > 0);
        assert_eq!(b.as_sql(), "x $1$2");
        b.bind_u64_deferred(u64::MAX).unwrap();
        assert_eq!(b.bind_count(), 3);
        assert!(matches!(
            b.take_deferred(),
            Some(Error::ValueOutOfRange { .. })
        ));
        assert!(b.take_deferred().is_none());
        // The first deferred error wins.
        b.bind_u64_deferred(u64::MAX).unwrap();
        b.bind_u64_deferred(u64::MAX - 1).unwrap();
        match b.take_deferred() {
            Some(Error::ValueOutOfRange { message, .. }) => {
                assert!(message.starts_with(&u64::MAX.to_string()), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn owned_binds_normalise_like_borrowed_ones() {
        let mut b = SqlBuf::<Postgres>::default();
        b.bind_owned(Bind::Array(Element::Text, vec![Bind::Text("a".into())]))
            .unwrap();
        b.bind_owned(Bind::Pg(crate::pg_value::PgKind::Citext, held("Ab")))
            .unwrap();
        b.bind_owned(Bind::Pg(
            crate::pg_value::PgKind::Int4Multirange,
            held("{[1,2)}"),
        ))
        .unwrap();
        b.bind_owned(Bind::Pg(crate::pg_value::PgKind::Money, held("1.50")))
            .unwrap();
        b.bind_owned(Bind::Null(LogicalType::Pg(crate::pg_value::PgKind::Citext)))
            .unwrap();
        b.bind_owned(Bind::Null(LogicalType::Array(Element::Uuid)))
            .unwrap();
        assert_eq!(
            b.as_sql(),
            "CAST($1 AS text[])CAST($2 AS citext)CAST(CAST($3 AS text) AS int4multirange)\
             CAST(CAST($4 AS numeric) AS money)CAST($5 AS citext)CAST($6 AS uuid[])"
        );
        assert_eq!(b.bind_count(), 6);
        assert!(b.bind_owned(Bind::Unencodable("bad".into())).is_err());
        assert!(b.bind_owned(Bind::Row(vec![])).is_ok());
        let mut s = SqlBuf::<Sqlite>::default();
        assert!(s.bind_owned(Bind::Array(Element::Text, vec![])).is_err());
        assert!(s
            .bind_owned(Bind::Pg(crate::pg_value::PgKind::Citext, held("a")))
            .is_err());
        assert!(s
            .bind_owned(Bind::Null(LogicalType::Pg(crate::pg_value::PgKind::Citext)))
            .is_err());
        assert!(s
            .bind_owned(Bind::Null(LogicalType::Array(Element::Text)))
            .is_err());
        assert!(s.bind_owned(Bind::Held(held("held"))).is_err());
        assert_eq!(s.bind_count(), 0);
    }

    #[test]
    fn binds_only_sink_uses_the_provided_defaults() {
        let mut only = BindsOnly(Vec::new());
        only.bind_owned(Bind::I64(3)).unwrap();
        only.bind_u64(4).unwrap();
        only.bind_u64_deferred(5).unwrap();
        assert_eq!(only.0.len(), 3);
        assert!(only.bind_u64(u64::MAX).is_err());
        assert!(only.bind_u64_deferred(u64::MAX).is_err());
        assert!(!only.inline_lists());
        assert_eq!(only.0.len(), 3);
    }

    #[test]
    fn normalise_is_dialect_checked() {
        use crate::pg_value::PgKind;
        let arr = Bind::Array(Element::Integer, vec![Bind::I32(1), Bind::I32(2)]);
        let (bind, cast) = normalise(&arr, Dialect::Postgres).unwrap();
        assert!(matches!(&bind, Bind::Text(t) if t == "{1,2}"));
        assert_eq!(cast, Some("integer[]"));
        assert!(matches!(
            normalise(&arr, Dialect::Sqlite),
            Err(Error::Unsupported {
                feature: "array columns",
                dialect: Dialect::Sqlite
            })
        ));
        // A bad element is a configuration error, even on SQLite.
        let bad = Bind::Array(Element::Integer, vec![Bind::Bytes(vec![1])]);
        assert!(matches!(
            normalise(&bad, Dialect::Sqlite),
            Err(Error::Configuration(_))
        ));
        let null = Bind::Null(LogicalType::Array(Element::Bool));
        assert_eq!(
            normalise(&null, Dialect::Postgres).unwrap().1,
            Some("boolean[]")
        );
        assert!(matches!(
            normalise(&null, Dialect::Sqlite),
            Err(Error::Unsupported {
                feature: "array columns",
                ..
            })
        ));
        let pg = Bind::Pg(PgKind::Citext, held("x"));
        assert_eq!(normalise(&pg, Dialect::Postgres).unwrap().1, Some("citext"));
        assert!(matches!(
            normalise(&pg, Dialect::Sqlite),
            Err(Error::Unsupported { .. })
        ));
        let pg_null = Bind::Null(LogicalType::Pg(PgKind::Citext));
        assert_eq!(
            normalise(&pg_null, Dialect::Postgres).unwrap().1,
            Some("citext")
        );
        assert!(matches!(
            normalise(&pg_null, Dialect::Sqlite),
            Err(Error::Unsupported { .. })
        ));
        assert!(matches!(
            normalise(&Bind::Unencodable("u".into()), Dialect::Postgres),
            Err(Error::Configuration(m)) if m == "u"
        ));
        assert!(matches!(
            normalise(&Bind::Held(held("h")), Dialect::Sqlite),
            Err(Error::Configuration(m)) if m == "h"
        ));
        let plain = normalise(&Bind::I64(1), Dialect::Sqlite).unwrap();
        assert!(matches!(plain, (Bind::I64(1), None)));
    }

    #[test]
    fn array_text_forms() {
        let ts = chrono::DateTime::from_timestamp(1_700_000_000, 5_000).unwrap();
        let items = vec![
            Bind::Bool(true),
            Bind::Bool(false),
            Bind::I16(-1),
            Bind::I32(2),
            Bind::I64(3),
            Bind::F64(0.5),
            Bind::F64(f64::NAN),
            Bind::F64(f64::INFINITY),
            Bind::F64(f64::NEG_INFINITY),
            Bind::Uuid(uuid::Uuid::nil()),
            Bind::Decimal(rust_decimal::Decimal::new(150, 2)),
            Bind::NaiveDateTime(ts.naive_utc()),
            Bind::Timestamp(ts),
            Bind::Json(serde_json::json!({"k": "v\"q\\"})),
            Bind::Text("a\"b\\c".into()),
        ];
        assert_eq!(
            array_literal(&items).unwrap(),
            "{t,f,-1,2,3,0.5,NaN,Infinity,-Infinity,00000000-0000-0000-0000-000000000000,1.50,\
             \"2023-11-14 22:13:20.000005\",\"2023-11-14 22:13:20.000005+00\",\
             \"{\\\"k\\\":\\\"v\\\\\\\"q\\\\\\\\\\\"}\",\"a\\\"b\\\\c\"}"
        );
        assert_eq!(array_literal(&[]).unwrap(), "{}");
        assert!(array_literal(&[Bind::I64(1), Bind::Bytes(vec![])]).is_err());
        assert_eq!(array_type(Element::Json), "jsonb[]");
    }
}
