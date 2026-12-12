//! Schema reflection for the migrations area (D66.1).
//!
//! Rails' `connection.columns` / `indexes` / `foreign_keys` / `table_exists?`, read
//! with raw sqlx from the database catalog, never through the ORM under test.
//!
//! The values are shaped as Rails returns them: `column.default` is the default as
//! text with quotes and casts stripped (`'hello'::character varying` -> `hello`),
//! and `nil` for an expression default.

use sqlx::{PgConnection, Row as _, SqliteConnection};

/// A raw catalog connection to the scratch database of a [`crate::mig::Mig`].
#[derive(Debug)]
pub enum Catalog {
    Sqlite(SqliteConnection),
    Postgres(PgConnection),
}

/// One column, as `connection.columns(table)` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    /// The declared type as the database reports it.
    pub sql_type: String,
    /// `column.null`.
    pub null: bool,
    /// `column.default`.
    pub default: Option<String>,
}

impl Column {
    /// `column.fetch_cast_type(connection).deserialize(column.default)` for a
    /// boolean column.
    #[must_use]
    pub fn default_bool(&self) -> Option<bool> {
        self.default
            .as_deref()
            .map(|d| matches!(d.to_ascii_lowercase().as_str(), "1" | "t" | "true"))
    }
}

/// One index, as `connection.indexes(table)` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
}

/// One foreign key, as `connection.foreign_keys(table)` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub from_table: String,
    pub to_table: String,
    pub column: String,
    pub primary_key: String,
}

fn fail(what: &str, e: &sqlx::Error) -> ! {
    panic!("catalog: {what}: {e}")
}

/// Rails' `column.default`: the literal without quotes or a cast; `None` for NULL
/// and for an expression (`nextval(…)`, `CURRENT_TIMESTAMP`).
fn rails_default(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let mut s = raw.trim();
    while let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        s = inner.trim();
    }
    if let Some(at) = s.rfind("::").filter(|&at| !s[at..].contains('\'')) {
        s = &s[..at];
    }
    if let Some(q) = s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        return Some(q.replace("''", "'"));
    }
    if s.eq_ignore_ascii_case("null") {
        return None;
    }
    let literal = s.parse::<f64>().is_ok()
        || s.eq_ignore_ascii_case("true")
        || s.eq_ignore_ascii_case("false");
    literal.then(|| s.to_owned())
}

impl Catalog {
    /// `connection.columns(table)`, in table order.
    ///
    /// # Panics
    /// When the catalog query fails.
    pub async fn columns(&mut self, table: &str) -> Vec<Column> {
        match self {
            Self::Sqlite(c) => sqlx::query(
                "SELECT name, type, \"notnull\", dflt_value FROM pragma_table_info(?) ORDER BY cid",
            )
            .bind(table)
            .fetch_all(c)
            .await
            .unwrap_or_else(|e| fail("columns", &e))
            .iter()
            .map(|r| Column {
                name: r.get(0),
                sql_type: r.get(1),
                null: r.get::<i64, _>(2) == 0,
                default: rails_default(r.get(3)),
            })
            .collect(),
            Self::Postgres(c) => sqlx::query(
                "SELECT column_name::text, data_type::text, is_nullable::text, \
                 column_default::text FROM information_schema.columns \
                 WHERE table_schema = current_schema() AND table_name = $1 \
                 ORDER BY ordinal_position",
            )
            .bind(table)
            .fetch_all(c)
            .await
            .unwrap_or_else(|e| fail("columns", &e))
            .iter()
            .map(|r| Column {
                name: r.get(0),
                sql_type: r.get(1),
                null: r.get::<String, _>(2) == "YES",
                default: rails_default(r.get(3)),
            })
            .collect(),
        }
    }

    /// `connection.columns(table).map(&:name)`.
    pub async fn column_names(&mut self, table: &str) -> Vec<String> {
        self.columns(table)
            .await
            .into_iter()
            .map(|c| c.name)
            .collect()
    }

    /// `connection.columns(table).find { |c| c.name == name }`.
    pub async fn column(&mut self, table: &str, name: &str) -> Option<Column> {
        self.columns(table)
            .await
            .into_iter()
            .find(|c| c.name == name)
    }

