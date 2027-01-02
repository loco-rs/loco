//! The objects of a schema dump that have no word in the migration DSL: sequences, types,
//! functions, triggers, rules, policies, statistics and the settings of a table the DSL cannot
//! spell. The dump writes them as `s.execute("..")`, each with the SQL the database itself
//! gives for it, and orders everything by what the catalog says depends on what. What cannot be
//! written that way either is named in [`SchemaDump::not_dumped`](super::SchemaDump::not_dumped).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use loco_orm_macros::boxed;

use super::reflect::{DbTable, SchemaReader};
use crate::driver::Row;
use crate::error::Result;
use crate::render::ddl::quote;
use crate::render::quote::text as lit;

/// One database object the dump writes as SQL.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DumpObject {
    /// What it is (`"sequence"`, `"function"`, `"trigger"`).
    pub kind: String,
    /// Its name.
    pub name: String,
    /// The statement that creates it.
    pub sql: String,
    /// What the dependencies know it by.
    pub(super) key: String,
    /// It belongs to a table or a view and is written once those are there.
    pub(super) after: bool,
}

/// Put by a catalog query in front of a name PostgreSQL always qualifies.
const MARK: char = '\u{1}';

/// The kind of a primary key or a unique constraint the DSL cannot spell. It is written before the
/// foreign keys, which may need it.
pub(super) const KEY: &str = "key";

/// The part of a [`Need`] that says its dependent is a sequence the needed table makes itself.
pub(super) const MADE: &str = "made";

/// A part of a table or a domain, by its kind (`"index"`, `"check"`, `"default"`, `"trigger"`) and
/// name. Both are empty for the object itself.
pub(super) type Part = (String, String);

/// That one thing in the database cannot be without another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Need {
    /// The key of what needs, and the part of it that does.
    pub dependent: String,
    pub part: Part,
    /// The key of what is needed, and the part of it that is.
    pub needed: String,
    pub needed_part: Part,
    /// The statement that adds `part` to an object that is there without it.
    pub sql: String,
}

/// What [`SchemaReader::dump_objects`] reads.
#[derive(Default)]
pub(super) struct Found {
    pub objects: Vec<DumpObject>,
    pub dependencies: Vec<Need>,
    /// Foreign keys PostgreSQL made itself for the partitions of a referenced table.
    pub derived_foreign_keys: HashSet<(String, String)>,
    /// The statements of the indexes whose keys the plain reading does not tell whole.
    pub indexes: HashMap<(String, String), String>,
    /// Checks, unique constraints and foreign keys among `objects`, for the DSL has no word for a
    /// part of them.
    pub constraints: HashSet<(String, String)>,
    /// Indexes among `objects`, for they are `ON ONLY` a partitioned table.
    pub on_only: HashSet<(String, String)>,
    /// Indexes that are part of an index of the partitioned table.
    pub attached: HashSet<String>,
    /// The columns that are `serial`: each draws from a sequence it owns.
    pub serial: HashSet<(String, String)>,
    /// The columns and checks a table has from the tables it inherits from, as they are there.
    pub inherited: HashSet<(String, String)>,
    pub unlogged: Vec<String>,
}

/// The key of a table or a view.
pub(super) fn relation_key(name: &str) -> String {
    format!("rel {name}")
}

/// The key of an enum type.
pub(super) fn enum_key(name: &str) -> String {
    format!("enum {name}")
}

fn text(row: &Row, i: usize) -> Result<String> {
    Ok(row.get_string(i)?.unwrap_or_default())
}

/// Not part of an extension (`CREATE EXTENSION` brings those), and no function or cast PostgreSQL
/// makes for a range type.
fn own(class: &str, oid: &str) -> String {
    let made = match class {
        "pg_proc" | "pg_cast" => "'e', 'i'",
        _ => "'e'",
    };
    format!(
        "NOT EXISTS (SELECT 1 FROM pg_depend x WHERE x.classid = {}::regclass \
         AND x.objid = {oid} AND x.deptype IN ({made}))",
        lit(class)
    )
}

impl SchemaReader<'_> {
    /// The PostgreSQL objects of `schemas`. `qualified` writes every name with its schema: the
    /// search path must then hold no user schema, and `schemas` is one.
    #[boxed]
    pub(super) async fn dump_objects(
        &self,
        schemas: &[String],
        qualified: bool,
        tables: &[DbTable],
        views: &[String],
    ) -> Result<Found> {
        let scope = Scope { schemas, qualified };
        let mut out = Found::default();
        for r in self.schema_text(scope.definitions_sql()).await? {
            let kind = text(&r, 1)?;
            out.objects.push(DumpObject {
                key: text(&r, 0)?,
                name: text(&r, 2)?,
                sql: scope.unqualify(&text(&r, 3)?),
                // A check `NOT VALID`, which `CREATE DOMAIN` does not take.
                after: kind == "check",
                kind,
            });
        }
        for r in self.schema_text(scope.sequences_sql()).await? {
            scope.sequence(&r, tables, &mut out)?;
        }
        let known: HashSet<&str> = tables
            .iter()
            .map(|t| t.name.as_str())
            .chain(views.iter().map(String::as_str))
            .collect();
        for r in self.schema_text(scope.attachments_sql()).await? {
            let (relation, kind) = (text(&r, 0)?, text(&r, 1)?);
            if !relation.is_empty() && !known.contains(relation.as_str()) {
                continue;
            }
            let (name, sql) = (text(&r, 2)?, scope.unqualify(&text(&r, 3)?));
            match kind.as_str() {
                "derived foreign key" => {
                    out.derived_foreign_keys.insert((relation, name));
                }
                "inherited" => {
                    out.inherited.insert((relation, name));
                }
                "attached" => {
                    out.attached.insert(name);
                }
                "unlogged" => out.unlogged.push(scope.full(&relation)),
                "index" => {
                    out.indexes.insert((relation, name), sql);
                }
                _ => {
                    let kind = if kind == ON_ONLY_INDEX {
                        out.on_only.insert((relation.clone(), name.clone()));
                        "index".to_owned()
                    } else {
                        kind
                    };
                    if matches!(kind.as_str(), "constraint" | KEY) {
                        out.constraints.insert((relation.clone(), name.clone()));
                    }
                    out.objects.push(DumpObject {
                        key: relation_key(&scope.full(&relation)),
                        kind,
                        name,
                        sql,
                        after: true,
                    });
                }
            }
        }
        for r in self.schema_text(scope.comments_sql()).await? {
            let (relation, key) = (text(&r, 0)?, text(&r, 1)?);
            let written = if relation.is_empty() {
                matches!(key.as_str(), "enum" | "extension" | "schema")
                    || out.objects.iter().any(|o| o.key == key)
            } else {
                known.contains(relation.as_str())
            };
            if written {
                let name = scope.unqualify_all(&text(&r, 3)?);
                out.objects.push(DumpObject {
                    key: if relation.is_empty() {
                        key
                    } else {
                        relation_key(&scope.full(&relation))
                    },
                    sql: format!(
                        "COMMENT ON {} {name} IS {}",
                        text(&r, 2)?,
                        lit(&text(&r, 4)?)
                    ),
                    kind: "comment".to_owned(),
                    name,
                    after: true,
                });
            }
        }
        for r in self.schema_text(scope.dependencies_sql()).await? {
            out.dependencies.push(Need {
                dependent: text(&r, 0)?,
                part: (text(&r, 1)?, text(&r, 2)?),
                needed: text(&r, 3)?,
                needed_part: (text(&r, 4)?, text(&r, 5)?),
                sql: text(&r, 6)?,
            });
        }
        Ok(out)
    }

    /// The PostgreSQL objects outside what a dump of `schemas` writes, by kind and name.
    /// `on_path` are schemas whose tables (only) are written as well. `named`: the dump names its
    /// schemas.
    #[boxed]
    pub(super) async fn not_dumped(
        &self,
        schemas: &[String],
        on_path: &[String],
        named: bool,
    ) -> Result<Vec<String>> {
        self.schema_text(not_dumped_sql(schemas, on_path, named))
            .await?
            .iter()
            .map(|r| text(r, 0))
            .collect()
    }

    /// In a dump of several schemas: the names that need their schema in front, inside what the
    /// tables and views were read with. `[relation, column, type, default, collation]`; a
    /// view has its query in `default` and no column.
    #[boxed]
    pub(super) async fn qualified_texts(&self, schema: &str) -> Result<Vec<[Option<String>; 5]>> {
        let s = lit(schema);
        let sql = format!(
            "SELECT c.relname::text, ''::text, NULL::text, pg_get_viewdef(c.oid), NULL::text \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = {s} AND c.relkind IN ('v', 'm') \
             UNION ALL \
             SELECT c.relname::text, a.attname::text, \
                    CASE WHEN COALESCE(e.typtype, t.typtype) IN ('c', 'd', 'r') AND {own} \
                              AND bn.nspname <> 'pg_catalog' \
                         THEN format_type(a.atttypid, a.atttypmod) END, \
                    CASE WHEN a.attgenerated = '' THEN pg_get_expr(d.adbin, d.adrelid) END, \
                    (SELECT quote_ident(ln.nspname) || '.\"' || replace(l.collname, '\"', '\"\"') || '\"' \
                     FROM pg_collation l JOIN pg_namespace ln ON ln.oid = l.collnamespace \
                     WHERE l.oid = a.attcollation AND l.oid <> t.typcollation AND ln.nspname <> 'pg_catalog') \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
             JOIN pg_type t ON t.oid = a.atttypid \
             LEFT JOIN pg_type e ON e.oid = t.typelem AND e.typarray = t.oid \
             JOIN pg_namespace bn ON bn.oid = t.typnamespace \
             LEFT JOIN pg_attrdef d ON d.adrelid = c.oid AND d.adnum = a.attnum \
             WHERE n.nspname = {s} AND c.relkind IN ('r', 'p')",
            own = own("pg_type", "COALESCE(e.oid, t.oid)"),
        );
        self.schema_text(sql)
            .await?
            .iter()
            .map(|r| {
                Ok([
                    r.get_string(0)?,
                    r.get_string(1)?,
                    r.get_string(2)?,
                    r.get_string(3)?,
                    r.get_string(4)?,
                ])
            })
            .collect()
    }

    /// The triggers of a SQLite database: `(table or view, name, statement)`.
    #[boxed]
    pub(super) async fn sqlite_triggers(&self) -> Result<Vec<(String, String, String)>> {
        self.schema_text(
            "SELECT tbl_name, name, sql FROM sqlite_master WHERE type = 'trigger' ORDER BY rowid"
                .to_owned(),
        )
        .await?
        .iter()
        .map(|r| Ok((text(r, 0)?, text(r, 1)?, text(r, 2)?)))
        .collect()
    }

    /// The columns of every SQLite `UNIQUE` constraint, in order: `(table, index, column,
    /// collation when it is not the column's own)`.
    #[boxed]
    pub(super) async fn sqlite_unique_columns(
        &self,
    ) -> Result<Vec<(String, String, String, String)>> {
        self.schema_text(
            "SELECT m.name, l.name, x.name, x.coll \
             FROM sqlite_master m, pragma_index_list(m.name) l, pragma_index_xinfo(l.name) x \
             WHERE m.type = 'table' AND l.origin = 'u' AND x.key = 1 \
             ORDER BY m.name, l.seq DESC, x.seqno"
                .to_owned(),
        )
        .await?
        .iter()
        .map(|r| Ok((text(r, 0)?, text(r, 1)?, text(r, 2)?, text(r, 3)?)))
        .collect()
    }

    /// Every SQLite table and index as it was written, without the tables a virtual table keeps:
    /// `(type, table, name, statement)`.
    #[boxed]
    pub(super) async fn sqlite_statements(&self) -> Result<Vec<(String, String, String, String)>> {
        self.schema_text(
            "SELECT type, tbl_name, name, sql FROM sqlite_master \
             WHERE type IN ('table', 'index') AND sql IS NOT NULL AND tbl_name NOT IN \
             (SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'shadow') \
             ORDER BY type DESC, rowid"
                .to_owned(),
        )
        .await?
        .iter()
        .map(|r| Ok((text(r, 0)?, text(r, 1)?, text(r, 2)?, text(r, 3)?)))
        .collect()
    }
}

