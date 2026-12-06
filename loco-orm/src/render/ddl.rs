//! Renders `ast::ddl` into DDL text (SPEC §10.5). Tables, columns, renames and foreign
//! keys inside `CREATE TABLE` go through sea-query's schema builders; indexes, column
//! alterations, constraints added later, enums and views are written here directly.
//! Every statement is literal SQL with no binds, so `Migrator::plan` can print it.

use std::fmt::Write as _;

use sea_query as sq;
use sq::Alias;

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DdlOp, DefaultDef, FkAction, ForeignKeyDef,
    IndexDef, Precision, TableDef,
};
use crate::error::{Dialect, Error, Result};
use crate::types::Bind;

const MAX_NAME: usize = 63;
const SQLITE_TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S%.6f";
const SQLITE_TIME: &str = "%H:%M:%S%.6f";

const fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

/// A quoted identifier.
pub fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// A table name, quoted per part: `schema.t` is `"schema"."t"`.
pub fn quote_table(name: &str) -> String {
    name.split('.').map(quote).collect::<Vec<_>>().join(".")
}

/// A table name as sea-query takes it (`schema.t` is two parts).
fn table_ref(name: &str) -> sq::TableName {
    use sq::IntoIden;
    match name.split_once('.') {
        Some((schema, table)) => sq::TableName(
            Some(sq::SchemaName(None, Alias::new(schema).into_iden())),
            Alias::new(table).into_iden(),
        ),
        None => sq::TableName(None, Alias::new(name).into_iden()),
    }
}

fn quote_list(idents: &[String]) -> String {
    idents
        .iter()
        .map(|i| quote(i))
        .collect::<Vec<_>>()
        .join(", ")
}

fn text_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// An identifier no longer than 63 bytes: a longer one keeps its first 54 bytes and
/// gains `_` and eight hex digits of its FNV-1a hash (§10.3).
pub fn short_name(name: &str) -> String {
    if name.len() <= MAX_NAME {
        return name.to_owned();
    }
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let mut cut = 54;
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}_{hash:08x}", &name[..cut])
}

/// A value written into DDL (defaults, backfills).
pub fn literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    let sqlite = dialect == Dialect::Sqlite;
    Ok(match bind {
        Bind::Null(_) => "NULL".to_owned(),
        Bind::Bool(v) => match (sqlite, *v) {
            (true, true) => "1".to_owned(),
            (true, false) => "0".to_owned(),
            (false, true) => "TRUE".to_owned(),
            (false, false) => "FALSE".to_owned(),
        },
        Bind::I16(v) => v.to_string(),
        Bind::I32(v) => v.to_string(),
        Bind::I64(v) => v.to_string(),
        Bind::F32(v) if v.is_finite() => format!("{v:?}"),
        Bind::F64(v) if v.is_finite() => format!("{v:?}"),
        Bind::F32(_) | Bind::F64(_) => {
            return Err(unsupported("a non-finite float in DDL", dialect));
        }
        Bind::Decimal(v) if sqlite => text_literal(&v.to_string()),
        Bind::Decimal(v) => v.to_string(),
        Bind::Text(v) => text_literal(v),
        Bind::Bytes(v) => {
            let mut out = String::from(if sqlite { "X'" } else { "'\\x" });
            for b in v {
                let _ = write!(out, "{b:02x}");
            }
            out.push('\'');
            out
        }
        Bind::Timestamp(v) if sqlite => {
            text_literal(&v.naive_utc().format(SQLITE_TIMESTAMP).to_string())
        }
        Bind::Timestamp(v) => text_literal(&v.format("%Y-%m-%d %H:%M:%S%.6f+00").to_string()),
        Bind::NaiveDateTime(v) => text_literal(&v.format(SQLITE_TIMESTAMP).to_string()),
        Bind::Date(v) => text_literal(&v.format("%Y-%m-%d").to_string()),
        Bind::Time(v) => text_literal(&v.format(SQLITE_TIME).to_string()),
        Bind::Uuid(v) => text_literal(&v.hyphenated().to_string()),
        Bind::Json(v) => text_literal(&v.to_string()),
        Bind::Array(..) if sqlite => return Err(unsupported("array columns", dialect)),
        Bind::Array(_, items) => text_literal(&super::array_literal(items)?),
        Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
    })
}