    /// `connection.indexes(table)`: secondary indexes, without the primary key's.
    ///
    /// # Panics
    /// When the catalog query fails.
    pub async fn indexes(&mut self, table: &str) -> Vec<Index> {
        match self {
            Self::Sqlite(c) => {
                let list = sqlx::query(
                    "SELECT name, \"unique\" FROM pragma_index_list(?) \
                     WHERE origin <> 'pk' AND name NOT LIKE 'sqlite\\_autoindex%' ESCAPE '\\' \
                     ORDER BY seq DESC",
                )
                .bind(table)
                .fetch_all(&mut *c)
                .await
                .unwrap_or_else(|e| fail("indexes", &e));
                let mut out = Vec::with_capacity(list.len());
                for r in list {
                    let name: String = r.get(0);
                    let columns = sqlx::query("SELECT name FROM pragma_index_info(?) ORDER BY seqno")
                        .bind(&name)
                        .fetch_all(&mut *c)
                        .await
                        .unwrap_or_else(|e| fail("index columns", &e))
                        .iter()
                        .map(|r| r.get::<String, _>(0))
                        .collect();
                    out.push(Index {
                        name,
                        columns,
                        unique: r.get::<i64, _>(1) != 0,
                    });
                }
                out
            }
            Self::Postgres(c) => sqlx::query(
                "SELECT i.relname::text, ix.indisunique, \
                 ARRAY(SELECT a.attname::text FROM unnest(ix.indkey::int2[]) WITH ORDINALITY k(n, o) \
                       JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.n ORDER BY k.o) \
                 FROM pg_index ix \
                 JOIN pg_class t ON t.oid = ix.indrelid \
                 JOIN pg_class i ON i.oid = ix.indexrelid \
                 JOIN pg_namespace n ON n.oid = t.relnamespace \
                 WHERE n.nspname = COALESCE($2, current_schema()::text) AND t.relname = $1 \
                 AND NOT ix.indisprimary \
                 ORDER BY i.relname",
            )
            .bind(table.split_once('.').map_or(table, |(_, t)| t))
            .bind(table.split_once('.').map(|(s, _)| s))
            .fetch_all(c)
            .await
            .unwrap_or_else(|e| fail("indexes", &e))
            .iter()
            .map(|r| Index {
                name: r.get(0),
                unique: r.get(1),
                columns: r.get(2),
            })
            .collect(),
        }
    }

    /// `connection.index_exists?(table, columns)`.
    pub async fn index_exists(&mut self, table: &str, columns: &[&str]) -> bool {
        self.indexes(table).await.iter().any(|i| {
            i.columns
                .iter()
                .map(String::as_str)
                .eq(columns.iter().copied())
        })
    }

    /// `connection.foreign_keys(table)` (single-column keys).
    ///
    /// # Panics
    /// When the catalog query fails.
    pub async fn foreign_keys(&mut self, table: &str) -> Vec<ForeignKey> {
        match self {
            Self::Sqlite(c) => sqlx::query(
                "SELECT \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?) ORDER BY id DESC",
            )
            .bind(table)
            .fetch_all(c)
            .await
            .unwrap_or_else(|e| fail("foreign keys", &e))
            .iter()
            .map(|r| ForeignKey {
                from_table: table.to_owned(),
                to_table: r.get(0),
                column: r.get(1),
                primary_key: r.get::<Option<String>, _>(2).unwrap_or_else(|| "id".to_owned()),
            })
            .collect(),
            Self::Postgres(c) => sqlx::query(
                "SELECT t.relname::text, r.relname::text, a.attname::text, ra.attname::text \
                 FROM pg_constraint k \
                 JOIN pg_class t ON t.oid = k.conrelid \
                 JOIN pg_class r ON r.oid = k.confrelid \
                 JOIN pg_namespace n ON n.oid = t.relnamespace \
                 JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = k.conkey[1] \
                 JOIN pg_attribute ra ON ra.attrelid = k.confrelid AND ra.attnum = k.confkey[1] \
                 WHERE k.contype = 'f' AND n.nspname = current_schema() AND t.relname = $1 \
                 ORDER BY k.conname",
            )
            .bind(table)
            .fetch_all(c)
            .await
            .unwrap_or_else(|e| fail("foreign keys", &e))
            .iter()
            .map(|r| ForeignKey {
                from_table: r.get(0),
                to_table: r.get(1),
                column: r.get(2),
                primary_key: r.get(3),
            })
            .collect(),
        }
    }

    /// `connection.table_exists?(table)`.
    ///
    /// # Panics
    /// When the catalog query fails.
    pub async fn table_exists(&mut self, table: &str) -> bool {
        let n: i64 = match self {
            Self::Sqlite(c) => {
                sqlx::query_scalar(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
                )
                .bind(table)
                .fetch_one(c)
                .await
            }
            Self::Postgres(c) => {
                // `schema.t` names its schema (Rails' `table_exists?("public.t")`).
                let (schema, name) = match table.split_once('.') {
                    Some((schema, name)) => (Some(schema), name),
                    None => (None, table),
                };
                // PostgreSQL cuts an identifier at 63 bytes, a quoted one included: a name given
                // longer (Rails' `table_exists?` compares it as the `name` type) is the cut one.
                let name = &name[..(0..=63.min(name.len()))
                    .rev()
                    .find(|&i| name.is_char_boundary(i))
                    .unwrap_or(0)];
                sqlx::query_scalar(
                    "SELECT count(*) FROM information_schema.tables \
                 WHERE table_schema = COALESCE($2, current_schema()) AND table_name = $1",
                )
                .bind(name)
                .bind(schema)
                .fetch_one(c)
                .await
            }
        }
        .unwrap_or_else(|e| fail("table_exists", &e));
        n > 0
    }
}
