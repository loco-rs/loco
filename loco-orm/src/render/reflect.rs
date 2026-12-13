//! The catalog queries behind `db.schema()` and the schema dump (SPEC §10.7, §10.9, D160):
//! one statement per (dialect, kind of object). Every whole-schema read takes an optional
//! table filter as its first bind (`$1 IS NULL OR table = $1`), so the dump (`NULL`) and
//! `db.schema().table(t)` (the name) send the same text. Each is ordered so the result is
//! deterministic. The text is plain SQL; the rows are read by position in
//! `migrate::reflect`.

use crate::error::Dialect;

/// Which catalog object a statement reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reflect {
    /// `(table, comment, options)`. Bind: the optional table filter.
    Tables,
    /// `(view)`, no bind.
    Views,
    /// PostgreSQL: `(table, column, type, not_null, default, identity, generated, comment,
    /// primary_key)`. SQLite: `(table, column, type, not_null, default, pk_position, hidden, pk_columns, table_sql)`.
    /// Bind: the optional table filter. Views are listed too.
    Columns,
    /// `Columns` for one column. Binds: the table, then the column.
    OneColumn,
    /// PostgreSQL: `(table, name, unique, method, predicate, parts[], options,
    /// nulls_not_distinct, comment, has_expression, .., valid)`.
    /// SQLite: `(table, name, unique, partial, origin, column, desc, index_sql)` with one row
    /// per key column in key order; `column` is `NULL` for an expression.
    /// Bind: the optional table filter.
    Indexes,
    /// PostgreSQL: `(table, name, ref_table, on_update, on_delete, deferrable, deferred,
    /// validated, columns[], ref_columns[])`.
    /// SQLite: `(table, id, seq, ref_table, from, to, on_update, on_delete, table_sql)`.
    /// Bind: the optional table filter.
    ForeignKeys,
    /// PostgreSQL: `(table, columns[])` of each primary key, in key order.
    /// SQLite: `(table, column)`, one row per key column in key order.
    /// Bind: the optional table filter.
    PrimaryKeys,
    /// PostgreSQL: `(table, name, definition, validated)` of `CHECK` constraints.
    /// SQLite: `(table, sql)` of each table: the checks live in the text.
    Checks,
    /// PostgreSQL only: `(table, name, deferrable, deferred, nulls_not_distinct, columns[])`.
    Uniques,
    /// PostgreSQL only: `(table, name, definition, deferrable, deferred)`.
    Exclusions,
    /// PostgreSQL only: `(extension)`.
    Extensions,
    /// SQLite only: `(name, sql)` of each `CREATE VIRTUAL TABLE`.
    VirtualTables,
    /// `(name, sql, kind)` of every view, `kind` being `v` (view) or `m` (PostgreSQL materialized
    /// view): `sql` is the `SELECT` the view is defined by.
    ViewDefs,
    /// PostgreSQL only: `(type, labels[])`.
    Enums,
    /// PostgreSQL only: `(schema)` of every user-visible schema.
    Schemas,
    /// PostgreSQL only: `(name)`, `current_database()`.
    CurrentDatabase,
    /// PostgreSQL only: `(name)` of the database's encoding (`UTF8`).
    Encoding,
    /// PostgreSQL only: `(length)`, `SHOW max_identifier_length` (Rails `table_alias_length`).
    MaxIdentifierLength,
    /// `(version)` of every applied migration, newest first.
    Versions,
    /// One row (`1`) when the named table exists. Bind: the table.
    HasTable,
    /// One row when the named view exists. Bind: the view.
    HasView,
    /// PostgreSQL only: one row when the table exists in the named schema. Binds: the schema,
    /// then the table.
    HasTableIn,
    /// PostgreSQL only: `(foreign_table)` in the current schema, by name.
    ForeignTables,
    /// PostgreSQL only: one row when the named foreign table exists. Bind: the name.
    HasForeignTable,
    /// One row when the table has an index of this name. Binds: the table, then the index.
    HasIndex,
    /// One row when the table has an index on exactly these plain columns, in order.
    /// Binds: the table, then the column names joined with `,`.
    HasIndexOn,
}

/// The statement for `what`; `None` when the dialect has no such object.
#[must_use]
pub const fn statement(dialect: Dialect, what: Reflect) -> Option<&'static str> {
    match dialect {
        Dialect::Postgres => postgres(what),
        _ => sqlite(what),
    }
}