fn default_sql(default: &DefaultDef, dialect: Dialect) -> Result<String> {
    Ok(match default {
        DefaultDef::Value(bind) => literal(bind, dialect)?,
        DefaultDef::Sql(sql) => format!("({sql})"),
    })
}

/// `base(n)`, or `base` with no digits.
fn with_digits(base: &str, digits: Option<u32>) -> String {
    digits.map_or_else(|| base.to_owned(), |n| format!("{base}({n})"))
}

/// The column type as the dialect spells it (§2.4). `precision` is the
/// fractional-second digits of a temporal type: timestamps default to six (as
/// Rails), `time` to six on PostgreSQL and to the bare type on SQLite.
pub fn type_sql(ty: &ColType, precision: Precision, dialect: Dialect) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    let digits = |default: Option<u32>| match precision {
        Precision::Default => default,
        Precision::Unset => None,
        Precision::Digits(n) => Some(n),
    };
    Ok(match ty {
        ColType::Boolean => "boolean".to_owned(),
        ColType::SmallInt | ColType::EnumInt(_) => "smallint".to_owned(),
        ColType::Integer => "integer".to_owned(),
        ColType::BigInt => "bigint".to_owned(),
        ColType::Float => "real".to_owned(),
        ColType::Double if pg => "double precision".to_owned(),
        ColType::Double => "double".to_owned(),
        ColType::Decimal(Some((p, s))) if pg => format!("numeric({p}, {s})"),
        ColType::Decimal(None) if pg => "numeric".to_owned(),
        ColType::Decimal(Some((p, s))) => format!("decimal({p}, {s})"),
        ColType::Decimal(None) => "decimal".to_owned(),
        ColType::String(Some(n)) => format!("varchar({n})"),
        ColType::Char(n) => format!("char({n})"),
        ColType::Binary if pg => "bytea".to_owned(),
        ColType::Binary => "blob".to_owned(),
        ColType::Date => "date".to_owned(),
        ColType::Time if pg => with_digits("time", digits(Some(6))),
        ColType::Time => with_digits("time", digits(None)),
        ColType::Timestamp if pg => {
            format!(
                "{} with time zone",
                with_digits("timestamp", digits(Some(6)))
            )
        }
        ColType::DateTime if pg => with_digits("timestamp", digits(Some(6))),
        // SQLite: the declared type Rails gives a datetime column (`datetime(6)`).
        ColType::Timestamp | ColType::DateTime => with_digits("datetime", digits(Some(6))),
        ColType::Uuid if pg => "uuid".to_owned(),
        ColType::Uuid => "char(36)".to_owned(),
        ColType::Json if pg => "jsonb".to_owned(),
        ColType::Json => "json".to_owned(),
        ColType::EnumNative { type_name, .. } if pg => quote(type_name),
        ColType::String(None) | ColType::EnumText(_) | ColType::EnumNative { .. } => {
            "varchar".to_owned()
        }
        ColType::Text => "text".to_owned(),
        ColType::Array(element) if pg => {
            format!("{}[]", type_sql(element, Precision::Default, dialect)?)
        }
        ColType::Array(_) => return Err(unsupported("array columns", dialect)),
    })
}

fn collation_sql(collation: &CollationDef, dialect: Dialect) -> Result<String> {
    Ok(match (collation, dialect) {
        (CollationDef::Binary, Dialect::Postgres) => "COLLATE \"C\"".to_owned(),
        (CollationDef::Binary, _) => "COLLATE BINARY".to_owned(),
        (CollationDef::NoCase, Dialect::Postgres) => {
            return Err(unsupported(
                "Collation::NoCase (use an expression index on lower(col))",
                dialect,
            ));
        }
        (CollationDef::NoCase, _) => "COLLATE NOCASE".to_owned(),
        (CollationDef::Named(name), _) => format!("COLLATE {}", quote(name)),
    })
}