/// The schema a dump reads, and how it writes names.
#[derive(Clone, Copy)]
struct Scope<'a> {
    schemas: &'a [String],
    qualified: bool,
}

impl Scope<'_> {
    /// The test that a `pg_namespace n` is dumped.
    fn dumped(self) -> String {
        let names: Vec<String> = self.schemas.iter().map(|s| lit(s)).collect();
        format!(
            "n.nspname IN ({})",
            if names.is_empty() {
                "NULL".to_owned()
            } else {
                names.join(", ")
            }
        )
    }

    /// A table or view as the dump calls it, from its catalog name.
    fn full(self, name: &str) -> String {
        match self.schemas {
            [schema] if self.qualified => format!("{schema}.{name}"),
            _ => name.to_owned(),
        }
    }

    /// The SQL text of an object's own name, from its catalog name.
    fn named(self, name: &str) -> String {
        match self.schemas {
            [schema] if self.qualified => {
                format!("{} || '.' || quote_ident({name})", lit(&quote(schema)))
            }
            _ => format!("quote_ident({name})"),
        }
    }

    /// `text` without a dumped schema at its start.
    fn strip(self, text: &str) -> Option<&str> {
        self.schemas.iter().find_map(|schema| {
            text.strip_prefix(&format!("{}.", quote(schema)))
                .or_else(|| text.strip_prefix(&format!("{schema}.")))
        })
    }

    /// `text` without the dumped schema in front of the name after [`MARK`]:
    /// `pg_get_functiondef` and others always write it.
    fn unqualify(self, text: &str) -> String {
        let Some((head, name)) = text.split_once(MARK) else {
            return text.to_owned();
        };
        let name = self.strip(name).filter(|_| !self.qualified).unwrap_or(name);
        format!("{head}{name}")
    }

    /// `text`, an identity like `c on public.t`, without the dumped schema anywhere in it.
    fn unqualify_all(self, text: &str) -> String {
        if self.qualified {
            return text.to_owned();
        }
        let mut out = String::new();
        let mut rest = text;
        while !rest.is_empty() {
            let boundary = out
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric() && !matches!(c, '_' | '$' | '"' | '.'));
            if boundary {
                rest = self.strip(rest).unwrap_or(rest);
            }
            let mut chars = rest.chars();
            out.extend(chars.next());
            rest = chars.as_str();
        }
        out
    }

    /// Types, collations, functions, and the checks of domains that are `NOT VALID`:
    /// `(key, kind, name, statement)`.
    fn definitions_sql(self) -> String {
        let dumped = self.dumped();
        let named = self.named("t.typname");
        let multirange = self.named("m.typname");
        let own_type = own("pg_type", "t.oid");
        let own_function = own("pg_proc", "p.oid");
        let collation = self.named("o.collname");
        let own_collation = own("pg_collation", "o.oid");
        let aggregate = self.named("p.proname");
        format!(
            "SELECT 'oid pg_collation ' || o.oid, 'collation', o.collname::text, \
                    'CREATE COLLATION ' || {collation} || ' (provider = ' || \
                    CASE o.collprovider WHEN 'i' THEN 'icu' WHEN 'b' THEN 'builtin' ELSE 'libc' END || \
                    CASE WHEN o.collprovider = 'c' AND o.collcollate <> o.collctype \
                         THEN ', lc_collate = ' || quote_literal(o.collcollate) || ', lc_ctype = ' || quote_literal(o.collctype) \
                         ELSE ', locale = ' || quote_literal(COALESCE(to_jsonb(o) ->> 'colllocale', \
                              to_jsonb(o) ->> 'colliculocale', o.collcollate)) END || \
                    COALESCE(', rules = ' || quote_literal(to_jsonb(o) ->> 'collicurules'), '') || \
                    CASE WHEN o.collisdeterministic THEN '' ELSE ', deterministic = false' END || ')', 0 AS o \
             FROM pg_collation o JOIN pg_namespace n ON n.oid = o.collnamespace WHERE {dumped} AND {own_collation} \
             UNION ALL \
             SELECT 'oid pg_type ' || t.oid, 'type', t.typname::text, \
                    'CREATE TYPE ' || {named} || ' AS (' || COALESCE((SELECT string_agg( \
                        quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod) || \
                        CASE WHEN a.attcollation <> 0 AND a.attcollation <> at.typcollation \
                             THEN ' COLLATE ' || a.attcollation::regcollation ELSE '' END, \
                        ', ' ORDER BY a.attnum) \
                      FROM pg_attribute a JOIN pg_type at ON at.oid = a.atttypid \
                      WHERE a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped), '') || ')', 1 \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             JOIN pg_class c ON c.oid = t.typrelid \
             WHERE {dumped} AND t.typtype = 'c' AND c.relkind = 'c' AND {own_type} \
             UNION ALL \
             SELECT 'oid pg_type ' || t.oid, 'domain', t.typname::text, \
                    'CREATE DOMAIN ' || {named} || ' AS ' || format_type(t.typbasetype, t.typtypmod) || \
                    CASE WHEN t.typcollation <> 0 AND t.typcollation <> b.typcollation \
                         THEN ' COLLATE ' || t.typcollation::regcollation ELSE '' END || \
                    COALESCE(' DEFAULT ' || COALESCE(pg_get_expr(t.typdefaultbin, 0), quote_literal(t.typdefault)), '') || \
                    CASE WHEN t.typnotnull THEN ' NOT NULL' ELSE '' END || \
                    COALESCE((SELECT string_agg(' CONSTRAINT ' || quote_ident(k.conname) || ' ' || \
                                                pg_get_constraintdef(k.oid), '' ORDER BY k.conname) \
                              FROM pg_constraint k WHERE k.contypid = t.oid AND k.contype = 'c' AND k.convalidated), ''), 1 \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             JOIN pg_type b ON b.oid = t.typbasetype \
             WHERE {dumped} AND t.typtype = 'd' AND {own_type} \
             UNION ALL \
             SELECT 'oid pg_type ' || t.oid, 'range type', t.typname::text, \
                    'CREATE TYPE ' || {named} || ' AS RANGE (subtype = ' || format_type(r.rngsubtype, NULL) || \
                    CASE WHEN NOT oc.opcdefault THEN ', subtype_opclass = ' || quote_ident(ocn.nspname) || '.' || quote_ident(oc.opcname) ELSE '' END || \
                    CASE WHEN r.rngcollation <> 0 AND r.rngcollation <> b.typcollation \
                         THEN ', collation = ' || r.rngcollation::regcollation ELSE '' END || \
                    CASE WHEN r.rngsubdiff <> 0 THEN ', subtype_diff = ' || r.rngsubdiff::regproc ELSE '' END || \
                    COALESCE((SELECT ', multirange_type_name = ' || {multirange} FROM pg_type m \
                              WHERE m.oid::text = to_jsonb(r) ->> 'rngmultitypid'), '') || ')', 1 \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             JOIN pg_range r ON r.rngtypid = t.oid JOIN pg_type b ON b.oid = r.rngsubtype \
             JOIN pg_opclass oc ON oc.oid = r.rngsubopc JOIN pg_namespace ocn ON ocn.oid = oc.opcnamespace \
             WHERE {dumped} AND t.typtype = 'r' AND {own_type} \
             UNION ALL \
             SELECT 'oid pg_proc ' || p.oid, CASE p.prokind WHEN 'p' THEN 'procedure' ELSE 'function' END, \
                    p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')', \
                    regexp_replace(pg_get_functiondef(p.oid), '^(CREATE OR REPLACE (FUNCTION|PROCEDURE) )', E'\\\\1\\x01'), 2 \
             FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE {dumped} AND p.prokind <> 'a' AND {own_function} \
             UNION ALL \
             SELECT 'oid pg_proc ' || p.oid, 'aggregate', \
                    p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')', \
                    'CREATE AGGREGATE ' || {aggregate} || '(' || \
                    COALESCE(NULLIF(pg_get_function_arguments(p.oid), ''), '*') || ') (SFUNC = ' || g.aggtransfn || \
                    ', STYPE = ' || format_type(g.aggtranstype, NULL) || {AGGREGATE_OPTIONS} || ')', 3 \
             FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace JOIN pg_aggregate g ON g.aggfnoid = p.oid \
             WHERE {dumped} AND {own_function} \
             UNION ALL \
             SELECT 'oid pg_type ' || t.oid, 'check', k.conname::text, \
                    'ALTER DOMAIN ' || {named} || ' ADD CONSTRAINT ' || quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid), 4 \
             FROM pg_constraint k JOIN pg_type t ON t.oid = k.contypid JOIN pg_namespace n ON n.oid = t.typnamespace \
             WHERE {dumped} AND NOT k.convalidated AND {own_type} \
             ORDER BY 5, 3"
        )
    }

    /// Sequences: `(oid, name, statement, options that are not the defaults, owner table, owner
    /// column, how it is owned, the owner's name, `UNLOGGED`, the name its column gives it, if it has
    /// another, whether its column's default draws from it, its column's type)`.
    fn sequences_sql(self) -> String {
        let dumped = self.dumped();
        let named = self.named("c.relname");
        // The bounds a sequence of its type gets when none are given.
        let top = "CASE q.seqtypid WHEN 'smallint'::regtype THEN 32767 WHEN 'integer'::regtype \
                   THEN 2147483647 ELSE 9223372036854775807 END";
        format!(
            "SELECT 'oid pg_class ' || c.oid, c.relname::text, {named}, format_type(q.seqtypid, NULL), \
                    CASE WHEN q.seqincrement <> 1 THEN ' INCREMENT BY ' || q.seqincrement ELSE '' END || \
                    CASE WHEN q.seqincrement < 0 OR q.seqmin <> 1 THEN ' MINVALUE ' || q.seqmin ELSE '' END || \
                    CASE WHEN q.seqincrement < 0 OR q.seqmax <> {top} THEN ' MAXVALUE ' || q.seqmax ELSE '' END || \
                    CASE WHEN q.seqincrement < 0 OR q.seqstart <> 1 OR q.seqmin <> 1 THEN ' START WITH ' || q.seqstart ELSE '' END || \
                    CASE WHEN q.seqcache <> 1 THEN ' CACHE ' || q.seqcache ELSE '' END || \
                    CASE WHEN q.seqcycle THEN ' CYCLE' ELSE '' END, \
                    oc.relname::text, a.attname::text, d.deptype::text, \
                    quote_ident(ocn.nspname) || '.' || quote_ident(oc.relname), \
                    CASE WHEN to_jsonb(c) ->> 'relpersistence' = 'u' THEN 'UNLOGGED ' ELSE '' END, \
                    CASE WHEN {renamed} THEN {made} END, \
                    EXISTS (SELECT 1 FROM pg_attrdef f JOIN pg_depend fd ON fd.classid = 'pg_attrdef'::regclass \
                            AND fd.objid = f.oid AND fd.refclassid = 'pg_class'::regclass AND fd.refobjid = c.oid \
                            WHERE f.adrelid = d.refobjid AND f.adnum = d.refobjsubid)::text, format_type(a.atttypid, NULL) \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             JOIN pg_sequence q ON q.seqrelid = c.oid \
             LEFT JOIN pg_depend d ON d.classid = 'pg_class'::regclass AND d.objid = c.oid \
                  AND d.refclassid = 'pg_class'::regclass AND d.refobjsubid > 0 AND d.deptype IN ('a', 'i') \
             LEFT JOIN pg_class oc ON oc.oid = d.refobjid LEFT JOIN pg_namespace ocn ON ocn.oid = oc.relnamespace \
             LEFT JOIN pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid \
             WHERE {dumped} AND {own} ORDER BY c.relname",
            own = own("pg_class", "c.oid"),
            renamed = RENAMED_SEQUENCE,
            made = self.named("oc.relname || '_' || a.attname || '_seq'"),
        )
    }

    /// One row of [`Scope::sequences_sql`]. A sequence its column makes (`serial`, identity) is
    /// not written, only its settings.
    fn sequence(self, r: &Row, tables: &[DbTable], out: &mut Found) -> Result<()> {
        let (key, name, named) = (text(r, 0)?, text(r, 1)?, text(r, 2)?);
        let (ty, options) = (text(r, 3)?, text(r, 4)?);
        let used_by = r.get_string(5)?.zip(r.get_string(6)?);
        let after = |sql: String| DumpObject {
            kind: "sequence".to_owned(),
            name: name.clone(),
            sql,
            key: key.clone(),
            after: true,
        };
        if let Some((table, column)) = &used_by {
            let Some(table) = tables.iter().find(|t| t.name == *table) else {
                return Ok(());
            };
            let table_name = if self.qualified {
                text(r, 8)?
            } else {
                quote(&table.name)
            };
            let identity = text(r, 7)? == "i";
            // A column may own more sequences than the one it draws from.
            let made_for = text(r, 12)?;
            let serial = text(r, 11)? == "true"
                && matches!(made_for.as_str(), "smallint" | "integer" | "bigint")
                && table
                    .columns
                    .iter()
                    .any(|c| c.name == *column && c.serial && !c.null);
            if serial && !identity {
                out.serial.insert((table.name.clone(), column.clone()));
            }
            let of_type = if serial && made_for != ty {
                format!(" AS {ty}")
            } else {
                String::new()
            };
            let options = format!("{of_type}{options}");
            if identity || serial {
                out.dependencies.push(Need {
                    dependent: key.clone(),
                    part: (MADE.to_owned(), String::new()),
                    needed: relation_key(&self.full(&table.name)),
                    ..Need::default()
                });
                let made = r.get_string(10)?;
                let renamed = made.is_some();
                if let Some(made) = made {
                    out.objects.push(after(format!(
                        "ALTER SEQUENCE {made} RENAME TO {}",
                        quote(&name)
                    )));
                }
                if options.is_empty() {
                    return Ok(());
                }
                let restart = if options.contains(" START WITH ") {
                    " RESTART"
                } else {
                    ""
                };
                let sql = if identity {
                    let mut set = String::new();
                    for option in split_options(&options) {
                        let _ = write!(set, " SET {option}");
                    }
                    format!(
                        "ALTER TABLE {table_name} ALTER COLUMN {}{set}{restart}",
                        quote(column)
                    )
                } else {
                    // `serial` names its sequence itself: `t_c_seq`, whatever number this one has
                    // behind that.
                    let made = named.trim_end_matches('"');
                    let made = if renamed {
                        made
                    } else {
                        made.trim_end_matches(|c: char| c.is_ascii_digit())
                    };
                    let quoted = if named.ends_with('"') { "\"" } else { "" };
                    format!("ALTER SEQUENCE {made}{quoted}{options}{restart}")
                };
                out.objects.push(after(sql));
                return Ok(());
            }
            out.objects.push(after(format!(
                "ALTER SEQUENCE {named} OWNED BY {table_name}.{}",
                quote(column)
            )));
        }
        let of_type = if ty == "bigint" {
            String::new()
        } else {
            format!(" AS {ty}")
        };
        out.objects.push(DumpObject {
            sql: format!("CREATE {}SEQUENCE {named}{of_type}{options}", text(r, 9)?),
            after: false,
            ..after(String::new())
        });
        Ok(())
    }

    /// What belongs to a table or a view: `(relation, kind, name, statement)`.
    #[allow(clippy::too_many_lines, reason = "one query a kind of object")]
    fn attachments_sql(self) -> String {
        let dumped = self.dumped();
        let key = lit(KEY);
        let table = self.named("c.relname");
        let options = "string_agg(quote_ident(split_part(o, '=', 1)) || ' = ' || \
                       quote_literal(substr(o, strpos(o, '=') + 1)), ', ')";
        // `TABLE t` or `MATERIALIZED VIEW v`, both of which keep the settings of a column. What
        // inherits from a table has its own.
        let kept = format!(
            "CASE WHEN c.relkind = 'm' THEN 'MATERIALIZED VIEW ' \
                  WHEN EXISTS (SELECT 1 FROM pg_inherits h WHERE h.inhparent = c.oid) THEN 'TABLE ONLY ' \
                  ELSE 'TABLE ' END || {table}"
        );
        let from =
            format!("FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace AND {dumped}");
        // One `SELECT` per kind, in the order they are written.
        let selects = [
            format!(
                "'derived foreign key', k.conname::text, '' {from} \
                 JOIN pg_constraint k ON k.conrelid = c.oid AND k.contype = 'f' \
                 JOIN pg_constraint p ON p.oid = k.conparentid AND p.conrelid = k.conrelid"
            ),
            format!(
                "'inherited', a.attname::text, '' {from} JOIN pg_attribute a ON a.attrelid = c.oid WHERE {INHERITED}"
            ),
            format!(
                "'inherited', k.conname::text, '' {from} JOIN pg_constraint k ON k.conrelid = c.oid \
                 WHERE c.relkind = 'r' AND NOT c.relispartition AND k.contype = 'c' AND NOT k.conislocal"
            ),
            format!(
                "'index', i.relname::text, pg_get_indexdef(i.oid, 0, true) \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid \
                 WHERE c.relkind IN ('r', 'p') AND (x.indexprs IS NOT NULL OR EXISTS ( \
                   SELECT 1 FROM generate_series(0, x.indnkeyatts - 1) g JOIN pg_attribute a \
                   ON a.attrelid = c.oid AND a.attnum = x.indkey[g] AND a.attcollation <> x.indcollation[g]) \
                   OR EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = i.oid AND a.attoptions IS NOT NULL) \
                   OR (SELECT count(*) <> count(DISTINCT k) FROM unnest(x.indkey::int2[]) k))"
            ),
            // `CHECK .. NO INHERIT`, `EXCLUDE .. INCLUDE`, `MATCH FULL`, `ON DELETE SET NULL (column)`.
            format!(
                "'constraint', k.conname::text, 'ALTER TABLE ' || {table} || ' ADD CONSTRAINT ' || \
                 quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid) \
                 {from} JOIN pg_constraint k ON k.conrelid = c.oid AND k.conparentid = 0 \
                 WHERE c.relkind IN ('r', 'p') AND ((k.contype = 'c' AND k.connoinherit) OR \
                   (k.contype = 'x' AND EXISTS (SELECT 1 FROM pg_index x WHERE x.indexrelid = k.conindid AND x.indnatts <> x.indnkeyatts)) OR (k.contype = 'f' AND \
                   (k.confmatchtype = 'f' OR to_jsonb(k) ->> 'confdelsetcols' IS NOT NULL OR {PERIOD_KEY})))"
            ),
            // `PRIMARY KEY (..) INCLUDE (..)` and `DEFERRABLE`, in the place of the key the DSL makes.
            format!(
                "{key}, k.conname::text, 'ALTER TABLE ' || {table} || ' DROP CONSTRAINT ' || \
                 quote_ident(left(c.relname, 58) || '_pkey') || ', ADD CONSTRAINT ' || quote_ident(k.conname) || ' ' || \
                 pg_get_constraintdef(k.oid) \
                 {from} JOIN pg_constraint k ON k.conrelid = c.oid AND k.contype = 'p' \
                 JOIN pg_index x ON x.indexrelid = k.conindid \
                 WHERE c.relkind IN ('r', 'p') AND {SPECIAL_KEY}"
            ),
            format!(
                "{key}, k.conname::text, 'ALTER TABLE ' || {table} || ' ADD CONSTRAINT ' || \
                 quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid) \
                 {from} JOIN pg_constraint k ON k.conrelid = c.oid AND k.contype = 'u' \
                 JOIN pg_index x ON x.indexrelid = k.conindid \
                 WHERE c.relkind IN ('r', 'p') AND (x.indnatts <> x.indnkeyatts OR {PERIOD_KEY})"
            ),
            // The DSL names no primary key, and PostgreSQL calls it `<table>_pkey`.
            format!(
                "'primary key', k.conname::text, 'ALTER TABLE ' || {table} || ' RENAME CONSTRAINT ' || \
                 quote_ident(c.relname || '_pkey') || ' TO ' || quote_ident(k.conname) \
                 {from} JOIN pg_constraint k ON k.conrelid = c.oid AND k.contype = 'p' \
                 JOIN pg_index x ON x.indexrelid = k.conindid \
                 WHERE c.relkind IN ('r', 'p') AND NOT ({SPECIAL_KEY}) AND k.conname <> c.relname || '_pkey' \
                   AND octet_length(c.relname) <= 58 AND NOT EXISTS (SELECT 1 FROM pg_class o \
                     WHERE o.relnamespace = c.relnamespace AND o.relname = c.relname || '_pkey')"
            ),
            format!("'unlogged', c.relname::text, '' {from} WHERE c.relkind IN ('r', 'p') AND c.relpersistence = 'u'"),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER TABLE ' || {table} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET GENERATED ALWAYS' \
                 {from} JOIN pg_attribute a ON a.attrelid = c.oid AND a.attidentity = 'a' AND NOT a.attisdropped \
                 WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition"
            ),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER ' || {kept} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET STORAGE ' || \
                 CASE a.attstorage WHEN 'p' THEN 'PLAIN' WHEN 'e' THEN 'EXTERNAL' WHEN 'm' THEN 'MAIN' ELSE 'EXTENDED' END \
                 {from} JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
                 JOIN pg_type t ON t.oid = a.atttypid AND t.typstorage <> a.attstorage WHERE c.relkind IN ('r', 'p', 'm')"
            ),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER ' || {kept} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET COMPRESSION ' || \
                 CASE to_jsonb(a) ->> 'attcompression' WHEN 'p' THEN 'pglz' ELSE 'lz4' END \
                 {from} JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
                 AND to_jsonb(a) ->> 'attcompression' IN ('p', 'l') WHERE c.relkind IN ('r', 'p', 'm')"
            ),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER ' || {kept} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET (' || \
                 (SELECT {options} FROM unnest(a.attoptions) o WHERE {DISTINCT}) || ')' \
                 {from} JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
                 AND EXISTS (SELECT 1 FROM unnest(a.attoptions) o WHERE {DISTINCT}) WHERE c.relkind IN ('r', 'p', 'm')"
            ),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER VIEW ' || {table} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET DEFAULT ' || \
                 pg_get_expr(d.adbin, d.adrelid) \
                 {from} JOIN pg_attrdef d ON d.adrelid = c.oid \
                 JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.adnum WHERE c.relkind = 'v'"
            ),
            format!(
                "'table of a type', c.relname::text, 'ALTER TABLE ' || {table} || ' OF ' || format_type(c.reloftype, NULL) \
                 {from} WHERE c.reloftype <> 0"
            ),
            format!(
                "'column', c.relname || '.' || a.attname, \
                 'ALTER ' || {kept} || ' ALTER COLUMN ' || quote_ident(a.attname) || ' SET STATISTICS ' || a.attstattarget \
                 {from} JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
                 AND a.attstattarget >= 0 WHERE c.relkind IN ('r', 'p', 'm')"
            ),
            format!(
                "'storage options', c.relname::text, 'ALTER ' || CASE c.relkind WHEN 'v' THEN 'VIEW ' \
                 WHEN 'm' THEN 'MATERIALIZED VIEW ' ELSE 'TABLE ' END || {table} || ' SET (' || \
                 (SELECT {options} FROM unnest(c.reloptions) o) || ')' \
                 {from} WHERE c.relkind IN ('r', 'p', 'v', 'm') AND cardinality(c.reloptions) > 0"
            ),
            format!(
                "'storage options', c.relname::text, 'ALTER ' || {kept} || ' SET (' || \
                 (SELECT string_agg('toast.' || quote_ident(split_part(o, '=', 1)) || ' = ' || \
                         quote_literal(substr(o, strpos(o, '=') + 1)), ', ') FROM unnest(s.reloptions) o) || ')' \
                 {from} JOIN pg_class s ON s.oid = c.reltoastrelid AND cardinality(s.reloptions) > 0 \
                 WHERE c.relkind IN ('r', 'm')"
            ),
            format!(
                "'materialized view index', i.relname::text, pg_get_indexdef(i.oid, 0, true) \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid WHERE c.relkind = 'm'"
            ),
            format!(
                "'partition', c.relname::text, 'ALTER TABLE ' || p.oid::regclass || ' ATTACH PARTITION ' || {table} || ' ' || \
                 pg_get_expr(c.relpartbound, c.oid) \
                 {from} JOIN pg_inherits h ON h.inhrelid = c.oid JOIN pg_class p ON p.oid = h.inhparent \
                 WHERE c.relispartition AND c.relkind IN ('r', 'p')"
            ),
            format!(
                "'attached', i.relname::text, '' {from} JOIN pg_index x ON x.indrelid = c.oid \
                 JOIN pg_class i ON i.oid = x.indexrelid WHERE i.relispartition"
            ),
            // `CREATE INDEX .. ON ONLY` a partitioned table, and the indexes attached to it since.
            format!(
                "'{ON_ONLY_INDEX}', i.relname::text, pg_get_indexdef(i.oid, 0, true) \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid WHERE {ON_ONLY}"
            ),
            format!(
                "'attached index', i.relname::text, 'ALTER INDEX ' || i.oid::regclass || ' ATTACH PARTITION ' || h.inhrelid::regclass \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid \
                 JOIN pg_inherits h ON h.inhparent = i.oid WHERE {ON_ONLY}"
            ),
            format!(
                "'storage options', i.relname::text, 'ALTER INDEX ' || {} || ' SET (' || \
                 (SELECT {options} FROM unnest(i.reloptions) o) || ')' \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid \
                 WHERE c.relkind IN ('r', 'p') AND NOT ({ON_ONLY}) AND cardinality(i.reloptions) > 0",
                self.named("i.relname")
            ),
            format!(
                "'index column', i.relname || '.' || a.attnum, 'ALTER INDEX ' || {} || ' ALTER COLUMN ' || a.attnum || \
                 ' SET STATISTICS ' || a.attstattarget \
                 {from} JOIN pg_index x ON x.indrelid = c.oid JOIN pg_class i ON i.oid = x.indexrelid \
                 JOIN pg_attribute a ON a.attrelid = i.oid AND a.attnum > 0 AND a.attstattarget >= 0 \
                 WHERE c.relkind IN ('r', 'p', 'm')",
                self.named("i.relname")
            ),
            format!(
                "'replica identity', c.relname::text, 'ALTER TABLE ' || {table} || ' REPLICA IDENTITY ' || \
                 CASE c.relreplident WHEN 'f' THEN 'FULL' WHEN 'n' THEN 'NOTHING' ELSE 'USING INDEX ' || \
                 quote_ident((SELECT i.relname FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid \
                              WHERE x.indrelid = c.oid AND x.indisreplident)) END \
                 {from} WHERE c.relkind IN ('r', 'p') AND c.relreplident <> 'd'"
            ),
            format!(
                "'clustered index', i.relname::text, 'ALTER ' || \
                 CASE c.relkind WHEN 'm' THEN 'MATERIALIZED VIEW ' ELSE 'TABLE ' END || {table} || \
                 ' CLUSTER ON ' || quote_ident(i.relname) \
                 {from} JOIN pg_index x ON x.indrelid = c.oid AND x.indisclustered \
                 JOIN pg_class i ON i.oid = x.indexrelid"
            ),
            format!(
                "'statistics', e.stxname::text, regexp_replace(pg_get_statisticsobjdef(e.oid), '^(CREATE STATISTICS )', E'\\\\1\\x01') \
                 {from} JOIN pg_statistic_ext e ON e.stxrelid = c.oid"
            ),
            format!(
                "'statistics', e.stxname::text, 'ALTER STATISTICS ' || {} || ' SET STATISTICS ' || (to_jsonb(e) ->> 'stxstattarget') \
                 {from} JOIN pg_statistic_ext e ON e.stxrelid = c.oid AND (to_jsonb(e) ->> 'stxstattarget')::int >= 0",
                self.named("e.stxname")
            ),
            format!(
                "'rule', r.rulename::text, rtrim(pg_get_ruledef(r.oid, true), ';') \
                 {from} JOIN pg_rewrite r ON r.ev_class = c.oid AND r.rulename <> '_RETURN'"
            ),
            format!(
                "'trigger', t.tgname::text, pg_get_triggerdef(t.oid, true) \
                 {from} JOIN pg_trigger t ON t.tgrelid = c.oid AND NOT t.tgisinternal \
                 AND COALESCE(to_jsonb(t) ->> 'tgparentid', '0') = '0'"
            ),
            format!(
                "'trigger', t.tgname::text, 'ALTER TABLE ' || {table} || CASE t.tgenabled WHEN 'D' THEN ' DISABLE TRIGGER ' \
                 WHEN 'R' THEN ' ENABLE REPLICA TRIGGER ' ELSE ' ENABLE ALWAYS TRIGGER ' END || quote_ident(t.tgname) \
                 {from} JOIN pg_trigger t ON t.tgrelid = c.oid AND NOT t.tgisinternal AND t.tgenabled <> 'O' \
                 AND COALESCE(to_jsonb(t) ->> 'tgparentid', '0') = '0' WHERE c.relkind IN ('r', 'p')"
            ),
            // The statement before this one sets the trigger on every partition too.
            format!(
                "'trigger', t.tgname::text, 'ALTER TABLE ONLY ' || {table} || CASE t.tgenabled WHEN 'D' THEN ' DISABLE TRIGGER ' \
                 WHEN 'R' THEN ' ENABLE REPLICA TRIGGER ' WHEN 'A' THEN ' ENABLE ALWAYS TRIGGER ' ELSE ' ENABLE TRIGGER ' END || \
                 quote_ident(t.tgname) \
                 {from} JOIN pg_trigger t ON t.tgrelid = c.oid AND NOT t.tgisinternal \
                 AND COALESCE(to_jsonb(t) ->> 'tgparentid', '0') <> '0' \
                 WHERE c.relkind IN ('r', 'p') AND t.tgenabled <> ( \
                     WITH RECURSIVE above(parent, enabled) AS ( \
                         SELECT to_jsonb(t) ->> 'tgparentid', t.tgenabled \
                         UNION ALL SELECT to_jsonb(p) ->> 'tgparentid', p.tgenabled \
                         FROM above JOIN pg_trigger p ON p.oid = above.parent::oid) \
                     SELECT enabled FROM above WHERE parent = '0')"
            ),
            format!("'row level security', c.relname::text, 'ALTER TABLE ' || {table} || ' ENABLE ROW LEVEL SECURITY' {from} WHERE c.relrowsecurity"),
            format!("'row level security', c.relname::text, 'ALTER TABLE ' || {table} || ' FORCE ROW LEVEL SECURITY' {from} WHERE c.relforcerowsecurity"),
            format!(
                "'policy', p.polname::text, 'CREATE POLICY ' || quote_ident(p.polname) || ' ON ' || {table} || \
                 CASE WHEN p.polpermissive THEN '' ELSE ' AS RESTRICTIVE' END || \
                 CASE p.polcmd WHEN 'r' THEN ' FOR SELECT' WHEN 'a' THEN ' FOR INSERT' WHEN 'w' THEN ' FOR UPDATE' \
                      WHEN 'd' THEN ' FOR DELETE' ELSE '' END || \
                 COALESCE((SELECT ' TO ' || string_agg(quote_ident(g.rolname), ', ' ORDER BY g.rolname) \
                           FROM pg_roles g WHERE g.oid = ANY (p.polroles)), '') || \
                 COALESCE(' USING (' || pg_get_expr(p.polqual, p.polrelid) || ')', '') || \
                 COALESCE(' WITH CHECK (' || pg_get_expr(p.polwithcheck, p.polrelid) || ')', '') \
                 {from} JOIN pg_policy p ON p.polrelid = c.oid"
            ),
        ];
        let union: Vec<String> = selects
            .iter()
            .enumerate()
            .map(|(i, select)| format!("SELECT {i}, c.relname::text, {select}"))
            .collect();
        format!(
            "SELECT relation, kind, name, sql FROM ({}) q(o, relation, kind, name, sql) \
             ORDER BY o, relation, name",
            union.join(" UNION ALL ")
        )
    }

    /// The comments the DSL has no word for: `(relation, key, object type, identity, comment)`.
    fn comments_sql(self) -> String {
        let dumped = self.dumped();
        // Of a schema the dump does not write, its name is not known to the one who loads it.
        let schema = if self.qualified {
            dumped.clone()
        } else {
            format!("{dumped} AND n.nspname = 'public'")
        };
        let joined = "JOIN pg_namespace n ON n.oid = c.relnamespace";
        format!(
            "WITH o(relation, key, class, id, sub) AS ( \
               SELECT c.relname::text, '', 'pg_class'::regclass::oid, c.oid, a.attnum::int FROM pg_class c {joined} \
               JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
               WHERE {dumped} AND c.relkind IN ('v', 'm') \
               UNION ALL SELECT c.relname::text, '', 'pg_class'::regclass, c.oid, 0 FROM pg_class c {joined} \
               WHERE {dumped} AND c.relkind IN ('v', 'm') \
               UNION ALL SELECT c.relname::text, '', 'pg_class'::regclass, x.indexrelid, 0 FROM pg_index x \
               JOIN pg_class c ON c.oid = x.indrelid {joined} WHERE {dumped} AND (c.relkind = 'm' OR {ON_ONLY}) \
               UNION ALL SELECT c.relname::text, '', 'pg_constraint'::regclass, k.oid, 0 FROM pg_constraint k \
               JOIN pg_class c ON c.oid = k.conrelid {joined} \
               WHERE {dumped} AND k.conparentid = 0 AND k.contype IN ('c', 'u', 'x', 'p', 'f') \
               UNION ALL SELECT c.relname::text, '', 'pg_trigger'::regclass, t.oid, 0 FROM pg_trigger t \
               JOIN pg_class c ON c.oid = t.tgrelid {joined} WHERE {dumped} \
               UNION ALL SELECT c.relname::text, '', 'pg_policy'::regclass, p.oid, 0 FROM pg_policy p \
               JOIN pg_class c ON c.oid = p.polrelid {joined} WHERE {dumped} \
               UNION ALL SELECT c.relname::text, '', 'pg_rewrite'::regclass, r.oid, 0 FROM pg_rewrite r \
               JOIN pg_class c ON c.oid = r.ev_class {joined} WHERE {dumped} AND r.rulename <> '_RETURN' \
               UNION ALL SELECT c.relname::text, '', 'pg_statistic_ext'::regclass, e.oid, 0 FROM pg_statistic_ext e \
               JOIN pg_class c ON c.oid = e.stxrelid {joined} WHERE {dumped} \
               UNION ALL SELECT oc.relname::text, '', 'pg_class'::regclass, c.oid, 0 FROM pg_class c {joined} \
               JOIN pg_depend d ON d.classid = 'pg_class'::regclass AND d.objid = c.oid AND d.refclassid = 'pg_class'::regclass \
                    AND d.refobjsubid > 0 AND d.deptype IN ('a', 'i') JOIN pg_class oc ON oc.oid = d.refobjid \
               JOIN pg_attribute a ON a.attrelid = oc.oid AND a.attnum = d.refobjsubid WHERE {dumped} AND c.relkind = 'S' \
                    AND ((c.relname = oc.relname || '_' || a.attname || '_seq') OR ({RENAMED_SEQUENCE})) \
               UNION ALL SELECT '', 'oid pg_class ' || c.oid, 'pg_class'::regclass, c.oid, 0 FROM pg_class c {joined} \
               WHERE {dumped} AND c.relkind = 'S' AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass \
                    AND d.objid = c.oid AND d.refclassid = 'pg_class'::regclass AND d.refobjsubid > 0 AND d.deptype IN ('a', 'i')) \
               UNION ALL SELECT '', 'oid pg_type ' || c.reltype, 'pg_class'::regclass, c.oid, a.attnum::int FROM pg_class c {joined} \
               JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
               WHERE {dumped} AND c.relkind = 'c' \
               UNION ALL SELECT '', 'oid pg_proc ' || p.oid, 'pg_proc'::regclass, p.oid, 0 FROM pg_proc p \
               JOIN pg_namespace n ON n.oid = p.pronamespace WHERE {dumped} \
               UNION ALL SELECT '', 'oid pg_collation ' || o.oid, 'pg_collation'::regclass, o.oid, 0 FROM pg_collation o \
               JOIN pg_namespace n ON n.oid = o.collnamespace WHERE {dumped} \
               UNION ALL SELECT '', CASE t.typtype WHEN 'e' THEN 'enum' ELSE 'oid pg_type ' || t.oid END, 'pg_type'::regclass, t.oid, 0 \
               FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace WHERE {dumped} \
               UNION ALL SELECT '', 'oid pg_type ' || t.oid, 'pg_constraint'::regclass, k.oid, 0 FROM pg_constraint k \
               JOIN pg_type t ON t.oid = k.contypid JOIN pg_namespace n ON n.oid = t.typnamespace WHERE {dumped} \
               UNION ALL SELECT '', 'schema', 'pg_namespace'::regclass, n.oid, 0 FROM pg_namespace n WHERE {schema} \
               UNION ALL SELECT '', 'extension', 'pg_extension'::regclass, e.oid, 0 FROM pg_extension e WHERE e.oid >= 16384 \
             ) SELECT o.relation, o.key, \
                      upper(CASE WHEN i.type LIKE '%column' THEN 'column' WHEN i.type LIKE '% constraint' THEN 'constraint' \
                                 WHEN i.type = 'composite type' THEN 'type' WHEN i.type = 'statistics object' THEN 'statistics' \
                                 ELSE i.type END), \
                      CASE i.type WHEN 'domain constraint' THEN (SELECT quote_ident(k.conname) || ' ON DOMAIN ' || k.contypid::regtype \
                                  FROM pg_constraint k WHERE k.oid = o.id) ELSE i.identity END, d.description \
             FROM o JOIN pg_description d ON d.classoid = o.class AND d.objoid = o.id AND d.objsubid = o.sub, \
             LATERAL pg_identify_object(o.class, o.id, o.sub) i \
             WHERE (o.key <> 'schema' OR i.identity <> 'public' OR d.description <> 'standard public schema') \
               AND (o.key <> 'extension' OR NOT EXISTS (SELECT 1 FROM pg_extension e JOIN pg_available_extensions v ON v.name = e.extname \
                                                        WHERE e.oid = o.id AND v.comment = d.description)) \
             ORDER BY 3, 4"
        )
    }

    /// What needs what: the columns of [`Need`]. A column, a primary key, a generated column, a
    /// view's rule or an array type stands for the whole object.
    fn dependencies_sql(self) -> String {
        // A table outside the dump keeps its schema, so that it is not taken for one inside.
        let full = |name: &str| {
            if self.qualified {
                // `o."a.b"`, as `quote_dotted_names` has it.
                format!(
                    "n.nspname || '.' || CASE WHEN {name} LIKE '%.%' THEN quote_ident({name}) ELSE {name} END"
                )
            } else {
                format!(
                    "CASE WHEN {} THEN '' ELSE n.nspname || '.' END || {name}",
                    self.dumped()
                )
            }
        };
        let (relation, enumeration) = (full("r.relname"), full("t.typname"));
        // What a constraint is to its table. A primary key is never apart from it.
        let constraint = "CASE k.contype WHEN 'c' THEN 'check' WHEN 'u' THEN 'unique' WHEN 'x' THEN 'exclusion' \
                          WHEN 'f' THEN 'foreign key' WHEN 't' THEN 'trigger' ELSE '' END";
        // Another schema may change meanwhile, so nothing of it is deparsed.
        let dumped = self.dumped();
        format!(
            "WITH part(class, id, oclass, oid, part, name, self) AS ( \
               SELECT 'pg_class'::regclass::oid, oid, 'pg_class'::regclass::oid, oid, \
                      CASE relkind WHEN 'S' THEN 'owner' ELSE '' END, '', 0::oid FROM pg_class WHERE relkind IN ('r', 'p', 'v', 'm', 'S') \
               UNION ALL SELECT 'pg_class'::regclass, x.indexrelid, 'pg_class'::regclass, x.indrelid, \
                      CASE WHEN k.oid IS NULL THEN 'index' ELSE {constraint} END, COALESCE(k.conname, i.relname), COALESCE(k.oid, i.oid) \
                 FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid \
                 LEFT JOIN pg_constraint k ON k.conindid = i.oid AND k.contype IN ('p', 'u', 'x') \
               UNION ALL SELECT 'pg_class'::regclass, oid, 'pg_type'::regclass, reltype, '', '', 0 FROM pg_class WHERE relkind = 'c' \
               UNION ALL SELECT 'pg_attrdef'::regclass, d.oid, 'pg_class'::regclass, d.adrelid, \
                      CASE WHEN a.attgenerated = '' THEN 'default' ELSE '' END, a.attname, d.oid \
                 FROM pg_attrdef d JOIN pg_attribute a ON a.attrelid = d.adrelid AND a.attnum = d.adnum \
               UNION ALL SELECT 'pg_constraint'::regclass, k.oid, 'pg_class'::regclass, k.conrelid, {constraint}, k.conname, k.oid \
                 FROM pg_constraint k WHERE k.conrelid <> 0 \
               UNION ALL SELECT 'pg_constraint'::regclass, k.oid, 'pg_type'::regclass, k.contypid, {constraint}, k.conname, k.oid \
                 FROM pg_constraint k WHERE k.contypid <> 0 \
               UNION ALL SELECT 'pg_rewrite'::regclass, oid, 'pg_class'::regclass, ev_class, \
                      CASE rulename WHEN '_RETURN' THEN '' ELSE 'rule' END, rulename, 0 FROM pg_rewrite \
               UNION ALL SELECT 'pg_trigger'::regclass, oid, 'pg_class'::regclass, tgrelid, 'trigger', tgname, 0 FROM pg_trigger WHERE NOT tgisinternal \
               UNION ALL SELECT 'pg_policy'::regclass, oid, 'pg_class'::regclass, polrelid, 'policy', polname, 0 FROM pg_policy \
               UNION ALL SELECT 'pg_statistic_ext'::regclass, oid, 'pg_class'::regclass, stxrelid, 'statistics', stxname, 0 FROM pg_statistic_ext \
               UNION ALL SELECT 'pg_proc'::regclass, p.oid, COALESCE(d.refclassid, 'pg_proc'::regclass), COALESCE(d.refobjid, p.oid), '', '', 0 \
                 FROM pg_proc p LEFT JOIN pg_depend d ON d.classid = 'pg_proc'::regclass AND d.objid = p.oid \
                 AND d.refclassid = 'pg_type'::regclass AND d.deptype = 'i' \
               UNION ALL SELECT 'pg_type'::regclass, t.oid, \
                                CASE WHEN c.oid IS NULL OR c.relkind = 'c' THEN 'pg_type'::regclass ELSE 'pg_class'::regclass END, \
                                CASE WHEN c.oid IS NULL OR c.relkind = 'c' THEN b.oid ELSE c.oid END, '', '', 0 \
                 FROM pg_type t LEFT JOIN pg_type e ON e.typarray = t.oid \
                 LEFT JOIN pg_range r ON to_jsonb(r) ->> 'rngmultitypid' = COALESCE(e.oid, t.oid)::text \
                 JOIN pg_type b ON b.oid = COALESCE(r.rngtypid, e.oid, t.oid) \
                 LEFT JOIN pg_class c ON c.oid = b.typrelid \
             ), named(class, id, key, part, name, self, oclass, oid, dumped) AS MATERIALIZED ( \
               SELECT p.class, p.id, CASE WHEN r.relkind IN ('r', 'p', 'v', 'm') THEN 'rel ' || {relation} \
                                          WHEN t.typtype = 'e' THEN 'enum ' || {enumeration} \
                                          ELSE 'oid ' || p.oclass::regclass || ' ' || p.oid END, \
                      p.part, p.name, p.self, p.oclass, p.oid, COALESCE({dumped}, TRUE) \
               FROM part p LEFT JOIN pg_class r ON p.oclass = 'pg_class'::regclass AND r.oid = p.oid \
               LEFT JOIN pg_type t ON p.oclass = 'pg_type'::regclass AND t.oid = p.oid \
               LEFT JOIN pg_namespace n ON n.oid = COALESCE(r.relnamespace, t.typnamespace) \
             ) SELECT DISTINCT a.key, a.part, a.name, COALESCE(b.key, 'oid ' || d.refclassid::regclass || ' ' || d.refobjid), \
                      COALESCE(NULLIF(b.part, 'owner'), ''), COALESCE(b.name, ''), \
                      CASE WHEN a.part = 'index' THEN pg_get_indexdef(a.self, 0, true) \
                           WHEN a.part = 'default' THEN (SELECT 'ALTER TABLE ' || a.oid::regclass || ' ALTER COLUMN ' || \
                                quote_ident(a.name) || ' SET DEFAULT ' || pg_get_expr(f.adbin, f.adrelid) FROM pg_attrdef f WHERE f.oid = a.self) \
                           WHEN a.part IN ('check', 'unique', 'exclusion') THEN \
                                CASE a.oclass WHEN 'pg_type'::regclass THEN 'ALTER DOMAIN ' || a.oid::regtype \
                                     ELSE 'ALTER TABLE ' || a.oid::regclass END || \
                                ' ADD CONSTRAINT ' || quote_ident(a.name) || ' ' || pg_get_constraintdef(a.self) \
                           ELSE '' END \
               FROM pg_depend d JOIN named a ON a.class = d.classid AND a.id = d.objid \
               LEFT JOIN named b ON b.class = d.refclassid AND b.id = d.refobjid \
               WHERE a.dumped AND d.deptype NOT IN ('e', 'x') AND d.objid >= 16384 AND d.refobjid >= 16384 \
                 AND d.refclassid NOT IN ('pg_namespace'::regclass, 'pg_extension'::regclass) \
                 AND (a.key IS DISTINCT FROM b.key OR (b.part <> '' AND (a.part, a.name) <> (b.part, b.name))) \
                 AND NOT EXISTS (SELECT 1 FROM pg_depend x WHERE x.deptype = 'e' \
                                 AND x.classid = COALESCE(b.oclass, d.refclassid) AND x.objid = COALESCE(b.oid, d.refobjid)) \
               ORDER BY 1, 2, 3, 4, 5, 6"
        )
    }
}

