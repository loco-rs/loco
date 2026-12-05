//! The catalog queries behind `db.schema()` (SPEC §10.12). Plain SQL text per dialect;
//! every one takes the table name as its first bind.

use crate::error::Dialect;

/// One catalog read.
#[derive(Clone, Copy, Debug)]
pub enum Read {
    Tables,
    Views,
    Columns,
    Indexes,
    ForeignKeys,
    Checks,
    Uniques,
    PrimaryKey,
    /// The text of the table's `CREATE` statement (SQLite only: names of inline
    /// constraints are not in a pragma).
    TableSql,
}

/// The statement for `read`, or `None` where the dialect has no such catalog.
#[must_use]
pub const fn sql(dialect: Dialect, read: Read) -> Option<&'static str> {
    match dialect {
        Dialect::Postgres => postgres(read),
        _ => sqlite(read),
    }
}

const fn sqlite(read: Read) -> Option<&'static str> {
    Some(match read {
        Read::Tables => {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name"
        }
        Read::Views => "SELECT name FROM sqlite_master WHERE type = 'view' ORDER BY name",
        // name, declared type, NOT NULL, default text, primary-key position, hidden
        Read::Columns => {
            "SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?) ORDER BY cid"
        }
        // index, unique, partial, column (NULL for an expression), sql
        Read::Indexes => {
            "SELECT il.name, il.\"unique\", il.partial, ii.name, \
             (SELECT sql FROM sqlite_master WHERE type = 'index' AND name = il.name) \
             FROM pragma_index_list(?) il JOIN pragma_index_info(il.name) ii \
             WHERE il.origin = 'c' ORDER BY il.seq, ii.seqno"
        }
        // id, to table, from, to, on update, on delete
        Read::ForeignKeys => {
            "SELECT id, \"table\", \"from\", \"to\", on_update, on_delete \
             FROM pragma_foreign_key_list(?) ORDER BY id DESC, seq"
        }
        Read::PrimaryKey => {
            "SELECT name FROM pragma_table_info(?) WHERE pk > 0 ORDER BY pk"
        }
        Read::TableSql => "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?",
        Read::Checks | Read::Uniques => return None,
    })
}

const fn postgres(read: Read) -> Option<&'static str> {
    Some(match read {
        Read::Tables => {
            "SELECT table_name::text FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_type = 'BASE TABLE' ORDER BY 1"
        }
        Read::Views => {
            "SELECT table_name::text FROM information_schema.views \
             WHERE table_schema = current_schema() ORDER BY 1"
        }
        // name, type, NOT NULL (0/1), default expression, comment, identity, generated
        Read::Columns => {
            "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), \
             CASE WHEN a.attnotnull THEN 1 ELSE 0 END::bigint, \
             pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum), \
             a.attidentity::text, a.attgenerated::text \
             FROM pg_attribute a LEFT JOIN pg_attrdef d \
               ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             WHERE a.attrelid = to_regclass(quote_ident($1::text)) \
               AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum"
        }
        // index, unique, predicate, column or expression, comment
        Read::Indexes => {
            "SELECT i.relname::text, ix.indisunique, pg_get_expr(ix.indpred, ix.indrelid), \
             pg_get_indexdef(ix.indexrelid, k.n::int, true), obj_description(ix.indexrelid, 'pg_class') \
             FROM pg_index ix JOIN pg_class i ON i.oid = ix.indexrelid \
             CROSS JOIN LATERAL generate_series(1, ix.indnkeyatts::int) AS k(n) \
             WHERE ix.indrelid = to_regclass(quote_ident($1::text)) AND NOT ix.indisprimary \
             ORDER BY i.relname, k.n"
        }
        // name, to table, from, to, on update, on delete, deferrable, deferred, validated
        Read::ForeignKeys => {
            "SELECT c.conname::text, cl.relname::text, a.attname::text, fa.attname::text, \
             c.confupdtype::text, c.confdeltype::text, c.condeferrable, c.condeferred, c.convalidated \
             FROM pg_constraint c \
             CROSS JOIN LATERAL generate_series(1, array_length(c.conkey, 1)) AS k(n) \
             JOIN pg_class cl ON cl.oid = c.confrelid \
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[k.n] \
             JOIN pg_attribute fa ON fa.attrelid = c.confrelid AND fa.attnum = c.confkey[k.n] \
             WHERE c.contype = 'f' AND c.conrelid = to_regclass(quote_ident($1::text)) \
             ORDER BY c.conname, k.n"
        }
        // name, definition, validated
        Read::Checks => {
            "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint \
             WHERE contype = 'c' AND conrelid = to_regclass(quote_ident($1::text)) ORDER BY conname"
        }
        // name, column, deferrable, deferred
        Read::Uniques => {
            "SELECT c.conname::text, a.attname::text, c.condeferrable, c.condeferred \
             FROM pg_constraint c \
             CROSS JOIN LATERAL generate_series(1, array_length(c.conkey, 1)) AS k(n) \
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[k.n] \
             WHERE c.contype = 'u' AND c.conrelid = to_regclass(quote_ident($1::text)) \
             ORDER BY c.conname, k.n"
        }
        Read::PrimaryKey => {
            "SELECT a.attname::text FROM pg_index ix \
             JOIN pg_attribute a ON a.attrelid = ix.indrelid AND a.attnum = ANY (ix.indkey) \
             WHERE ix.indisprimary AND ix.indrelid = to_regclass(quote_ident($1::text)) \
             ORDER BY array_position(ix.indkey::int2[], a.attnum)"
        }
        Read::TableSql => return None,
    })
}