/// The checks Loco derives from a column's type: enum membership on both dialects,
/// and on SQLite the range and length checks of §9.6.
fn derived_checks(table: &str, column: &ColumnDef, dialect: Dialect) -> Vec<String> {
    let name = quote(&column.name);
    let mut out = Vec::new();
    match &column.ty {
        ColType::EnumText(values) => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        ColType::EnumNative { values, .. } if dialect == Dialect::Sqlite => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        ColType::EnumInt(values) => {
            let list: Vec<String> = values.iter().map(ToString::to_string).collect();
            out.push(format!("CHECK ({name} IN ({}))", list.join(", ")));
        }
        _ => {}
    }
    if dialect == Dialect::Sqlite && !column.identity {
        let range = match column.ty {
            ColType::SmallInt => Some((i64::from(i16::MIN), i64::from(i16::MAX))),
            ColType::Integer => Some((i64::from(i32::MIN), i64::from(i32::MAX))),
            _ => None,
        };
        if let Some((low, high)) = range {
            let constraint = short_name(&format!("loco_range_{table}_{}", column.name));
            out.push(format!(
                "CONSTRAINT {} CHECK ({name} BETWEEN {low} AND {high})",
                quote(&constraint)
            ));
        }
        let limit = match column.ty {
            ColType::String(Some(n)) | ColType::Char(n) => Some(n),
            _ => None,
        };
        if let Some(n) = limit {
            let constraint = short_name(&format!("loco_len_{table}_{}", column.name));
            out.push(format!(
                "CONSTRAINT {} CHECK (length({name}) <= {n})",
                quote(&constraint)
            ));
        }
    }
    out
}

/// Everything after the type: nullability, default, keys, collation, checks.
fn column_spec(table: &str, column: &ColumnDef, dialect: Dialect) -> Result<String> {
    let mut parts: Vec<String> = Vec::new();
    if column.identity {
        if dialect == Dialect::Sqlite {
            parts.push("NOT NULL PRIMARY KEY AUTOINCREMENT".to_owned());
        } else {
            parts.push("NOT NULL GENERATED BY DEFAULT AS IDENTITY".to_owned());
            if column.primary_key {
                parts.push("PRIMARY KEY".to_owned());
            }
        }
        return Ok(parts.join(" "));
    }
    parts.push(if column.null { "NULL" } else { "NOT NULL" }.to_owned());
    if let Some(default) = &column.default {
        parts.push(format!("DEFAULT {}", default_sql(default, dialect)?));
    }
    if let Some(generated) = &column.generated {
        parts.push(format!("GENERATED ALWAYS AS ({generated}) STORED"));
    }
    if column.primary_key {
        parts.push("PRIMARY KEY".to_owned());
    }
    if column.unique {
        parts.push("UNIQUE".to_owned());
    }
    if let Some(collation) = &column.collation {
        parts.push(collation_sql(collation, dialect)?);
    }
    if let Some(check) = &column.check {
        parts.push(format!("CHECK ({check})"));
    }
    parts.extend(derived_checks(table, column, dialect));
    Ok(parts.join(" "))
}

fn column_type_sql(column: &ColumnDef, dialect: Dialect) -> Result<String> {
    if column.identity && dialect == Dialect::Sqlite {
        return Ok("integer".to_owned());
    }
    type_sql(&column.ty, column.precision, dialect)
}

fn sq_column(table: &str, column: &ColumnDef, dialect: Dialect) -> Result<sq::ColumnDef> {
    let ty = sq::ColumnType::custom(Alias::new(column_type_sql(column, dialect)?));
    let mut def = sq::ColumnDef::new_with_type(Alias::new(column.name.as_str()), ty);
    def.extra(column_spec(table, column, dialect)?);
    Ok(def)
}

const fn fk_action(action: FkAction) -> sq::ForeignKeyAction {
    match action {
        FkAction::Restrict => sq::ForeignKeyAction::Restrict,
        FkAction::Cascade => sq::ForeignKeyAction::Cascade,
        FkAction::SetNull => sq::ForeignKeyAction::SetNull,
        FkAction::NoAction => sq::ForeignKeyAction::NoAction,
        FkAction::SetDefault => sq::ForeignKeyAction::SetDefault,
    }
}