/// The options of aggregate `p`, `g` that are not the defaults.
const AGGREGATE_OPTIONS: &str = "\
    CASE WHEN g.aggtransspace <> 0 THEN ', SSPACE = ' || g.aggtransspace ELSE '' END || \
    CASE WHEN g.aggfinalfn <> 0 THEN ', FINALFUNC = ' || g.aggfinalfn || \
         CASE WHEN g.aggfinalextra THEN ', FINALFUNC_EXTRA' ELSE '' END ELSE '' END || \
    CASE WHEN g.aggfinalmodify = CASE g.aggkind WHEN 'n' THEN 'r'::\"char\" ELSE 'w' END THEN '' \
         ELSE ', FINALFUNC_MODIFY = ' || CASE g.aggfinalmodify WHEN 'r' THEN 'READ_ONLY' WHEN 's' THEN 'SHAREABLE' ELSE 'READ_WRITE' END END || \
    CASE WHEN g.aggcombinefn <> 0 THEN ', COMBINEFUNC = ' || g.aggcombinefn ELSE '' END || \
    CASE WHEN g.aggserialfn <> 0 THEN ', SERIALFUNC = ' || g.aggserialfn ELSE '' END || \
    CASE WHEN g.aggdeserialfn <> 0 THEN ', DESERIALFUNC = ' || g.aggdeserialfn ELSE '' END || \
    COALESCE(', INITCOND = ' || quote_literal(g.agginitval), '') || \
    CASE WHEN g.aggmtransfn <> 0 THEN ', MSFUNC = ' || g.aggmtransfn || ', MINVFUNC = ' || g.aggminvtransfn || \
         ', MSTYPE = ' || format_type(g.aggmtranstype, NULL) || \
         CASE WHEN g.aggmtransspace <> 0 THEN ', MSSPACE = ' || g.aggmtransspace ELSE '' END || \
         CASE WHEN g.aggmfinalfn <> 0 THEN ', MFINALFUNC = ' || g.aggmfinalfn || \
              CASE WHEN g.aggmfinalextra THEN ', MFINALFUNC_EXTRA' ELSE '' END ELSE '' END || \
         CASE WHEN g.aggmfinalmodify = CASE g.aggkind WHEN 'n' THEN 'r'::\"char\" ELSE 'w' END THEN '' \
              ELSE ', MFINALFUNC_MODIFY = ' || CASE g.aggmfinalmodify WHEN 'r' THEN 'READ_ONLY' WHEN 's' THEN 'SHAREABLE' ELSE 'READ_WRITE' END END || \
         COALESCE(', MINITCOND = ' || quote_literal(g.aggminitval), '') ELSE '' END || \
    COALESCE((SELECT ', SORTOP = OPERATOR(' || quote_ident(sn.nspname) || '.' || so.oprname || ')' \
              FROM pg_operator so JOIN pg_namespace sn ON sn.oid = so.oprnamespace WHERE so.oid = g.aggsortop), '') || \
    CASE p.proparallel WHEN 's' THEN ', PARALLEL = SAFE' WHEN 'r' THEN ', PARALLEL = RESTRICTED' ELSE '' END || \
    CASE WHEN g.aggkind = 'h' THEN ', HYPOTHETICAL' ELSE '' END";