macro_rules! pg_columns {
    () => {
        "SELECT c.relname::text, a.attname::text, format_type(a.atttypid, a.atttypmod)::text, \
            a.attnotnull::int::int8, pg_get_expr(d.adbin, d.adrelid)::text, a.attidentity::text, \
            a.attgenerated::text, col_description(c.oid, a.attnum)::text, \
            EXISTS (SELECT 1 FROM pg_index ix WHERE ix.indrelid = a.attrelid \
                    AND ix.indisprimary AND a.attnum = ANY (ix.indkey)), \
            CASE WHEN a.attcollation <> ty.typcollation \
                 THEN (SELECT co.collname::text FROM pg_collation co WHERE co.oid = a.attcollation) \
            END, \
            CASE WHEN ty.typtype = 'd' THEN format_type(ty.typbasetype, ty.typtypmod)::text END, \
            CASE WHEN ty.typtype = 'c' THEN a.atttypid::int8 END \
     FROM pg_attribute a \
     JOIN pg_class c ON c.oid = a.attrelid \
     JOIN pg_type ty ON ty.oid = a.atttypid \
     JOIN pg_namespace n ON n.oid = c.relnamespace \
     LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
     WHERE n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
       AND c.relkind IN ('r', 'p', 'v', 'm', 'f') \
       AND a.attnum > 0 AND NOT a.attisdropped \
       AND ($1::text IS NULL OR c.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text))"
    };
}

macro_rules! sqlite_columns {
    () => {
        "SELECT m.name, p.name, p.type, p.\"notnull\", p.dflt_value, p.pk, p.hidden, \
            (SELECT count(*) FROM pragma_table_info(m.name) WHERE pk > 0), m.sql \
     FROM (SELECT type, name, sql FROM sqlite_master UNION ALL SELECT type, name, sql FROM sqlite_temp_master WHERE ?1 IS NOT NULL) m, pragma_table_xinfo(m.name) p \
     WHERE m.type IN ('table', 'view') AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
       AND (?1 IS NULL OR m.name = ?1)"
    };
}

const fn postgres(what: Reflect) -> Option<&'static str> {
    match what {
        Reflect::Tables
        | Reflect::Views
        | Reflect::Columns
        | Reflect::OneColumn
        | Reflect::Extensions
        | Reflect::Schemas
        | Reflect::CurrentDatabase
        | Reflect::Encoding
        | Reflect::MaxIdentifierLength
        | Reflect::Enums
        | Reflect::Versions
        | Reflect::ViewDefs
        | Reflect::VirtualTables => postgres_catalog(what),
        Reflect::Indexes
        | Reflect::ForeignKeys
        | Reflect::Checks
        | Reflect::Uniques
        | Reflect::Exclusions
        | Reflect::PrimaryKeys => postgres_constraints(what),
        Reflect::HasTable
        | Reflect::ForeignTables
        | Reflect::HasForeignTable
        | Reflect::HasView
        | Reflect::HasTableIn
        | Reflect::HasIndex
        | Reflect::HasIndexOn => postgres_lookup(what),
    }
}