const fn fk_action_sql(action: FkAction) -> &'static str {
    match action {
        FkAction::Restrict => "RESTRICT",
        FkAction::Cascade => "CASCADE",
        FkAction::SetNull => "SET NULL",
        FkAction::NoAction => "NO ACTION",
        FkAction::SetDefault => "SET DEFAULT",
    }
}

fn build<S: sq::SchemaStatementBuilder>(statement: &S, dialect: Dialect) -> Result<String> {
    match dialect {
        Dialect::Postgres => Ok(statement.to_string(sq::PostgresQueryBuilder)),
        Dialect::Sqlite => Ok(statement.to_string(sq::SqliteQueryBuilder)),
        #[allow(unreachable_patterns)]
        _ => Err(unsupported("DDL", dialect)),
    }
}

/// `CREATE TABLE`, under `as_name` (the rebuild's `<table>__new`) when given.
fn create_table(def: &TableDef, as_name: &str, dialect: Dialect) -> Result<Vec<String>> {
    let mut create = sq::Table::create();
    create.table(table_ref(as_name));
    for column in &def.columns {
        create.col(sq_column(&def.name, column, dialect)?);
    }
    if !def.primary_key.is_empty() {
        let mut pk = sq::Index::create();
        for column in &def.primary_key {
            pk.col(Alias::new(column.as_str()));
        }
        create.primary_key(&mut pk);
    }
    let mut later = Vec::new();
    // Deferrable keys: sea-query's foreign key builder has no DEFERRABLE, so SQLite
    // gets the clause written into the statement and PostgreSQL an ALTER TABLE.
    let mut inline = Vec::new();
    for fk in &def.foreign_keys {
        if fk.deferrable && dialect == Dialect::Sqlite {
            inline.push(format!(
                "CONSTRAINT {} {}",
                quote(&fk.name),
                foreign_key_clause(fk, dialect)
            ));
            continue;
        }
        if fk.deferrable || (!fk.validate && dialect == Dialect::Postgres) {
            later.push(add_foreign_key(fk, dialect));
            continue;
        }
        // sea-query writes a foreign key's name between quotes without doubling an
        // embedded `"` (PANIC_AUDIT.md, silent mis-renders).
        if fk.name.contains('"') {
            return Err(unsupported(
                "a foreign key name containing a double quote",
                dialect,
            ));
        }
        let mut key = sq::ForeignKey::create();
        key.name(fk.name.as_str())
            .from_tbl(Alias::new(as_name))
            .to_tbl(table_ref(fk.ref_table.as_str()));
        for column in &fk.columns {
            key.from_col(Alias::new(column.as_str()));
        }
        for column in &fk.ref_columns {
            key.to_col(Alias::new(column.as_str()));
        }
        if let Some(action) = fk.on_delete {
            key.on_delete(fk_action(action));
        }
        if let Some(action) = fk.on_update {
            key.on_update(fk_action(action));
        }
        create.foreign_key(&mut key);
    }
    for check in &def.checks {
        create.check(sq::Check::named(
            Alias::new(check.name.as_str()),
            sq::Expr::cust(check.sql.clone()),
        ));
    }
    let mut statement = build(&create, dialect)?;
    if !inline.is_empty() {
        // sea-query ends `CREATE TABLE` with the closing parenthesis (no table
        // options are ever set here); the clauses go in front of it.
        let Some(body) = statement.strip_suffix(')') else {
            return Err(unsupported("a deferrable foreign key", dialect));
        };
        statement = format!("{}, {} )", body.trim_end(), inline.join(", "));
    }
    let mut out = vec![statement];
    out.extend(later);
    out.extend(comments(as_name, &def.columns, dialect));
    Ok(out)
}

fn comments(table: &str, columns: &[ColumnDef], dialect: Dialect) -> Vec<String> {
    if dialect != Dialect::Postgres {
        return Vec::new();
    }
    columns
        .iter()
        .filter_map(|c| {
            c.comment.as_ref().map(|text| {
                format!(
                    "COMMENT ON COLUMN {}.{} IS {}",
                    quote_table(table),
                    quote(&c.name),
                    text_literal(text)
                )
            })
        })
        .collect()
}

