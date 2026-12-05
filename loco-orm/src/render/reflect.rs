//! The catalog queries behind the schema dump (SPEC §10.9): one statement per kind of
//! object, each ordered so the dump is deterministic. The text is plain SQL; the rows
//! are read by position in `migrate::dump`.

use crate::error::Dialect;

/// Which catalog object a statement reads.
#[derive(Clone, Copy, Debug)]
pub enum Reflect {
    /// `(table, comment)`.
    Tables,
    /// PostgreSQL: `(table, column, type, not_null, default, identity, generated, comment)`.
    /// SQLite: `(table, column, type, not_null, default, pk_position, hidden)`.
    Columns,
    /// PostgreSQL only: `(extension)`.
    Extensions,
    /// PostgreSQL only: `(type, labels[])`.
    Enums,
    /// PostgreSQL: `(table, name, unique, method, predicate, parts[], options, nulls_not_distinct)`.
    /// SQLite: `(table, name, unique, partial, origin, column, desc)` with one row per key
    /// column in key order; `column` is `NULL` for an expression.
    Indexes,
    /// PostgreSQL: `(table, name, ref_table, on_update, on_delete, deferrable, deferred,
    /// validated, columns[], ref_columns[])`.
    /// SQLite: `(table, id, seq, ref_table, from, to, on_update, on_delete)`.
    ForeignKeys,
    /// PostgreSQL only: `(table, columns[])` of each primary key.
    PrimaryKeys,
    /// PostgreSQL only: `(table, name, definition)` of `CHECK` constraints.
    Checks,
    /// PostgreSQL only: `(table, name, deferrable, deferred, nulls_not_distinct, columns[])`.
    UniqueConstraints,
    /// PostgreSQL only: `(table, name, definition, deferrable, deferred)`.
    Exclusions,
    /// `(sql)` of every table, SQLite only: constraint names, checks and deferral live
    /// in the text.
    TableSql,
    /// SQLite only, one per index: `(sql)`.
    IndexSql,
}

/// The statement for `what`; `None` when the dialect has no such object.
#[must_use]
pub const fn statement(dialect: Dialect, what: Reflect) -> Option<&'static str> {
    match dialect {
        Dialect::Postgres => postgres(what),
        _ => sqlite(what),
    }
}