/// ` INCREMENT BY 5 START WITH 1000` as its single options.
fn split_options(options: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in options.split_whitespace() {
        match (word, out.last_mut()) {
            ("INCREMENT" | "MINVALUE" | "MAXVALUE" | "START" | "CACHE" | "CYCLE", _)
            | (_, None) => {
                out.push(word.to_owned());
            }
            (_, Some(last)) => {
                last.push(' ');
                last.push_str(word);
            }
        }
    }
    out
}

/// A key with `INCLUDE`, `DEFERRABLE` or `WITHOUT OVERLAPS` (`pg_constraint k`, `pg_index x`).
const SPECIAL_KEY: &str = "(x.indnatts <> x.indnkeyatts OR k.condeferrable \
     OR COALESCE(to_jsonb(k) ->> 'conperiod', 'false') = 'true')";

/// An index `x` that not every partition of the table `c` has.
const ON_ONLY: &str = "c.relkind = 'p' AND NOT x.indisvalid \
     AND NOT EXISTS (SELECT 1 FROM pg_constraint xk WHERE xk.conindid = x.indexrelid AND xk.contype IN ('p', 'u'))";

/// The kind [`Scope::attachments_sql`] gives such an index.
const ON_ONLY_INDEX: &str = "partitioned index";

/// The options `o` of a column one can set. The server keeps one of its own beside them,
/// `pg_attver`, and writes over what it is set to.
const DISTINCT: &str = "split_part(o, '=', 1) IN ('n_distinct', 'n_distinct_inherited')";