fn create_index(index: &IndexDef, dialect: Dialect) -> Result<String> {
    let pg = dialect == Dialect::Postgres;
    let mut sql = String::from("CREATE ");
    if index.unique {
        sql.push_str("UNIQUE ");
    }
    sql.push_str("INDEX ");
    if index.concurrently && pg {
        sql.push_str("CONCURRENTLY ");
    }
    let _ = write!(
        sql,
        "{} ON {}",
        quote(&index.name),
        quote_table(&index.table)
    );
    if let (Some(method), true) = (&index.using, pg) {
        let _ = write!(sql, " USING {method}");
    }
    if let Some(expression) = &index.expression {
        let _ = write!(sql, " ({expression})");
    } else {
        // `lengths` is never rendered: Rails uses it on MySQL only (D76.4).
        let columns: Vec<String> = index
            .columns
            .iter()
            .map(|c| {
                if index.desc.contains(c) {
                    format!("{} DESC", quote(c))
                } else {
                    quote(c)
                }
            })
            .collect();
        let _ = write!(sql, " ({})", columns.join(", "));
    }
    if index.nulls_not_distinct {
        if !pg {
            return Err(unsupported("nulls_not_distinct", dialect));
        }
        sql.push_str(" NULLS NOT DISTINCT");
    }
    if let Some(predicate) = &index.where_ {
        let _ = write!(sql, " WHERE {predicate}");
    }
    Ok(sql)
}

fn drop_index(index: &IndexDef, dialect: Dialect) -> String {
    if index.concurrently && dialect == Dialect::Postgres {
        format!("DROP INDEX CONCURRENTLY {}", quote(&index.name))
    } else {
        format!("DROP INDEX {}", quote(&index.name))
    }
}

/// `FOREIGN KEY (…) REFERENCES … [ON …] [DEFERRABLE INITIALLY …] [NOT VALID]`.
fn foreign_key_clause(fk: &ForeignKeyDef, dialect: Dialect) -> String {
    let mut sql = format!(
        "FOREIGN KEY ({}) REFERENCES {} ({})",
        quote_list(&fk.columns),
        quote_table(&fk.ref_table),
        quote_list(&fk.ref_columns)
    );
    if let Some(action) = fk.on_delete {
        let _ = write!(sql, " ON DELETE {}", fk_action_sql(action));
    }
    if let Some(action) = fk.on_update {
        let _ = write!(sql, " ON UPDATE {}", fk_action_sql(action));
    }
    if fk.deferrable {
        sql.push_str(if fk.immediate {
            " DEFERRABLE INITIALLY IMMEDIATE"
        } else {
            " DEFERRABLE INITIALLY DEFERRED"
        });
    }
    // SQLite has no unvalidated constraints; Rails ignores `validate: false` there.
    if !fk.validate && dialect == Dialect::Postgres {
        sql.push_str(" NOT VALID");
    }
    sql
}

fn add_foreign_key(fk: &ForeignKeyDef, dialect: Dialect) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} {}",
        quote_table(&fk.table),
        quote(&fk.name),
        foreign_key_clause(fk, dialect)
    )
}

fn add_check(table: &str, check: &CheckDef) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({})",
        quote_table(table),
        quote(&check.name),
        check.sql
    ) + if check.validate { "" } else { " NOT VALID" }
}

fn drop_constraint(table: &str, name: &str) -> String {
    format!(
        "ALTER TABLE {} DROP CONSTRAINT {}",
        quote_table(table),
        quote(name)
    )
}

fn alter(table: &str) -> sq::TableAlterStatement {
    let mut alter = sq::Table::alter();
    alter.table(table_ref(table));
    alter
}

fn pg_only(op: &'static str, dialect: Dialect) -> Result<()> {
    if dialect == Dialect::Postgres {
        Ok(())
    } else {
        // `migrate` turns these into a table rebuild on SQLite (§10.6).
        Err(unsupported(op, dialect))
    }
}