const fn postgres(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Tables => {
            "SELECT c.relname::text, obj_description(c.oid, 'pg_class')::text \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p') \
             ORDER BY c.relname"
        }
        Reflect::Columns => {
            "SELECT c.relname::text, a.attname::text, format_type(a.atttypid, a.atttypmod)::text, \
                    a.attnotnull::int::int8, pg_get_expr(d.adbin, d.adrelid)::text, a.attidentity::text, \
                    a.attgenerated::text, col_description(c.oid, a.attnum)::text \
             FROM pg_attribute a \
             JOIN pg_class c ON c.oid = a.attrelid \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             WHERE n.nspname = current_schema() AND c.relkind IN ('r', 'p') \
               AND a.attnum > 0 AND NOT a.attisdropped \
             ORDER BY c.relname, a.attnum"
        }
        Reflect::Extensions => {
            "SELECT extname::text FROM pg_extension WHERE extname <> 'plpgsql' ORDER BY extname"
        }
        Reflect::Enums => {
            "SELECT t.typname::text, \
                    array(SELECT e.enumlabel::text FROM pg_enum e WHERE e.enumtypid = t.oid \
                          ORDER BY e.enumsortorder) \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             WHERE t.typtype = 'e' AND n.nspname = current_schema() ORDER BY t.typname"
        }
        Reflect::Indexes => {
            "SELECT t.relname::text, i.relname::text, ix.indisunique::int::int8, am.amname::text, \
                    pg_get_expr(ix.indpred, ix.indrelid)::text, \
                    array(SELECT pg_get_indexdef(ix.indexrelid, k + 1, true)::text \
                          FROM generate_series(0, ix.indnkeyatts - 1) k ORDER BY k), \
                    ix.indoption::text, (to_jsonb(ix) ->> 'indnullsnotdistinct') \
             FROM pg_index ix \
             JOIN pg_class i ON i.oid = ix.indexrelid \
             JOIN pg_class t ON t.oid = ix.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_am am ON am.oid = i.relam \
             WHERE n.nspname = current_schema() AND NOT ix.indisprimary AND t.relkind IN ('r', 'p') \
               AND NOT EXISTS (SELECT 1 FROM pg_constraint con \
                               WHERE con.conindid = ix.indexrelid AND con.contype IN ('u', 'x')) \
             ORDER BY t.relname, i.relname"
        }
        Reflect::ForeignKeys => {
            "SELECT t.relname::text, con.conname::text, rt.relname::text, con.confupdtype::text, \
                    con.confdeltype::text, con.condeferrable::int::int8, con.condeferred::int::int8, \
                    con.convalidated::int::int8, \
                    array(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord), \
                    array(SELECT a.attname::text FROM unnest(con.confkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord) \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_class rt ON rt.oid = con.confrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'f' AND n.nspname = current_schema() \
             ORDER BY t.relname, con.conname"
        }
        Reflect::Checks => {
            "SELECT t.relname::text, con.conname::text, pg_get_constraintdef(con.oid)::text \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'c' AND n.nspname = current_schema() \
             ORDER BY t.relname, con.conname"
        }
        Reflect::UniqueConstraints => {
            "SELECT t.relname::text, con.conname::text, con.condeferrable::int::int8, con.condeferred::int::int8, \
                    (to_jsonb(ix) ->> 'indnullsnotdistinct'), \
                    array(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord) \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_index ix ON ix.indexrelid = con.conindid \
             WHERE con.contype = 'u' AND n.nspname = current_schema() \
             ORDER BY t.relname, con.conname"
        }
        Reflect::Exclusions => {
            "SELECT t.relname::text, con.conname::text, pg_get_constraintdef(con.oid)::text, \
                    con.condeferrable::int::int8, con.condeferred::int::int8 \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'x' AND n.nspname = current_schema() \
             ORDER BY t.relname, con.conname"
        }
        Reflect::PrimaryKeys => {
            "SELECT t.relname::text, \
                    array(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord) \
             FROM pg_constraint con JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'p' AND n.nspname = current_schema()"
        }
        Reflect::TableSql | Reflect::IndexSql => return None,
    })
}

const fn sqlite(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Tables => {
            "SELECT name, NULL FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name"
        }
        Reflect::Columns => {
            "SELECT m.name, p.name, p.type, p.\"notnull\", p.dflt_value, p.pk, p.hidden \
             FROM sqlite_master m, pragma_table_xinfo(m.name) p \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
             ORDER BY m.name, p.cid"
        }
        Reflect::Indexes => {
            "SELECT m.name, l.name, l.\"unique\", l.partial, l.origin, x.name, x.\"desc\" \
             FROM sqlite_master m, pragma_index_list(m.name) l, pragma_index_xinfo(l.name) x \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND x.key = 1 \
             ORDER BY m.name, l.name, x.seqno"
        }
        Reflect::ForeignKeys => {
            "SELECT m.name, f.id, f.seq, f.\"table\", f.\"from\", f.\"to\", f.on_update, f.on_delete \
             FROM sqlite_master m, pragma_foreign_key_list(m.name) f \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
             ORDER BY m.name, f.id, f.seq"
        }
        Reflect::TableSql => {
            "SELECT name, sql FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name"
        }
        Reflect::IndexSql => {
            "SELECT name, sql FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL \
             ORDER BY name"
        }
        Reflect::PrimaryKeys
        | Reflect::Extensions
        | Reflect::Enums
        | Reflect::Checks
        | Reflect::UniqueConstraints
        | Reflect::Exclusions => return None,
    })
}

/// The statement behind a dump's version list.
#[must_use]
pub const fn versions() -> &'static str {
    "SELECT CAST(version AS text) FROM schema_migrations ORDER BY version DESC"
}
