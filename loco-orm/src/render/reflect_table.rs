//! Per-table reads behind `db.schema()` (S2, D151). The whole-schema reads for the dump are in `reflect` (X1, D150); unifying the two is a batch-7 follow-up.
//! The catalog queries behind `db.schema()` (SPEC §10.7). Plain SQL text per dialect;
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
    /// One row (`1`) when the named table exists. Bind: the table.
    HasTable,
    /// One row when the named view exists. Bind: the view.
    HasView,
    /// `Columns` for one column. Binds: the table, then the column.
    OneColumn,
    /// One row when the table has an index of this name. Binds: the table, then the index.
    HasIndex,
    /// One row when the table has an index on exactly these plain columns, in order.
    /// Binds: the table, then the column names joined with `,`.
    HasIndexOn,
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
        Read::HasTable => {
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'"
        }
        Read::HasView => "SELECT 1 FROM sqlite_master WHERE type = 'view' AND name = ?1",
        // name, declared type, NOT NULL, default text, primary-key position, hidden,
        // and how many columns the primary key has
        Read::Columns => {
            "SELECT name, type, \"notnull\", dflt_value, pk, hidden, \
             (SELECT count(*) FROM pragma_table_info(?1) WHERE pk > 0) \
             FROM pragma_table_xinfo(?1) ORDER BY cid"
        }
        Read::OneColumn => {
            "SELECT name, type, \"notnull\", dflt_value, pk, hidden, \
             (SELECT count(*) FROM pragma_table_info(?1) WHERE pk > 0) \
             FROM pragma_table_xinfo(?1) WHERE name = ?2 ORDER BY cid"
        }
        Read::HasIndex => {
            "SELECT 1 FROM pragma_index_list(?1) WHERE name = ?2 AND origin = 'c'"
        }
        // an index whose keys are all plain columns and read, in order, as the second bind
        Read::HasIndexOn => {
            "SELECT 1 FROM pragma_index_list(?1) il WHERE il.origin = 'c' \
             AND NOT EXISTS (SELECT 1 FROM pragma_index_info(il.name) WHERE name IS NULL) \
             AND (SELECT group_concat(name, ',') FROM \
                  (SELECT name FROM pragma_index_info(il.name) ORDER BY seqno)) = ?2"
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
        Read::HasTable => {
            "SELECT 1 FROM information_schema.tables WHERE table_schema = current_schema() \
             AND table_type = 'BASE TABLE' AND table_name = $1::text"
        }
        Read::HasView => {
            "SELECT 1 FROM information_schema.views WHERE table_schema = current_schema() \
             AND table_name = $1::text"
        }
        // name, type, NOT NULL (0/1), default expression, comment, identity, generated,
        // part of the primary key
        Read::Columns => COLUMNS_PG,
        Read::OneColumn => ONE_COLUMN_PG,
        Read::HasIndex => {
            "SELECT 1 FROM pg_index ix JOIN pg_class i ON i.oid = ix.indexrelid \
             WHERE ix.indrelid = to_regclass(quote_ident($1::text)) AND NOT ix.indisprimary \
             AND i.relname = $2::text"
        }
        Read::HasIndexOn => {
            "SELECT 1 FROM pg_index ix \
             WHERE ix.indrelid = to_regclass(quote_ident($1::text)) AND NOT ix.indisprimary \
             AND ix.indnkeyatts > 0 \
             AND (SELECT string_agg(replace(pg_get_indexdef(ix.indexrelid, k.n::int, true), '\"', ''), ',' \
                         ORDER BY k.n) FROM generate_series(1, ix.indnkeyatts::int) AS k(n)) = $2::text \
             AND NOT EXISTS (SELECT 1 FROM generate_series(1, ix.indnkeyatts::int) AS k(n) \
                         WHERE pg_get_indexdef(ix.indexrelid, k.n::int, true) ~ '[( ]')"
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
        // name, column, deferrable, deferred, nulls not distinct (PostgreSQL 15+)
        Read::Uniques => {
            "SELECT c.conname::text, a.attname::text, c.condeferrable, c.condeferred, \
             ix.indnullsnotdistinct \
             FROM pg_constraint c JOIN pg_index ix ON ix.indexrelid = c.conindid \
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

const COLUMNS_PG: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), \
     CASE WHEN a.attnotnull THEN 1 ELSE 0 END::bigint, \
     pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum), \
     a.attidentity::text, a.attgenerated::text, \
     EXISTS (SELECT 1 FROM pg_index ix WHERE ix.indrelid = a.attrelid \
             AND ix.indisprimary AND a.attnum = ANY (ix.indkey)) \
     FROM pg_attribute a LEFT JOIN pg_attrdef d \
       ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
     WHERE a.attrelid = to_regclass(quote_ident($1::text)) \
       AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum";

const ONE_COLUMN_PG: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), \
     CASE WHEN a.attnotnull THEN 1 ELSE 0 END::bigint, \
     pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum), \
     a.attidentity::text, a.attgenerated::text, \
     EXISTS (SELECT 1 FROM pg_index ix WHERE ix.indrelid = a.attrelid \
             AND ix.indisprimary AND a.attnum = ANY (ix.indkey)) \
     FROM pg_attribute a LEFT JOIN pg_attrdef d \
       ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
     WHERE a.attrelid = to_regclass(quote_ident($1::text)) AND a.attname = $2::text \
       AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_sql_snapshot() {
        let s = sql(Dialect::Sqlite, Read::Columns).unwrap();
        assert!(s.starts_with("SELECT name, type, \"notnull\", dflt_value, pk, hidden,"));
        assert!(s.contains("pragma_table_xinfo(?1)"));
        let p = sql(Dialect::Postgres, Read::Columns).unwrap();
        assert!(p.contains("format_type(a.atttypid, a.atttypmod)"));
        assert!(p.contains("to_regclass(quote_ident($1::text))"));
        assert!(sql(Dialect::Sqlite, Read::Uniques).is_none());
        let u = sql(Dialect::Postgres, Read::Uniques).unwrap();
        assert!(u.contains("contype = 'u'") && u.contains("indnullsnotdistinct"));
    }

    #[test]
    fn one_column_and_existence_reads_are_targeted() {
        for d in [Dialect::Sqlite, Dialect::Postgres] {
            for r in [
                Read::HasTable,
                Read::HasView,
                Read::OneColumn,
                Read::HasIndex,
                Read::HasIndexOn,
            ] {
                assert!(sql(d, r).is_some(), "{d:?} {r:?}");
            }
        }
    }
}