fn change_column(table: &str, column: &ColumnDef, dialect: Dialect) -> Result<Vec<String>> {
    pg_only("change_column without a rebuild", dialect)?;
    let t = quote_table(table);
    let c = quote(&column.name);
    let ty = type_sql(&column.ty, column.precision, dialect)?;
    let mut ty_clause = format!("ALTER TABLE {t} ALTER COLUMN {c} TYPE {ty}");
    if let Some(collation) = &column.collation {
        let _ = write!(ty_clause, " {}", collation_sql(collation, dialect)?);
    }
    let _ = write!(ty_clause, " USING {c}::{ty}");
    let mut out = vec![ty_clause];
    out.push(format!(
        "ALTER TABLE {t} ALTER COLUMN {c} {}",
        if column.null {
            "DROP NOT NULL"
        } else {
            "SET NOT NULL"
        }
    ));
    out.push(match &column.default {
        Some(default) => format!(
            "ALTER TABLE {t} ALTER COLUMN {c} SET DEFAULT {}",
            default_sql(default, dialect)?
        ),
        None => format!("ALTER TABLE {t} ALTER COLUMN {c} DROP DEFAULT"),
    });
    out.extend(comments(table, std::slice::from_ref(column), dialect));
    Ok(out)
}

fn rebuild(
    def: &TableDef,
    indexes: &[IndexDef],
    copy: &[String],
    dialect: Dialect,
) -> Result<Vec<String>> {
    let temp = format!("{}__new", def.name);
    let mut out = create_table(def, &temp, dialect)?;
    if !copy.is_empty() {
        let list: Vec<String> = copy.iter().map(|name| quote(name)).collect();
        let list = list.join(", ");
        out.push(format!(
            "INSERT INTO {} ({list}) SELECT {list} FROM {}",
            quote(&temp),
            quote(&def.name)
        ));
    }
    out.push(build(
        sq::Table::drop().table(Alias::new(def.name.as_str())),
        dialect,
    )?);
    out.push(build(
        sq::Table::rename().table(Alias::new(temp.as_str()), Alias::new(def.name.as_str())),
        dialect,
    )?);
    for index in indexes {
        out.push(create_index(index, dialect)?);
    }
    Ok(out)
}