/// A constraint over periods, which PostgreSQL has since 18.
const PERIOD_KEY: &str = "COALESCE(to_jsonb(k) ->> 'conperiod', 'false') = 'true'";

/// A sequence `c` its column `a` of the table `oc` made, that has another name than that gives and
/// can get it back: a table renamed by hand leaves its sequence behind.
const RENAMED_SEQUENCE: &str = "c.relnamespace = oc.relnamespace \
     AND c.relname <> oc.relname || '_' || a.attname || '_seq' \
     AND octet_length(oc.relname || '_' || a.attname || '_seq') <= 63 \
     AND NOT EXISTS (SELECT 1 FROM pg_class o WHERE o.relnamespace = c.relnamespace \
                     AND o.relname = oc.relname || '_' || a.attname || '_seq') \
     AND NOT EXISTS (SELECT 1 FROM pg_depend od JOIN pg_class ot ON ot.oid = od.refobjid \
                     JOIN pg_attribute oa ON oa.attrelid = ot.oid AND oa.attnum = od.refobjsubid \
                     WHERE od.classid = 'pg_class'::regclass AND od.refclassid = 'pg_class'::regclass \
                     AND od.refobjsubid > 0 AND od.deptype IN ('a', 'i') AND ot.relnamespace = c.relnamespace \
                     AND ot.relname || '_' || oa.attname || '_seq' = c.relname)";