const fn postgres_catalog(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Tables => {
            "SELECT c.relname::text, obj_description(c.oid, 'pg_class')::text, \
                    CASE WHEN c.relkind = 'p' THEN 'PARTITION BY ' || pg_get_partkeydef(c.oid) \
                         WHEN NOT c.relispartition AND EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid) \
                         THEN 'INHERITS (' || (SELECT string_agg(p.relname::text, ', ' ORDER BY i.inhseqno) \
                              FROM pg_inherits i JOIN pg_class p ON p.oid = i.inhparent WHERE i.inhrelid = c.oid) || ')' \
                    END \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE (CASE WHEN $1::text ~ '^[^.]*\\.' THEN n.nspname = substring($1::text from '^([^.]*)\\.') \
                  ELSE n.nspname = ANY (current_schemas(false)) END) AND c.relkind IN ('r', 'p') \
               AND ($1::text IS NULL OR c.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY c.relname"
        }
        Reflect::Views => {
            // Rails' `views`: relkind v and m (a materialized view is a view to `views`).
            "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = current_schema() AND c.relkind IN ('v', 'm') ORDER BY 1"
        }
        Reflect::Columns => {
            concat!(pg_columns!(), " ORDER BY c.relname, a.attnum")
        }
        Reflect::OneColumn => {
            concat!(pg_columns!(), " AND a.attname = $2::text ORDER BY c.relname, a.attnum")
        }
        Reflect::Extensions => {
            "SELECT CASE WHEN n.nspname = current_schema() THEN e.extname::text \
                         ELSE n.nspname::text || '.' || e.extname::text END \
             FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace \
             WHERE e.extname <> 'plpgsql' ORDER BY e.extname, n.nspname"
        }
        Reflect::Schemas => {
            "SELECT nspname::text FROM pg_namespace \
             WHERE nspname !~ '^pg_' AND nspname <> 'information_schema' ORDER BY nspname"
        }
        Reflect::CurrentDatabase => "SELECT current_database()::text",
        Reflect::Encoding => {
            "SELECT pg_encoding_to_char(encoding)::text FROM pg_database \
             WHERE datname = current_database()"
        }
        Reflect::MaxIdentifierLength => "SHOW max_identifier_length",
        Reflect::Enums => {
            "SELECT t.typname::text, \
                    array(SELECT e.enumlabel::text FROM pg_enum e WHERE e.enumtypid = t.oid \
                          ORDER BY e.enumsortorder) \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             WHERE t.typtype = 'e' AND n.nspname = current_schema() ORDER BY t.typname"
        }
        Reflect::Versions => {
            "SELECT CAST(version AS text) FROM schema_migrations ORDER BY version DESC"
        }
        Reflect::VirtualTables => return None,
        Reflect::ViewDefs => {
            "SELECT viewname::text, definition, 'v' FROM pg_views WHERE schemaname = current_schema() \
             UNION ALL \
             SELECT matviewname::text, definition, 'm' FROM pg_matviews WHERE schemaname = current_schema() \
             ORDER BY 1"
        }
        _ => return None,
    })
}

const fn postgres_constraints(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Indexes => {
            "SELECT t.relname::text, i.relname::text, ix.indisunique::int::int8, am.amname::text, \
                    pg_get_expr(ix.indpred, ix.indrelid)::text, \
                    array(SELECT pg_get_indexdef(ix.indexrelid, k + 1, true)::text \
                          FROM generate_series(0, ix.indnkeyatts - 1) k ORDER BY k), \
                    ix.indoption::text, (to_jsonb(ix) ->> 'indnullsnotdistinct'), \
                    obj_description(ix.indexrelid, 'pg_class')::text, \
                    EXISTS (SELECT 1 FROM generate_series(0, ix.indnkeyatts - 1) k \
                            WHERE ix.indkey[k] = 0)::int::int8, \
                    array(SELECT pg_get_indexdef(ix.indexrelid, k + 1, true)::text \
                          FROM generate_series(ix.indnkeyatts, ix.indnatts - 1) k ORDER BY k), \
                    array(SELECT CASE WHEN oc.opcdefault THEN '' ELSE oc.opcname::text END \
                          FROM generate_series(0, ix.indnkeyatts - 1) k \
                          JOIN pg_opclass oc ON oc.oid = ix.indclass[k] ORDER BY k), \
                    ix.indisvalid::int::int8 \
             FROM pg_index ix \
             JOIN pg_class i ON i.oid = ix.indexrelid \
             JOIN pg_class t ON t.oid = ix.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_am am ON am.oid = i.relam \
             WHERE (CASE WHEN $1::text ~ '^[^.]*\\.' THEN n.nspname = substring($1::text from '^([^.]*)\\.') \
                         WHEN $1::text IS NULL THEN n.nspname = current_schema() \
                         ELSE pg_table_is_visible(t.oid) END) AND NOT ix.indisprimary AND t.relkind IN ('r', 'p') \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
               AND NOT EXISTS (SELECT 1 FROM pg_constraint con \
                               WHERE con.conindid = ix.indexrelid AND con.contype IN ('u', 'x')) \
             ORDER BY t.relname, i.relname"
        }
        Reflect::ForeignKeys => {
            "SELECT t.relname::text, con.conname::text, \
                    CASE WHEN pg_table_is_visible(rt.oid) THEN rt.relname::text \
                         ELSE rn.nspname::text || '.' || rt.relname::text END, \
                    con.confupdtype::text, \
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
             JOIN pg_namespace rn ON rn.oid = rt.relnamespace \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'f' AND n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY t.relname, con.conname"
        }
        Reflect::Checks => {
            "SELECT t.relname::text, con.conname::text, pg_get_constraintdef(con.oid)::text, \
                    con.convalidated::int::int8 \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'c' AND n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY t.relname, con.conname"
        }
        Reflect::Uniques => {
            "SELECT t.relname::text, con.conname::text, con.condeferrable::int::int8, con.condeferred::int::int8, \
                    (to_jsonb(ix) ->> 'indnullsnotdistinct'), \
                    array(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord) \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_index ix ON ix.indexrelid = con.conindid \
             WHERE con.contype = 'u' AND n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY t.relname, con.conname"
        }
        Reflect::Exclusions => {
            "SELECT t.relname::text, con.conname::text, pg_get_constraintdef(con.oid)::text, \
                    con.condeferrable::int::int8, con.condeferred::int::int8 \
             FROM pg_constraint con \
             JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'x' AND n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY t.relname, con.conname"
        }
        Reflect::PrimaryKeys => {
            "SELECT t.relname::text, \
                    array(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY k(attnum, ord) \
                          JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum \
                          ORDER BY k.ord) \
             FROM pg_constraint con JOIN pg_class t ON t.oid = con.conrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE con.contype = 'p' AND n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
               AND ($1::text IS NULL OR t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)) \
             ORDER BY t.relname"
        }
        _ => return None,
    })
}