/// The statements for one operation.
// One arm per operation, so the table reads like SPEC §10.2.
#[allow(clippy::too_many_lines)]
pub fn render(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    let pg = dialect == Dialect::Postgres;
    Ok(match op {
        DdlOp::CreateTable { def, indexes } => {
            let mut out = create_table(def, &def.name, dialect)?;
            for index in indexes {
                out.push(create_index(index, dialect)?);
            }
            out
        }
        DdlOp::DropTable { name } => {
            vec![build(
                sq::Table::drop().table(table_ref(name.as_str())),
                dialect,
            )?]
        }
        DdlOp::RenameTable { from, to } => vec![build(
            sq::Table::rename().table(Alias::new(from.as_str()), Alias::new(to.as_str())),
            dialect,
        )?],
        DdlOp::AddColumn { table, column } => {
            let mut out = vec![build(
                alter(table).add_column(sq_column(table, column, dialect)?),
                dialect,
            )?];
            out.extend(comments(table, std::slice::from_ref(column), dialect));
            out
        }
        DdlOp::RemoveColumn { table, name } => vec![build(
            alter(table).drop_column(Alias::new(name.as_str())),
            dialect,
        )?],
        DdlOp::RenameColumn { table, from, to } => vec![build(
            alter(table).rename_column(Alias::new(from.as_str()), Alias::new(to.as_str())),
            dialect,
        )?],
        DdlOp::ChangeColumn { table, column } => change_column(table, column, dialect)?,
        DdlOp::ChangeNull {
            table,
            column,
            null,
        } => {
            pg_only("change_null without a rebuild", dialect)?;
            vec![format!(
                "ALTER TABLE {} ALTER COLUMN {} {}",
                quote_table(table),
                quote(column),
                if *null {
                    "DROP NOT NULL"
                } else {
                    "SET NOT NULL"
                }
            )]
        }
        DdlOp::ChangeDefault { table, column, to } => {
            pg_only("change_default without a rebuild", dialect)?;
            vec![match to {
                Some(default) => format!(
                    "ALTER TABLE {} ALTER COLUMN {} SET DEFAULT {}",
                    quote_table(table),
                    quote(column),
                    default_sql(default, dialect)?
                ),
                None => format!(
                    "ALTER TABLE {} ALTER COLUMN {} DROP DEFAULT",
                    quote_table(table),
                    quote(column)
                ),
            }]
        }
        DdlOp::Backfill {
            table,
            column,
            value,
        } => vec![format!(
            "UPDATE {} SET {c} = {} WHERE {c} IS NULL",
            quote_table(table),
            literal(value, dialect)?,
            c = quote(column)
        )],
        DdlOp::AddIndex(index) => vec![create_index(index, dialect)?],
        DdlOp::RemoveIndex(index) => vec![drop_index(index, dialect)],
        DdlOp::RenameIndex { from, to } if pg => vec![format!(
            "ALTER INDEX {} RENAME TO {}",
            quote(from),
            quote(&to.name)
        )],
        DdlOp::RenameIndex { from, to } => vec![
            format!("DROP INDEX {}", quote(from)),
            create_index(to, dialect)?,
        ],
        DdlOp::AddForeignKey(fk) => {
            pg_only("add_foreign_key without a rebuild", dialect)?;
            vec![add_foreign_key(fk, dialect)]
        }
        DdlOp::RemoveForeignKey(fk) => {
            pg_only("remove_foreign_key without a rebuild", dialect)?;
            vec![drop_constraint(&fk.table, &fk.name)]
        }
        DdlOp::AddCheck { table, check } => {
            pg_only("add_check without a rebuild", dialect)?;
            vec![add_check(table, check)]
        }
        DdlOp::RemoveCheck { table, check } => {
            pg_only("remove_check without a rebuild", dialect)?;
            vec![drop_constraint(table, &check.name)]
        }
        DdlOp::ValidateCheck { table, name } => {
            pg_only("validate_check", dialect)?;
            vec![format!(
                "ALTER TABLE {} VALIDATE CONSTRAINT {}",
                quote_table(table),
                quote(name)
            )]
        }
        DdlOp::CreateEnum { name, values } if pg => {
            let list: Vec<String> = values.iter().map(|v| text_literal(v)).collect();
            vec![format!(
                "CREATE TYPE {} AS ENUM ({})",
                quote(name),
                list.join(", ")
            )]
        }
        DdlOp::DropEnum { name } if pg => vec![format!("DROP TYPE {}", quote(name))],
        DdlOp::AddEnumValue { name, value } if pg => vec![format!(
            "ALTER TYPE {} ADD VALUE {}",
            quote(name),
            text_literal(value)
        )],
        // SQLite has no enum types: `enum_native` columns carry a CHECK instead.
        DdlOp::CreateEnum { .. } | DdlOp::DropEnum { .. } | DdlOp::AddEnumValue { .. } => {
            Vec::new()
        }
        DdlOp::CreateView { name, sql } => {
            vec![format!("CREATE VIEW {} AS {sql}", quote(name))]
        }
        DdlOp::DropView { name } => vec![format!("DROP VIEW {}", quote(name))],
        DdlOp::Execute(sql) => vec![sql.clone()],
        DdlOp::Rebuild { def, indexes, copy } => rebuild(def, indexes, copy, dialect)?,
    })
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::ast::ddl::{
        CheckDef, ColType, ColumnDef, DdlOp, FkAction, ForeignKeyDef, IndexDef, TableDef,
    };
    use crate::error::{Dialect, Error};

    fn fk(name: &str) -> ForeignKeyDef {
        ForeignKeyDef {
            name: name.to_owned(),
            table: "posts".to_owned(),
            columns: vec!["user_id".to_owned()],
            ref_table: "users".to_owned(),
            ref_columns: vec!["id".to_owned()],
            on_delete: Some(FkAction::Cascade),
            on_update: None,
            deferrable: false,
            immediate: false,
            validate: true,
            if_exists: false,
            undo: false,
            any_column: false,
        }
    }

    fn posts(fk_name: &str) -> TableDef {
        let mut id = ColumnDef::new("id", ColType::BigInt);
        id.identity = true;
        id.primary_key = true;
        TableDef {
            name: "posts".to_owned(),
            columns: vec![id, ColumnDef::new("user_id", ColType::BigInt)],
            primary_key: Vec::new(),
            foreign_keys: vec![fk(fk_name)],
            checks: vec![CheckDef {
                validate: true,
                name: "posts_ck".to_owned(),
                sql: "user_id > 0".to_owned(),
                if_exists: false,
                undo: false,
            }],
        }
    }

    fn tags() -> TableDef {
        TableDef {
            name: "tags".to_owned(),
            columns: vec![
                ColumnDef::new("post_id", ColType::BigInt),
                ColumnDef::new("tag", ColType::Text),
            ],
            primary_key: vec!["post_id".to_owned(), "tag".to_owned()],
            foreign_keys: Vec::new(),
            checks: Vec::new(),
        }
    }

    /// Every op that reaches a sea-query schema builder (`PANIC_AUDIT.md`, U4), on
    /// both dialects: one alter option per `ALTER TABLE`, unaliased table refs,
    /// `Custom` column types, foreign keys only inside `CREATE TABLE`.
    #[test]
    fn sea_query_ddl_paths_render_on_both_dialects() {
        let index = IndexDef {
            name: "tags_tag".to_owned(),
            table: "tags".to_owned(),
            columns: vec!["tag".to_owned()],
            expression: None,
            unique: false,
            where_: None,
            nulls_not_distinct: false,
            concurrently: false,
            using: None,
            desc: Vec::new(),
            lengths: Vec::new(),
            if_exists: false,
            undo: false,
        };
        let ops = [
            DdlOp::CreateTable {
                def: posts("posts_user_fk"),
                indexes: Vec::new(),
            },
            DdlOp::CreateTable {
                def: tags(),
                indexes: vec![index.clone()],
            },
            DdlOp::DropTable {
                name: "tags".to_owned(),
            },
            DdlOp::RenameTable {
                from: "tags".to_owned(),
                to: "labels".to_owned(),
            },
            DdlOp::AddColumn {
                table: "posts".to_owned(),
                column: ColumnDef::new("title", ColType::String(Some(80))),
            },
            DdlOp::RemoveColumn {
                table: "posts".to_owned(),
                name: "title".to_owned(),
            },
            DdlOp::RenameColumn {
                table: "posts".to_owned(),
                from: "title".to_owned(),
                to: "name".to_owned(),
            },
            DdlOp::Rebuild {
                def: tags(),
                indexes: vec![index],
                copy: vec!["post_id".to_owned(), "tag".to_owned()],
            },
        ];
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            for op in &ops {
                let sql = render(op, dialect);
                assert!(sql.is_ok(), "{op:?} on {dialect:?}: {sql:?}");
            }
        }
    }

    #[test]
    fn foreign_key_name_with_a_quote_is_a_capability_check() {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let op = DdlOp::CreateTable {
                def: posts("bad\"name"),
                indexes: Vec::new(),
            };
            assert!(matches!(
                render(&op, dialect),
                Err(Error::Unsupported { .. })
            ));
        }
    }

    /// sea-query's SQLite builder omits `CONSTRAINT "<name>"` before an inline
    /// foreign key (PostgreSQL keeps it). Accepted: SQLite never reports FK names,
    /// the catalog keeps them, and removing one on SQLite is a rebuild (§10.6).
    #[test]
    fn sqlite_inline_foreign_key_name_is_dropped() {
        let op = DdlOp::CreateTable {
            def: posts("posts_user_fk"),
            indexes: Vec::new(),
        };
        let sqlite = render(&op, Dialect::Sqlite).unwrap_or_default().join(";");
        let pg = render(&op, Dialect::Postgres).unwrap_or_default().join(";");
        assert!(sqlite
            .contains(r#"FOREIGN KEY ("user_id") REFERENCES "users" ("id") ON DELETE CASCADE"#));
        assert!(!sqlite.contains("posts_user_fk"), "{sqlite}");
        assert!(
            pg.contains(r#"CONSTRAINT "posts_user_fk" FOREIGN KEY"#),
            "{pg}"
        );
        assert!(sqlite.contains(r#"CONSTRAINT "posts_ck" CHECK (user_id > 0)"#));
        assert!(pg.contains(r#"CONSTRAINT "posts_ck" CHECK (user_id > 0)"#));
    }
}