/// The test that `acl` holds other privileges than an object of its kind starts with.
fn granted(acl: &str, kind: &str, owner: &str) -> String {
    format!(
        "{acl} IS NOT NULL AND NOT ({acl} @> acldefault({kind}, {owner}) AND {acl} <@ acldefault({kind}, {owner}))"
    )
}

/// Column `a` of table `c` is only inherited, and `INHERITS` alone makes it what it is.
const INHERITED: &str = "c.relkind = 'r' AND NOT c.relispartition AND a.attnum > 0 AND NOT a.attisdropped AND NOT a.attislocal \
     AND a.attidentity = '' AND col_description(c.oid, a.attnum) IS NULL \
     AND NOT EXISTS (SELECT 1 FROM pg_index k WHERE k.indrelid = c.oid AND k.indisprimary AND a.attnum = ANY (k.indkey)) \
     AND NOT EXISTS (SELECT 1 FROM pg_inherits h JOIN pg_attribute q ON q.attrelid = h.inhparent \
       AND q.attname = a.attname AND NOT q.attisdropped \
       LEFT JOIN pg_attrdef o ON o.adrelid = q.attrelid AND o.adnum = q.attnum \
       LEFT JOIN pg_attrdef m ON m.adrelid = a.attrelid AND m.adnum = a.attnum \
       WHERE h.inhrelid = c.oid AND (q.attnotnull <> a.attnotnull OR q.attgenerated <> a.attgenerated \
         OR pg_get_expr(o.adbin, o.adrelid) IS DISTINCT FROM pg_get_expr(m.adbin, m.adrelid)))";