const fn postgres_lookup(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::HasTable => {
            "SELECT 1 FROM information_schema.tables \
             WHERE table_schema = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
             AND table_type = 'BASE TABLE' \
             AND table_name = COALESCE(substring($1::text from '\\.(.*)$'), $1::text)"
        }
        Reflect::ForeignTables => {
            "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = current_schema() AND c.relkind = 'f' ORDER BY c.relname"
        }
        Reflect::HasForeignTable => {
            "SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = current_schema() AND c.relkind = 'f' AND c.relname = $1::text"
        }
        Reflect::HasView => {
            "SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) \
             AND c.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text) AND c.relkind IN ('v', 'm')"
        }
        Reflect::HasTableIn => {
            "SELECT 1 FROM information_schema.tables WHERE table_schema = $1::text \
             AND table_type = 'BASE TABLE' AND table_name = $2::text"
        }
        Reflect::HasIndex => {
            "SELECT 1 FROM pg_index ix JOIN pg_class i ON i.oid = ix.indexrelid \
             JOIN pg_class t ON t.oid = ix.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) AND t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text) \
             AND NOT ix.indisprimary AND i.relname = $2::text"
        }
        Reflect::HasIndexOn => {
            "SELECT 1 FROM pg_index ix \
             JOIN pg_class t ON t.oid = ix.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             WHERE n.nspname = COALESCE(substring($1::text from '^([^.]*)\\.'), current_schema()) AND t.relname = COALESCE(substring($1::text from '\\.(.*)$'), $1::text) \
             AND NOT ix.indisprimary AND ix.indnkeyatts > 0 \
             AND (SELECT string_agg(replace(pg_get_indexdef(ix.indexrelid, k.n::int, true), '\"', ''), ',' \
                         ORDER BY k.n) FROM generate_series(1, ix.indnkeyatts::int) AS k(n)) = $2::text \
             AND NOT EXISTS (SELECT 1 FROM generate_series(1, ix.indnkeyatts::int) AS k(n) \
                         WHERE pg_get_indexdef(ix.indexrelid, k.n::int, true) ~ '[( ]')"
        }
        _ => return None,
    })
}

