//! Extra raw catalog reads for the migrations ports (D66.1): foreign-key
//! actions and names, check constraints. They match on the
//! [`Catalog`] connections directly, like `catalog.rs`, and never go through
//! the ORM under test.
use loco_orm_conformance::catalog::Catalog;
use loco_orm_conformance::mig::Mig;
use sqlx::Row as _;

/// One foreign key with the attributes `ForeignKeyDefinition` carries.
#[derive(Clone, Debug)]
pub struct Fk {
    /// The table the catalog attaches the key to.
    pub from_table: String,
    pub name: String,
    pub column: String,
    pub to_table: String,
    pub primary_key: String,
    /// `fk.on_delete`: `restrict`, `cascade`, `nullify`, or `None` for NO ACTION.
    pub on_delete: Option<String>,
    pub on_update: Option<String>,
    /// `fk.deferrable`: `None` (not deferrable), `immediate` or `deferred`.
    pub deferrable: Option<String>,
}

fn action(raw: &str) -> Option<String> {
    match raw.to_ascii_uppercase().as_str() {
        "RESTRICT" => Some("restrict".to_owned()),
        "CASCADE" => Some("cascade".to_owned()),
        "SET NULL" => Some("nullify".to_owned()),
        "SET DEFAULT" => Some("set_default".to_owned()),
        _ => None,
    }
}

fn pg_action(code: &str) -> Option<String> {
    match code {
        "r" => Some("restrict".to_owned()),
        "c" => Some("cascade".to_owned()),
        "n" => Some("nullify".to_owned()),
        "d" => Some("set_default".to_owned()),
        _ => None,
    }
}