const USER_SCHEMA: &str = "n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'";

/// An object of the dumped schemas goes by its name, one of another schema by both.
fn name_of(in_dump: &str, of: &str) -> String {
    format!("CASE WHEN {in_dump} THEN '' ELSE n.nspname || '.' END || {of}")
}

fn space(alias: &str) -> String {
    format!("JOIN pg_namespace n ON n.oid = {alias}")
}

fn privileges(in_dump: &str) -> Vec<String> {
    let name = |of: &str| name_of(in_dump, of);
    vec![
        format!(
            "'privileges on ' || CASE c.relkind WHEN 'S' THEN 'sequence ' WHEN 'v' THEN 'view ' \
             WHEN 'm' THEN 'materialized view ' ELSE 'table ' END || {} FROM pg_class c {} \
             WHERE {in_dump} AND c.relkind IN ('r', 'p', 'v', 'm', 'S') AND {} AND {}",
            name("c.relname"), space("c.relnamespace"), own("pg_class", "c.oid"),
            granted("c.relacl", "CASE c.relkind WHEN 'S' THEN 's'::\"char\" ELSE 'r'::\"char\" END", "c.relowner")
        ),
        format!(
            "'privileges on column ' || {} || '.' || a.attname FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid {} \
             WHERE {in_dump} AND a.attnum > 0 AND NOT a.attisdropped AND cardinality(a.attacl) > 0 AND {}",
            name("c.relname"), space("c.relnamespace"), own("pg_class", "c.oid")
        ),
        format!(
            "'privileges on ' || CASE p.prokind WHEN 'p' THEN 'procedure ' WHEN 'a' THEN 'aggregate ' ELSE 'function ' END || {} || \
             '(' || pg_get_function_identity_arguments(p.oid) || ')' FROM pg_proc p {} \
             WHERE {in_dump} AND {} AND {}",
            name("p.proname"), space("p.pronamespace"), own("pg_proc", "p.oid"),
            granted("p.proacl", "'f'", "p.proowner")
        ),
        format!(
            "'privileges on type ' || {} FROM pg_type t {} WHERE {in_dump} AND {} AND {}",
            name("t.typname"), space("t.typnamespace"), own("pg_type", "t.oid"),
            granted("t.typacl", "'T'", "t.typowner")
        ),
        format!(
            "'privileges on schema ' || n.nspname FROM pg_namespace n \
             LEFT JOIN pg_init_privs i ON i.classoid = 'pg_namespace'::regclass AND i.objoid = n.oid AND i.objsubid = 0 \
             WHERE {in_dump} AND (i.initprivs IS NULL OR NOT (n.nspacl @> i.initprivs AND n.nspacl <@ i.initprivs)) AND {}",
            granted("n.nspacl", "'n'", "n.nspowner")
        ),
    ]
}