const fn sqlite(what: Reflect) -> Option<&'static str> {
    match what {
        Reflect::Tables
        | Reflect::VirtualTables
        | Reflect::ForeignTables
        | Reflect::HasForeignTable
        | Reflect::ViewDefs
        | Reflect::Views
        | Reflect::Columns
        | Reflect::OneColumn
        | Reflect::Versions => sqlite_catalog(what),
        Reflect::Indexes | Reflect::ForeignKeys | Reflect::PrimaryKeys | Reflect::Checks => {
            sqlite_constraints(what)
        }
        Reflect::HasTable
        | Reflect::HasView
        | Reflect::HasIndex
        | Reflect::HasIndexOn
        | Reflect::HasTableIn
        | Reflect::Extensions
        | Reflect::Enums
        | Reflect::Schemas
        | Reflect::CurrentDatabase
        | Reflect::Encoding
        | Reflect::MaxIdentifierLength
        | Reflect::Uniques
        | Reflect::Exclusions => sqlite_lookup(what),
    }
}

const fn sqlite_catalog(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Tables => {
            "SELECT name, NULL, NULL FROM (SELECT type, name, sql FROM sqlite_master \
                 UNION ALL SELECT type, name, sql FROM sqlite_temp_master WHERE ?1 IS NOT NULL) t \
             WHERE type = 'table' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND (?1 IS NULL OR name = ?1) \
             AND sql NOT LIKE 'CREATE VIRTUAL TABLE%' \
             AND NOT EXISTS (SELECT 1 FROM sqlite_master v \
                 WHERE v.sql LIKE 'CREATE VIRTUAL TABLE%' \
                   AND t.name IN (v.name || '_data', v.name || '_idx', \
                       v.name || '_content', v.name || '_docsize', v.name || '_config')) \
             ORDER BY name"
        }
        Reflect::VirtualTables => {
            "SELECT name, sql FROM sqlite_master WHERE type = 'table' \
             AND sql LIKE 'CREATE VIRTUAL TABLE%' ORDER BY name"
        }
        Reflect::ForeignTables | Reflect::HasForeignTable => return None,
        Reflect::ViewDefs => {
            "SELECT name, sql, 'v' FROM sqlite_master WHERE type = 'view' ORDER BY name"
        }
        Reflect::Views => "SELECT name FROM sqlite_master WHERE type = 'view' ORDER BY name",
        Reflect::Columns => concat!(sqlite_columns!(), " ORDER BY m.name, p.cid"),
        Reflect::OneColumn => {
            concat!(sqlite_columns!(), " AND p.name = ?2 ORDER BY m.name, p.cid")
        }
        Reflect::Versions => {
            "SELECT CAST(version AS text) FROM schema_migrations ORDER BY version DESC"
        }
        _ => return None,
    })
}

const fn sqlite_constraints(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::Indexes => {
            "SELECT m.name, l.name, l.\"unique\", l.partial, l.origin, x.name, x.\"desc\", \
                    COALESCE((SELECT sql FROM sqlite_master WHERE type = 'index' AND name = l.name), \
                        (SELECT sql FROM sqlite_temp_master WHERE type = 'index' AND name = l.name)) \
             FROM (SELECT type, name, sql FROM sqlite_master UNION ALL SELECT type, name, sql FROM sqlite_temp_master WHERE ?1 IS NOT NULL) m, pragma_index_list(m.name) l, pragma_index_xinfo(l.name) x \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND x.key = 1 \
               AND (?1 IS NULL OR m.name = ?1) \
             ORDER BY m.name, l.name, x.seqno"
        }
        Reflect::ForeignKeys => {
            "SELECT m.name, f.id, f.seq, f.\"table\", f.\"from\", f.\"to\", f.on_update, f.on_delete, m.sql \
             FROM (SELECT type, name, sql FROM sqlite_master UNION ALL SELECT type, name, sql FROM sqlite_temp_master WHERE ?1 IS NOT NULL) m, pragma_foreign_key_list(m.name) f \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
               AND (?1 IS NULL OR m.name = ?1) \
             ORDER BY m.name, f.id, f.seq"
        }
        Reflect::PrimaryKeys => {
            "SELECT m.name, p.name FROM (SELECT type, name, sql FROM sqlite_master UNION ALL SELECT type, name, sql FROM sqlite_temp_master WHERE ?1 IS NOT NULL) m, pragma_table_info(m.name) p \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND p.pk > 0 \
               AND (?1 IS NULL OR m.name = ?1) \
             ORDER BY m.name, p.pk"
        }
        Reflect::Checks => {
            "SELECT name, sql FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND (?1 IS NULL OR name = ?1) ORDER BY name"
        }
        _ => return None,
    })
}