/// `connection.foreign_keys(table)` with names, actions and deferrability.
///
/// # Panics
/// When the catalog query fails.
pub async fn foreign_keys(m: &mut Mig, table: &str) -> Vec<Fk> {
    match m.catalog() {
        Catalog::Sqlite(c) => {
            let row: Option<(String, String)> = sqlx::query_as(
                "SELECT tbl_name, sql FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_optional(&mut *c)
            .await
            .unwrap_or_else(|e| panic!("catx: table sql: {e}"));
            let (owner, sql) = row.unwrap_or_default();
            let sql = sql.to_ascii_uppercase();
            sqlx::query(
                "SELECT \"table\", \"from\", \"to\", on_update, on_delete \
                 FROM pragma_foreign_key_list(?) ORDER BY id DESC",
            )
            .bind(table)
            .fetch_all(&mut *c)
            .await
            .unwrap_or_else(|e| panic!("catx: foreign keys: {e}"))
            .iter()
            .map(|r| {
                let deferrable = if sql.contains("NOT DEFERRABLE") || !sql.contains("DEFERRABLE") {
                    None
                } else if sql.contains("INITIALLY DEFERRED") {
                    Some("deferred".to_owned())
                } else {
                    Some("immediate".to_owned())
                };
                Fk {
                    from_table: owner.clone(),
                    name: String::new(),
                    column: r.get(1),
                    to_table: r.get(0),
                    primary_key: r
                        .get::<Option<String>, _>(2)
                        .unwrap_or_else(|| "id".to_owned()),
                    on_delete: action(&r.get::<String, _>(4)),
                    on_update: action(&r.get::<String, _>(3)),
                    deferrable,
                }
            })
            .collect()
        }
        Catalog::Postgres(c) => sqlx::query(
            "SELECT k.conname::text, a.attname::text, r.relname::text, ra.attname::text, \
                    k.confdeltype::text, k.confupdtype::text, k.condeferrable, k.condeferred, t.relname::text \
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
        .unwrap_or_else(|e| panic!("catx: foreign keys: {e}"))
        .iter()
        .map(|r| {
            let deferrable = if r.get::<bool, _>(6) {
                Some(
                    if r.get::<bool, _>(7) {
                        "deferred"
                    } else {
                        "immediate"
                    }
                    .to_owned(),
                )
            } else {
                None
            };
            Fk {
                from_table: r.get(8),
                name: r.get(0),
                column: r.get(1),
                to_table: r.get(2),
                primary_key: r.get(3),
                on_delete: pg_action(&r.get::<String, _>(4)),
                on_update: pg_action(&r.get::<String, _>(5)),
                deferrable,
            }
        })
        .collect(),
    }
}

/// A check constraint: `connection.check_constraints(table)`.
#[derive(Clone, Debug)]
pub struct Check {
    /// The table the catalog attaches the constraint to.
    pub table: String,
    pub name: String,
    /// The constraint's SQL as the catalog reports it, with parentheses and
    /// whitespace as stored.
    pub expression: String,
}

/// `connection.check_constraints(table)`.
///
/// # Panics
/// When the catalog query fails.
pub async fn check_constraints(m: &mut Mig, table: &str) -> Vec<Check> {
    match m.catalog() {
        Catalog::Sqlite(c) => {
            let row: Option<(String, String)> = sqlx::query_as(
                "SELECT tbl_name, sql FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_optional(c)
            .await
            .unwrap_or_else(|e| panic!("catx: table sql: {e}"));
            let (owner, sql) = row.unwrap_or_default();
            parse_sqlite_checks(&sql)
                .into_iter()
                .map(|k| Check {
                    table: owner.clone(),
                    ..k
                })
                .collect()
        }
        Catalog::Postgres(c) => sqlx::query(
            "SELECT k.conname::text, pg_get_constraintdef(k.oid), t.relname::text \
             FROM pg_constraint k JOIN pg_class t ON t.oid = k.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE k.contype = 'c' AND n.nspname = current_schema() AND t.relname = $1 \
             ORDER BY k.conname",
        )
        .bind(table)
        .fetch_all(c)
        .await
        .unwrap_or_else(|e| panic!("catx: check constraints: {e}"))
        .iter()
        .map(|r| {
            let def: String = r.get(1);
            let body = def
                .strip_prefix("CHECK ")
                .unwrap_or(&def)
                .trim_end_matches(" NOT VALID")
                .to_owned();
            Check {
                table: r.get(2),
                name: r.get(0),
                expression: strip_outer_parens(&body),
            }
        })
        .collect(),
    }
}

fn strip_outer_parens(s: &str) -> String {
    let mut s = s.trim();
    while s.starts_with('(') && s.ends_with(')') {
        let mut depth = 0_i32;
        let mut closes_at_end = true;
        for (i, ch) in s.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 && i != s.len() - 1 {
                        closes_at_end = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if !closes_at_end {
            break;
        }
        s = s[1..s.len() - 1].trim();
    }
    s.to_owned()
}

/// `CONSTRAINT "name" CHECK (expr)` clauses of a `CREATE TABLE` statement.
fn parse_sqlite_checks(sql: &str) -> Vec<Check> {
    let mut out = Vec::new();
    let upper = sql.to_ascii_uppercase();
    let mut from = 0;
    while let Some(at) = upper[from..].find("CONSTRAINT ") {
        let start = from + at + "CONSTRAINT ".len();
        let rest = &sql[start..];
        let Some(check_at) = upper[start..].find(" CHECK") else {
            break;
        };
        let name = rest[..check_at].trim().trim_matches('"').to_owned();
        let after = &sql[start + check_at + " CHECK".len()..];
        let Some(open) = after.find('(') else { break };
        let mut depth = 0_i32;
        let mut end = None;
        for (i, ch) in after[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        out.push(Check {
            table: String::new(),
            name,
            expression: after[open + 1..end].trim().to_owned(),
        });
        from = start + check_at + " CHECK".len() + end;
    }
    out
}

/// `index.nulls_not_distinct` of the first index whose leading column is
/// `column` (PostgreSQL 15); `None` when there is no such index or on SQLite.
///
/// # Panics
/// When the catalog query fails.
pub async fn nulls_not_distinct(m: &mut Mig, table: &str, column: &str) -> Option<bool> {
    match m.catalog() {
        Catalog::Sqlite(_) => None,
        Catalog::Postgres(c) => sqlx::query_scalar(
            "SELECT i.indnullsnotdistinct FROM pg_index i \
             JOIN pg_class t ON t.oid = i.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = i.indkey[0] \
             WHERE n.nspname = current_schema() AND t.relname = $1 AND a.attname = $2 \
             AND NOT i.indisprimary LIMIT 1",
        )
        .bind(table)
        .bind(column)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("catx: nulls_not_distinct: {e}")),
    }
}

/// `connection.foreign_keys(table).map(&:column)` with every column of a
/// composite key, in key order.
///
/// # Panics
/// When the catalog query fails.
pub async fn foreign_key_columns(m: &mut Mig, table: &str) -> Vec<Vec<String>> {
    match m.catalog() {
        Catalog::Sqlite(c) => {
            let rows: Vec<(i64, String)> = sqlx::query_as(
                "SELECT id, \"from\" FROM pragma_foreign_key_list(?) ORDER BY id, seq",
            )
            .bind(table)
            .fetch_all(&mut *c)
            .await
            .unwrap_or_else(|e| panic!("catx: foreign key columns: {e}"));
            let mut keys: Vec<(i64, Vec<String>)> = Vec::new();
            for (id, column) in rows {
                match keys.last_mut() {
                    Some((last, columns)) if *last == id => columns.push(column),
                    _ => keys.push((id, vec![column])),
                }
            }
            keys.into_iter().map(|k| k.1).collect()
        }
        Catalog::Postgres(c) => sqlx::query(
            "SELECT ARRAY(SELECT a.attname::text FROM unnest(k.conkey) WITH ORDINALITY AS u(n, i) \
                          JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = u.n \
                          ORDER BY u.i) \
             FROM pg_constraint k \
             JOIN pg_class t ON t.oid = k.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE k.contype = 'f' AND n.nspname = current_schema() AND t.relname = $1 \
             ORDER BY k.conname",
        )
        .bind(table)
        .fetch_all(c)
        .await
        .unwrap_or_else(|e| panic!("catx: foreign key columns: {e}"))
        .iter()
        .map(|r| r.get::<Vec<String>, _>(0))
        .collect(),
    }
}

/// `connection.indexes(table).find { |i| i.name == name }.where`: the partial index's
/// predicate; `None` when the index is not there or has none.
///
/// # Panics
/// When the catalog query fails.
pub async fn index_where(m: &mut Mig, table: &str, name: &str) -> Option<String> {
    match m.catalog() {
        Catalog::Sqlite(c) => {
            let sql: Option<String> = sqlx::query_scalar(
                "SELECT sql FROM sqlite_master WHERE type = 'index' AND tbl_name = ? AND name = ?",
            )
            .bind(table)
            .bind(name)
            .fetch_optional(c)
            .await
            .unwrap_or_else(|e| panic!("catx: index_where: {e}"));
            sql.and_then(|sql| sql.split_once(" WHERE ").map(|(_, w)| w.to_owned()))
        }
        Catalog::Postgres(c) => sqlx::query_scalar(
            "SELECT pg_get_expr(i.indpred, i.indrelid) FROM pg_index i \
             JOIN pg_class t ON t.oid = i.indrelid \
             JOIN pg_class x ON x.oid = i.indexrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE n.nspname = current_schema() AND t.relname = $1 AND x.relname = $2",
        )
        .bind(table)
        .bind(name)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("catx: index_where: {e}"))
        .flatten(),
    }
}

/// `connection.extension_available?(name)` (PostgreSQL; `false` elsewhere).
///
/// # Panics
/// When the catalog query fails.
pub async fn extension_available(m: &mut Mig, name: &str) -> bool {
    match m.catalog() {
        Catalog::Sqlite(_) => false,
        Catalog::Postgres(c) => sqlx::query_scalar::<_, bool>(
            "SELECT true FROM pg_available_extensions WHERE name = $1",
        )
        .bind(name)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("catx: extension_available: {e}"))
        .unwrap_or(false),
    }
}

/// `connection.extension_enabled?(name)` (PostgreSQL; `false` elsewhere).
///
/// # Panics
/// When the catalog query fails.
pub async fn extension_enabled(m: &mut Mig, name: &str) -> bool {
    match m.catalog() {
        Catalog::Sqlite(_) => false,
        Catalog::Postgres(c) => sqlx::query_scalar::<_, bool>(
            "SELECT installed_version IS NOT NULL FROM pg_available_extensions WHERE name = $1",
        )
        .bind(name)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("catx: extension_enabled: {e}"))
        .unwrap_or(false),
    }
}