fn rarely_used(in_dump: &str) -> Vec<String> {
    let name = |of: &str| name_of(in_dump, of);
    let user = USER_SCHEMA;
    vec![
        format!("'operator ' || {} FROM pg_operator o {} WHERE {user} AND {}", name("o.oprname"), space("o.oprnamespace"), own("pg_operator", "o.oid")),
        format!("'operator class ' || {} FROM pg_opclass o {} WHERE {user} AND {}", name("o.opcname"), space("o.opcnamespace"), own("pg_opclass", "o.oid")),
        format!("'operator family ' || {} FROM pg_opfamily o {} WHERE {user} AND {}", name("o.opfname"), space("o.opfnamespace"), own("pg_opfamily", "o.oid")),
        format!("'collation ' || {} FROM pg_collation o {} WHERE {user} AND NOT ({in_dump}) AND {}", name("o.collname"), space("o.collnamespace"), own("pg_collation", "o.oid")),
        format!("'conversion ' || {} FROM pg_conversion o {} WHERE {user} AND {}", name("o.conname"), space("o.connamespace"), own("pg_conversion", "o.oid")),
        format!("'text search configuration ' || {} FROM pg_ts_config o {} WHERE {user} AND {}", name("o.cfgname"), space("o.cfgnamespace"), own("pg_ts_config", "o.oid")),
        format!("'text search dictionary ' || {} FROM pg_ts_dict o {} WHERE {user} AND {}", name("o.dictname"), space("o.dictnamespace"), own("pg_ts_dict", "o.oid")),
        format!("'text search parser ' || {} FROM pg_ts_parser o {} WHERE {user} AND {}", name("o.prsname"), space("o.prsnamespace"), own("pg_ts_parser", "o.oid")),
        format!("'text search template ' || {} FROM pg_ts_template o {} WHERE {user} AND {}", name("o.tmplname"), space("o.tmplnamespace"), own("pg_ts_template", "o.oid")),
        format!(
            "'cast from ' || format_type(o.castsource, NULL) || ' to ' || format_type(o.casttarget, NULL) \
             FROM pg_cast o WHERE o.oid >= 16384 AND {}",
            own("pg_cast", "o.oid")
        ),
        format!("'language ' || o.lanname FROM pg_language o WHERE o.oid >= 16384 AND {}", own("pg_language", "o.oid")),
        format!("'foreign-data wrapper ' || o.fdwname FROM pg_foreign_data_wrapper o WHERE {}", own("pg_foreign_data_wrapper", "o.oid")),
        format!("'foreign server ' || o.srvname FROM pg_foreign_server o WHERE {}", own("pg_foreign_server", "o.oid")),
        format!("'event trigger ' || o.evtname FROM pg_event_trigger o WHERE {}", own("pg_event_trigger", "o.oid")),
        "'publication ' || o.pubname FROM pg_publication o".to_owned(),
        format!("'access method ' || o.amname FROM pg_am o WHERE o.oid >= 16384 AND {}", own("pg_am", "o.oid")),
    ]
}

/// Every object outside `schemas`, and every one inside no part of the dump can write.
/// `on_path` are further schemas whose tables, but not their views and enums, are dumped.
fn not_dumped_sql(schemas: &[String], on_path: &[String], schema_is_named: bool) -> String {
    let among = |names: &mut dyn Iterator<Item = &String>| {
        let names: Vec<String> = names.map(|s| lit(s)).collect();
        if names.is_empty() {
            "NULL".to_owned()
        } else {
            names.join(", ")
        }
    };
    let first = among(&mut schemas.iter());
    let dumped = among(&mut schemas.iter().chain(on_path));
    let user = USER_SCHEMA;
    let in_dump = format!("n.nspname IN ({dumped})");
    let outside = format!("{user} AND n.nspname NOT IN ({dumped})");
    let name = |of: &str| name_of(&in_dump, of);
    let selects = [
        // The schema an extension is in is made with the extension.
        format!(
            "'schema ' || n.nspname FROM pg_namespace n WHERE {outside} AND n.nspname <> 'public' AND {} \
             AND NOT EXISTS (SELECT 1 FROM pg_extension e WHERE e.extnamespace = n.oid)",
            own("pg_namespace", "n.oid")
        ),
        format!(
            "CASE c.relkind WHEN 'v' THEN 'view ' WHEN 'm' THEN 'materialized view ' WHEN 'S' THEN 'sequence ' \
             WHEN 'f' THEN 'foreign table ' ELSE 'table ' END || {} FROM pg_class c {} \
             WHERE {user} AND {} AND (c.relkind = 'f' OR (c.relkind IN ('r', 'p', 'v', 'm', 'S') AND n.nspname NOT IN ({dumped})) \
                    OR (c.relkind IN ('v', 'm') AND n.nspname NOT IN ({first}))) \
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid \
                             AND c.relkind = 'S' AND d.refobjsubid > 0)",
            name("c.relname"), space("c.relnamespace"), own("pg_class", "c.oid")
        ),
        format!(
            "CASE p.prokind WHEN 'a' THEN 'aggregate ' WHEN 'p' THEN 'procedure ' ELSE 'function ' END || {} || \
             '(' || pg_get_function_identity_arguments(p.oid) || ')' FROM pg_proc p {} \
             WHERE {user} AND {} AND {outside}",
            name("p.proname"), space("p.pronamespace"), own("pg_proc", "p.oid")
        ),
        format!(
            "'type ' || {} FROM pg_type t {} LEFT JOIN pg_class c ON c.oid = t.typrelid \
             WHERE {user} AND {} AND NOT EXISTS (SELECT 1 FROM pg_type e WHERE e.typarray = t.oid) \
             AND ((t.typtype IN ('b', 'p')) OR (t.typtype = 'e' AND n.nspname NOT IN ({first})) \
                  OR ({outside} AND (t.typtype IN ('d', 'r') OR c.relkind = 'c')))",
            name("t.typname"), space("t.typnamespace"), own("pg_type", "t.oid")
        ),
        format!(
            "'canonical function of range type ' || {} FROM pg_range r JOIN pg_type t ON t.oid = r.rngtypid {} \
             WHERE {in_dump} AND r.rngcanonical <> 0 AND {}",
            name("t.typname"), space("t.typnamespace"), own("pg_type", "t.oid")
        ),
        format!(
            "'inheritance of the columns of table ' || {} FROM pg_class c {} \
             WHERE {in_dump} AND c.relkind = 'r' AND NOT c.relispartition AND EXISTS ( \
               SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped AND NOT a.attislocal \
               AND NOT ({INHERITED}))",
            name("c.relname"), space("c.relnamespace")
        ),
        format!(
            "'default privileges of ' || pg_get_userbyid(a.defaclrole) || COALESCE(' in schema ' || n.nspname, '') \
             FROM pg_default_acl a LEFT JOIN pg_namespace n ON n.oid = a.defaclnamespace \
             WHERE a.defaclnamespace = 0 OR {in_dump}"
        ),
        format!(
            "'constraint ' || k.conname || ' of table ' || {} || ' ONLY' FROM pg_constraint k JOIN pg_class c ON c.oid = k.conrelid {} \
             JOIN pg_index x ON x.indexrelid = k.conindid \
             WHERE {in_dump} AND c.relkind = 'p' AND k.contype IN ('p', 'u') AND NOT x.indisvalid",
            name("c.relname"), space("c.relnamespace")
        ),
        // The comment of a schema the dump does not name.
        format!(
            "'comment on schema ' || n.nspname FROM pg_namespace n WHERE {in_dump} AND n.nspname <> 'public' \
             AND {unnamed} AND obj_description(n.oid, 'pg_namespace') IS NOT NULL",
            unnamed = !schema_is_named
        ),
    ];
    let union: Vec<String> = selects
        .into_iter()
        .chain(privileges(&in_dump))
        .chain(rarely_used(&in_dump))
        .map(|select| format!("SELECT {select}"))
        .collect();
    format!(
        "SELECT q.name::text FROM ({}) q(name) ORDER BY 1",
        union.join(" UNION ")
    )
}