const fn sqlite_lookup(what: Reflect) -> Option<&'static str> {
    Some(match what {
        Reflect::HasTable => {
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'"
        }
        Reflect::HasView => "SELECT 1 FROM sqlite_master WHERE type = 'view' AND name = ?1",
        Reflect::HasIndex => "SELECT 1 FROM pragma_index_list(?1) WHERE name = ?2 AND origin = 'c'",
        // an index whose keys are all plain columns and read, in order, as the second bind
        Reflect::HasIndexOn => {
            "SELECT 1 FROM pragma_index_list(?1) il WHERE il.origin = 'c' \
             AND NOT EXISTS (SELECT 1 FROM pragma_index_info(il.name) WHERE name IS NULL) \
             AND (SELECT group_concat(name, ',') FROM \
                  (SELECT name FROM pragma_index_info(il.name) ORDER BY seqno)) = ?2"
        }
        Reflect::HasTableIn
        | Reflect::Extensions
        | Reflect::Enums
        | Reflect::Schemas
        | Reflect::CurrentDatabase
        | Reflect::Encoding
        | Reflect::MaxIdentifierLength
        | Reflect::Uniques
        | Reflect::Exclusions => return None,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: [Reflect; 8] = [
        Reflect::Tables,
        Reflect::Columns,
        Reflect::Indexes,
        Reflect::ForeignKeys,
        Reflect::PrimaryKeys,
        Reflect::Checks,
        Reflect::Uniques,
        Reflect::Exclusions,
    ];

    /// SQL snapshot: every whole-schema read filters on its first bind, the same text for the
    /// dump (`NULL`) and for one table.
    #[test]
    fn whole_schema_reads_take_an_optional_table_filter() {
        for read in WHOLE {
            let pg = statement(Dialect::Postgres, read).unwrap();
            assert!(pg.contains("$1::text IS NULL OR"), "{read:?}: {pg}");
        }
        for read in [
            Reflect::Tables,
            Reflect::Columns,
            Reflect::Indexes,
            Reflect::ForeignKeys,
            Reflect::PrimaryKeys,
            Reflect::Checks,
        ] {
            let lite = statement(Dialect::Sqlite, read).unwrap();
            assert!(lite.contains("?1 IS NULL OR"), "{read:?}: {lite}");
        }
    }

    #[test]
    fn catalog_sql_snapshot() {
        let s = statement(Dialect::Sqlite, Reflect::Columns).unwrap();
        assert!(s.starts_with(
            "SELECT m.name, p.name, p.type, p.\"notnull\", p.dflt_value, p.pk, p.hidden, "
        ));
        assert!(s.ends_with("AND (?1 IS NULL OR m.name = ?1) ORDER BY m.name, p.cid"));
        let one = statement(Dialect::Sqlite, Reflect::OneColumn).unwrap();
        assert!(one.contains("AND p.name = ?2 ORDER BY m.name, p.cid"));
        let p = statement(Dialect::Postgres, Reflect::Columns).unwrap();
        assert!(p.contains("format_type(a.atttypid, a.atttypmod)"));
        assert!(p.ends_with("ORDER BY c.relname, a.attnum"));
        assert_eq!(
            statement(Dialect::Postgres, Reflect::Versions),
            statement(Dialect::Sqlite, Reflect::Versions)
        );
    }

    #[test]
    fn kinds_a_dialect_does_not_have_are_none() {
        for read in [
            Reflect::Uniques,
            Reflect::Exclusions,
            Reflect::Enums,
            Reflect::Schemas,
            Reflect::CurrentDatabase,
            Reflect::Encoding,
            Reflect::MaxIdentifierLength,
            Reflect::Extensions,
        ] {
            assert!(statement(Dialect::Sqlite, read).is_none(), "{read:?}");
            assert!(
                statement(Dialect::Postgres, Reflect::VirtualTables).is_none(),
                "virtual tables are SQLite's"
            );
        }
    }

    #[test]
    fn existence_probes_are_targeted() {
        for d in [Dialect::Sqlite, Dialect::Postgres] {
            for r in [
                Reflect::HasTable,
                Reflect::HasView,
                Reflect::OneColumn,
                Reflect::HasIndex,
                Reflect::HasIndexOn,
            ] {
                assert!(statement(d, r).is_some(), "{d:?} {r:?}");
            }
        }
    }
}
