//! Every operation of the schema DSL, and the raw SQL migrations usually hold, is migrated, dumped
//! and loaded into an empty database, and the two databases are compared by their own catalogs, not
//! by what the dump reads. The dumps are committed as
//! `tests/st_schema_round_trip/schema_<dialect>.rs` and compiled into this test, so a dump that
//! does not compile fails here. `BLESS_SCHEMA_DUMP=1` rewrites them. SQLite always; PostgreSQL when
//! `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common::{self, F};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColType, DumpOptions, Migrations, Migrator};
use loco_orm::{raw, Db, Dialect};

#[rustfmt::skip] // compared with the dump as written
#[path = "../../st_schema_round_trip/schema_pg.rs"]
mod dumped_pg;
#[rustfmt::skip] // compared with the dump as written
#[path = "../../st_schema_round_trip/schema_sqlite.rs"]
mod dumped_sqlite;

fn tables(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name").limit(80);
        t.string("email").unique();
        t.string("bio")
            .null()
            .default("it's \"quoted\" \\ back\nand a line");
        t.boolean("active").default(true);
        t.timestamps();
    });
    s.create_table("publishers", |t| {
        t.uuid_id();
        t.string("name").index();
    });
    s.create_table("books", |t| {
        t.id();
        t.string("title").default("");
        t.string("isbn").limit(13).null();
        t.char("lang", 2).default("en");
        t.text("summary").null();
        t.small_integer("rank").default(-1);
        t.integer("pages").default(0);
        t.bigint("sold").default(5_000_000_000_i64);
        t.bigint("owed").default(-5_000_000_000_i64);
        t.float("weight").default(1.5);
        t.double("score").default(-0.25);
        t.decimal("price", 10, 2)
            .default_sql("9.90")
            .check("price >= 0");
        t.decimal_unbounded("ratio").null();
        t.binary("cover").null();
        t.date("published_on").null().default_sql("CURRENT_DATE");
        t.time("opens_at").null();
        t.timestamp("sold_at")
            .null()
            .default_sql("CURRENT_TIMESTAMP");
        t.datetime("starts_at").precision(0).null();
        t.datetime("plain_at").precision(None).null();
        t.uuid("token").null();
        t.json("doc").null();
        t.jsonb("meta").default_sql("'{\"a\": [1, 2]}'");
        t.enum_text("status", ["draft", "published"])
            .default("draft");
        t.enum_int("level", [1, 2, 3]).default_sql("1");
        t.string("code").null();
        t.integer("total").generated("pages * 2");
        t.bigint("author_id");
        t.bigint("editor_id").null();
        t.uuid("publisher_id").null();
        t.lock_version();
        t.soft_delete();
        t.timestamps();
    });
    s.create_table("tenants", |t| {
        t.bigint("region_id");
        t.bigint("id");
        t.string("name");
        t.primary_key(["region_id", "id"]);
    });
    s.create_table("countries", |t| {
        t.string("iso").limit(2).primary_key();
        t.string("name").unique();
    });
    s.create_table("scratch", |t| {
        t.id();
        t.string("x").null();
    });
    s.create_table("old_name", |t| {
        t.id();
        t.string("label").index();
    });
    s.create_table_force("forced", |t| {
        t.id();
    });
    s.create_table_if_not_exists("forced", |t| {
        t.id();
    });
    s.create_table_as("copied", "SELECT id, name FROM authors");
    s.on(Dialect::Sqlite, |s| {
        s.create_table("nocase", |t| {
            t.id();
            t.string("code")
                .null()
                .collation(Collation::NoCase)
                .unique();
            t.integer("twice").null().virtual_as("length(code) * 2");
        });
        s.create_virtual_table("notes", "fts5", ["title", "body", "tokenize = 'porter'"]);
    });
}

fn columns(s: &mut Schema) {
    s.add_column("books", "subtitle", |c| {
        c.string().default("none");
    });
    s.add_column("books", "temp", |c| {
        c.integer().null();
    });
    s.remove_column_with("books", "temp", |c| {
        c.integer().null();
    });
    s.remove_column("scratch", "x");
    s.add_column("scratch", "y", |c| {
        c.string().null();
    });
    s.rename_column("scratch", "y", "z");
    s.rename_column("books", "summary", "blurb");
    s.add_timestamps_with("scratch", |c| {
        c.null();
    });
    s.change_column("books", "isbn", |c| {
        c.string().limit(20).null();
    })
    .from(|c| {
        c.string().limit(13).null();
    });
    s.change_column_default("books", "subtitle", "none", "untitled");
    s.change_column_default("books", "rank", -1, DefaultValue::none());
    s.change_column_null("books", "blurb", false)
        .backfill("-".to_owned());
    s.change_column_default_to("scratch", "z", "zed");
}

fn indexes(s: &mut Schema) {
    s.add_index("books", ["title", "published_on"])
        .desc("published_on");
    s.add_index("books", "isbn")
        .unique()
        .where_("deleted_at IS NULL")
        .name("books_live_isbn");
    s.add_index("books", "title")
        .where_("status = 'published' AND pages > 10")
        .name("books_pub");
    s.add_index("authors", "name")
        .expression("lower(name)")
        .name("authors_lower_name");
    s.add_index("authors", ["name", "email"]).unique();
    s.add_index("books", "token");
    s.rename_index("books", "index_books_on_token", "books_by_token");
    s.add_index("books", "sold").if_not_exists();
    s.on(Dialect::Postgres, |s| {
        s.add_index("books", "meta").using("gin");
        s.add_index("books", "code").unique().nulls_not_distinct();
        s.add_index("books", "author_id")
            .include("title")
            .name("books_author_incl");
        s.add_index("books", "blurb")
            .opclass("blurb", "text_pattern_ops");
        s.add_index("books", "sold_at")
            .order("sold_at", "DESC NULLS LAST")
            .name("books_sold_at_desc");
    });
}

fn constraints(s: &mut Schema) {
    s.add_foreign_key("books", "authors")
        .on_delete(OnDelete::Cascade)
        .on_update(OnDelete::Restrict);
    s.add_foreign_key("books", "authors")
        .column("editor_id")
        .on_delete(OnDelete::SetNull)
        .on_update(OnDelete::Cascade)
        .name("books_editor_fk")
        .deferrable();
    s.add_foreign_key("books", "publishers")
        .deferrable_immediate();
    s.create_table("leases", |t| {
        t.id();
        t.bigint("tenant_region_id");
        t.bigint("tenant_id");
        t.bigint("author_id").default(1);
        t.foreign_key("tenants")
            .column(["tenant_region_id", "tenant_id"])
            .primary_key(["region_id", "id"])
            .on_delete(OnDelete::NoAction);
        t.foreign_key("authors").on_delete(OnDelete::SetDefault);
    });
    s.add_column("scratch", "book_id", |c| {
        c.bigint().null();
    });
    s.add_foreign_key("scratch", "books").validate(false);
    s.add_check_constraint("books", "pages_ok", "pages >= 0 AND pages < 100000");
    s.add_check_constraint("books", "gone", "pages > -5");
    s.remove_check_constraint("books", "gone", "pages > -5");
    s.add_check_constraint("authors", "name_or_mail", "name <> '' OR email LIKE '%@%'");
    s.on(Dialect::Postgres, |s| {
        s.add_check_constraint_not_valid("authors", "bio_len", "length(bio) < 1000");
    });
}

fn references(s: &mut Schema) {
    s.create_table("reviews", |t| {
        t.id();
        t.references("book_id", "books")
            .foreign_key(true)
            .on_delete(OnDelete::Cascade);
        t.references("author_id", "authors").null().index(false);
        t.references("publisher_id", "publishers")
            .uuid()
            .null()
            .foreign_key(true);
        t.morph("subject").null().default("Book").key(|c| {
            c.string();
        });
        t.timestamps().null().precision(3);
    });
    s.add_reference("scratch", "review_id", "reviews")
        .null()
        .foreign_key(true);
    s.add_morph("scratch", "owner", |m| {
        m.null();
    });
    s.create_table("tags", |t| {
        t.id();
        t.string("name");
    });
    s.create_join_table("books", "tags", |t| {
        t.index(["tag_id", "book_id"]).unique();
    });
}

fn enums(s: &mut Schema) {
    s.create_enum("mood", ["happy", "sad", "it's"]);
    s.create_enum("unused", ["a", "b"]);
    s.create_table("moods", |t| {
        t.id();
        t.enum_native("mood", "mood").default("sad");
        t.enum_native("prev", "mood").null();
    });
}

fn change_tables(s: &mut Schema) {
    s.on(Dialect::Postgres, |s| s.add_enum_value("mood", "angry"));
    s.rename_table("old_name", "new_name");
    s.create_table("doomed", |t| {
        t.id();
    });
    s.drop_table("doomed");
    s.change_table("new_name", |t| {
        t.string("slug").null();
        t.index("slug").unique();
        t.rename("label", "caption");
        t.change_null("caption", true);
        t.change_default("caption", DefaultValue::none(), "cap");
        t.check_constraint("slug_ok", "slug <> ''");
    });
}

fn views(s: &mut Schema) {
    // By name `b_on_z` comes first, but it reads `z_base`.
    s.create_view(
        "z_base",
        "SELECT id AS book, title AS \"as\", author_id FROM books WHERE status = 'published'",
    );
    s.create_view("b_on_z", "SELECT book AS b, 'x as y' AS label FROM z_base");
    s.on(Dialect::Postgres, |s| {
        s.create_materialized_view(
            "book_counts",
            "SELECT author_id, count(*) AS n FROM books GROUP BY author_id",
        );
    });
}

fn raw_sql(s: &mut Schema) {
    s.execute(
        "CREATE TABLE raw_things (id INTEGER PRIMARY KEY, a INTEGER DEFAULT (1 + 2), \
         b TEXT NOT NULL DEFAULT 'q' CHECK (b <> 'z'), c VARCHAR(5) UNIQUE)",
    );
    s.execute("CREATE INDEX books_mixed ON books (lower(title), pages DESC) WHERE pages > 1");
    s.on(Dialect::Sqlite, |s| {
        s.execute("CREATE TRIGGER raw_touch AFTER UPDATE ON raw_things BEGIN SELECT 1; END");
        s.execute("CREATE TABLE raw_strict (a INT NOT NULL, b ANY) STRICT");
        s.execute("CREATE INDEX raw_strict_a ON raw_strict (a)");
    });
}

fn pg_types(s: &mut Schema) {
    s.enable_extension("plpgsql");
    s.create_type(
        "address",
        [("street", ColType::Text), ("zip", ColType::Integer)],
    );
    s.create_domain("custom_money", ColType::Decimal(Some((8, 2))));
    s.create_range_type("floatrange", ColType::Double, Some("float8mi"), None);
    s.create_table("pg_things", |t| {
        t.id();
        t.serial("seq");
        t.bigserial("big_seq");
        t.array("words", |e| {
            e.text();
        })
        .default_sql("'{}'");
        t.composite("home", "address").null();
        t.composite("cash", "custom_money").null().index();
        t.composite("span", "floatrange").null();
        t.bit("flags", 8).null();
        t.bit_varying("more_flags", 9).null();
        t.uuid("ref").default_sql("gen_random_uuid()");
        t.string("coll")
            .null()
            .collation(Collation::Named("C".into()))
            .comment("a column's comment");
        t.integer("room");
        t.timestamp("from_at");
        t.timestamp("to_at");
        t.comment("a table's comment");
    });
    s.add_unique_constraint("pg_things", ["room", "seq"])
        .deferrable()
        .name("room_seq_uq");
    s.add_exclusion_constraint("pg_things", "tstzrange(from_at, to_at) WITH &&")
        .using("gist")
        .where_("room > 0")
        .name("no_overlap");
    s.create_table("quick", |t| {
        t.id();
        t.unlogged();
    });
    s.create_table("measures", |t| {
        t.date("taken_on");
        t.integer("value");
        t.options("PARTITION BY RANGE (taken_on)");
    });
}

fn pg_raw_sql(s: &mut Schema) {
    s.execute("CREATE SEQUENCE invoice_no START 1000 INCREMENT 5");
    s.execute(
        "CREATE FUNCTION next_code(prefix text) RETURNS text LANGUAGE sql AS \
         $$ SELECT prefix || nextval('invoice_no') $$",
    );
    s.execute("CREATE DOMAIN positive AS integer DEFAULT 1 CHECK (VALUE > 0)");
    s.execute(
        "CREATE TABLE invoices (id bigint PRIMARY KEY, \
         no bigint NOT NULL DEFAULT nextval('invoice_no'), code text DEFAULT next_code('c'), \
         took interval DEFAULT '1 day', moods mood[] DEFAULT '{sad}', amount positive, \
         at timestamptz DEFAULT now() NOT NULL)",
    );
    s.execute(
        "CREATE FUNCTION touch() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN\n  NEW.at = now(); -- \"now\"\n  RETURN NEW;\nEND $$",
    );
    s.execute(
        "CREATE TRIGGER invoices_touch BEFORE UPDATE ON invoices FOR EACH ROW \
         EXECUTE FUNCTION touch()",
    );
}

/// What the DSL has no word for.
fn pg_settings(s: &mut Schema) {
    for sql in [
        "CREATE TABLE packed (id bigint, note text, code int, n numeric(4,-2), price int, \
         CONSTRAINT packed_pkey PRIMARY KEY (id) INCLUDE (note), \
         CONSTRAINT packed_code UNIQUE (code) INCLUDE (note))",
        "CREATE TABLE late (id bigint CONSTRAINT late_id PRIMARY KEY DEFERRABLE INITIALLY DEFERRED, \
         packed_id bigint CONSTRAINT late_packed REFERENCES packed (id) ON DELETE CASCADE)",
        "CREATE TABLE \"dot.ted\" (id bigint PRIMARY KEY, n int, \
         late_id bigint REFERENCES packed (code))",
        "CREATE INDEX dot_n ON \"dot.ted\" (n)",
        "CREATE TYPE nothing AS ENUM ()",
        "CREATE TYPE pair AS (one int, two int)",
        "CREATE TABLE pairs OF pair",
        "ALTER TABLE packed ALTER COLUMN note SET COMPRESSION pglz",
        "ALTER TABLE packed ALTER COLUMN price SET (n_distinct = 7)",
        "ALTER TABLE packed SET (toast.autovacuum_enabled = false)",
        "CREATE INDEX packed_twice ON packed ((price * 2))",
        "ALTER INDEX packed_twice ALTER COLUMN 1 SET STATISTICS 50",
        "CREATE VIEW cheap AS SELECT id, price FROM packed",
        "ALTER VIEW cheap ALTER COLUMN price SET DEFAULT 5",
        "CREATE TABLE before (id bigserial PRIMARY KEY, k bigint GENERATED ALWAYS AS IDENTITY)",
        "ALTER TABLE before RENAME TO behind",
        "CREATE TABLE vehicles (id bigserial PRIMARY KEY, name text NOT NULL DEFAULT 'x', \
         wheels int CONSTRAINT some_wheels CHECK (wheels > 0))",
        "CREATE TABLE engines (power int)",
        "CREATE TABLE trains (cars int, power int) INHERITS (vehicles, engines)",
        "CREATE INDEX trains_by_name ON trains (name)",
        "CREATE RULE keep AS ON DELETE TO late DO INSTEAD NOTHING",
        "CREATE STATISTICS packed_xy ON code, price FROM packed",
        "COMMENT ON CONSTRAINT late_packed ON late IS 'fk'",
        "COMMENT ON RULE keep ON late IS 'rule'",
        "COMMENT ON STATISTICS packed_xy IS 'statistics'",
        "COMMENT ON COLUMN pair.two IS 'attribute'",
        "COMMENT ON SEQUENCE before_id_seq IS 'sequence'",
        "CREATE TABLE accounts (account_no bigserial PRIMARY KEY, n numeric DEFAULT 0, f float8 DEFAULT 1)",
        "CREATE TABLE parts (id bigserial, no bigserial, PRIMARY KEY (id, no))",
        "CREATE SEQUENCE spare INCREMENT BY 5 OWNED BY accounts.account_no",
    ] {
        s.execute(sql);
    }
}

/// What no word of the DSL says, or only with its parts in another order.
fn pg_odd(s: &mut Schema) {
    for sql in [
        "CREATE TABLE searched (id bigserial PRIMARY KEY, body tsvector, n int)",
        "CREATE INDEX searched_sig ON searched USING gist (body tsvector_ops(siglen=32))",
        "CREATE INDEX searched_range ON searched USING brin (n int4_minmax_multi_ops(values_per_range=16))",
        "CREATE INDEX searched_twice ON searched (n, n DESC)",
        "CREATE TABLE ancestor (id int NOT NULL, note text DEFAULT 'x' CHECK (note <> ''))",
        "CREATE TABLE \"Other Ancestor\" (z int)",
        "CREATE TABLE heir () INHERITS (ancestor)",
        "CREATE TABLE heirs (own int) INHERITS (ancestor, \"Other Ancestor\")",
        "CREATE INDEX heir_note ON heir (note)",
        "CREATE TABLE marker ()",
        "COMMENT ON TABLE marker IS 'no columns'",
        "CREATE TABLE checked_marker (CHECK (1 < 2))",
        "CREATE TABLE rowed (id int PRIMARY KEY, a int)",
        "CREATE FUNCTION a_of(rowed) RETURNS int LANGUAGE sql IMMUTABLE AS 'SELECT $1.a'",
        "CREATE INDEX rowed_a ON rowed (a_of(rowed))",
        "COMMENT ON INDEX rowed_a IS 'of the row'",
        "ALTER TABLE rowed ADD CONSTRAINT rowed_positive CHECK (a_of(rowed) > 0)",
        "ALTER TABLE rowed ALTER a SET DEFAULT a_of(NULL::rowed)",
        "CREATE COLLATION no_case (provider = icu, locale = 'und-u-ks-level2', deterministic = false)",
        "COMMENT ON COLLATION no_case IS 'any case'",
        "CREATE DOMAIN any_case AS text COLLATE no_case",
        "CREATE TABLE collated (id int PRIMARY KEY, name text COLLATE no_case UNIQUE, tag any_case)",
        "CREATE VIEW collated_names AS SELECT name, 'a' COLLATE no_case AS a FROM collated",
        "CREATE AGGREGATE total(int) (sfunc = int4pl, stype = int, initcond = '0')",
        "CREATE VIEW totals AS SELECT total(a) AS a FROM rowed",
        "CREATE TABLE bits (a varbit DEFAULT B'101', b bit(3) DEFAULT B'101' NOT NULL, c varbit(5) DEFAULT B'', \
         d real DEFAULT 1e10)",
        "CREATE TYPE \"dotted.enum\" AS ENUM ('a b')",
        "CREATE TABLE \"dotted.table\" (e \"dotted.enum\" DEFAULT 'a b', es \"dotted.enum\"[])",
        "CREATE VIEW \"dotted.view\" AS SELECT e FROM \"dotted.table\"",
        "CREATE DOMAIN small AS int CONSTRAINT small_low CHECK (VALUE > 0)",
        "ALTER DOMAIN small ADD CONSTRAINT small_high CHECK (VALUE < 9) NOT VALID",
        "COMMENT ON CONSTRAINT small_high ON DOMAIN small IS 'not yet'",
        "CREATE TABLE loose (id serial, n serial)",
        "ALTER TABLE loose ALTER n DROP NOT NULL",
        "CREATE TABLE parted (a int, b text) PARTITION BY RANGE (a)",
        "CREATE TABLE parted_low PARTITION OF parted FOR VALUES FROM (0) TO (10)",
        "CREATE TABLE parted_high PARTITION OF parted FOR VALUES FROM (10) TO (20)",
        "CREATE INDEX parted_b ON ONLY parted (b)",
        "CREATE INDEX parted_low_b ON parted_low (b)",
        "ALTER INDEX parted_b ATTACH PARTITION parted_low_b",
        "CREATE INDEX parted_a ON parted (a)",
        "CREATE INDEX a_twin ON parted_low (a)",
    ] {
        s.execute(sql);
    }
}

fn migrations(dialect: Dialect) -> Migrations {
    let mut all = Migrations::new()
        .add(20_260_101_000_001, "tables", F(tables))
        .add(20_260_101_000_002, "columns", F(columns))
        .add(20_260_101_000_003, "indexes", F(indexes))
        .add(20_260_101_000_004, "constraints", F(constraints))
        .add(20_260_101_000_005, "references", F(references))
        .add(20_260_101_000_007, "change_tables", F(change_tables))
        .add(20_260_101_000_008, "views", F(views))
        .add(20_260_101_000_009, "raw_sql", F(raw_sql));
    if dialect == Dialect::Postgres {
        all = all
            .add(20_260_101_000_006, "enums", F(enums))
            .add(20_260_101_000_010, "pg_types", F(pg_types))
            .add(20_260_101_000_011, "pg_raw_sql", F(pg_raw_sql))
            .add(20_260_101_000_012, "pg_settings", F(pg_settings))
            .add(20_260_101_000_013, "pg_odd", F(pg_odd));
    }
    all
}

const PG_CATALOG: &[&str] = &[
    // Tables, sequences and indexes, with their storage options. `quick` is unlogged, which the
    // dump leaves out and names (`st_schema_dump`).
    "SELECT 'relation ' || relname || ' ' || relkind::text || ' ' || CASE WHEN relname LIKE 'quick%' THEN '' ELSE relpersistence::text END || ' ' \
       || coalesce(pg_get_partkeydef(oid), '') || coalesce(obj_description(oid, 'pg_class'), '') \
     FROM pg_class WHERE relnamespace = current_schema()::regnamespace \
       AND NOT (relkind = 'S' AND relname = 'invoice_no_seq')",
    "SELECT 'column ' || c.relname || '.' || a.attname || ' ' || format_type(atttypid, atttypmod) \
       || ' notnull=' || attnotnull || ' identity=' || attidentity::text || ' generated=' || attgenerated::text \
       || ' default=' || coalesce(pg_get_expr(adbin, adrelid), '') \
       || ' collation=' || attcollation::regcollation \
       || ' comment=' || coalesce(col_description(c.oid, attnum), '') \
       || ' local=' || attislocal || ' from=' || attinhcount \
     FROM pg_attribute a JOIN pg_class c ON c.oid = attrelid \
       LEFT JOIN pg_attrdef d ON adrelid = attrelid AND adnum = attnum \
     WHERE relnamespace = current_schema()::regnamespace AND attnum > 0 AND NOT attisdropped \
       AND relkind IN ('r', 'p', 'v', 'm', 'c')",
    // PostgreSQL 18 lists the NOT NULL of a column as a constraint and names it itself; the name
    // keeps the old one of a renamed table or column, so it is left out.
    "SELECT 'constraint ' || CASE WHEN contype = 'n' AND conrelid <> 0 THEN '' ELSE conname END \
       || ' ' || conrelid::regclass || ' ' || contypid::regtype \
       || ' ' || pg_get_constraintdef(oid) || ' ' || conislocal \
     FROM pg_constraint WHERE connamespace = current_schema()::regnamespace",
    "SELECT 'index ' || pg_get_indexdef(oid) FROM pg_class \
     WHERE relnamespace = current_schema()::regnamespace AND relkind IN ('i', 'I')",
    "SELECT 'view ' || relname || ' ' || pg_get_viewdef(oid) FROM pg_class \
     WHERE relnamespace = current_schema()::regnamespace AND relkind IN ('v', 'm')",
    "SELECT 'sequence ' || seqrelid::regclass || ' ' || seqtypid::regtype || ' ' || seqstart \
       || ' ' || seqincrement || ' ' || seqmax || ' ' || seqmin || ' ' || seqcache || ' ' || seqcycle \
     FROM pg_sequence JOIN pg_class ON oid = seqrelid \
     WHERE relnamespace = current_schema()::regnamespace",
    "SELECT 'function ' || pg_get_functiondef(oid) FROM pg_proc \
     WHERE pronamespace = current_schema()::regnamespace AND prokind IN ('f', 'p')",
    "SELECT 'trigger ' || pg_get_triggerdef(t.oid) FROM pg_trigger t JOIN pg_class c \
       ON c.oid = tgrelid WHERE relnamespace = current_schema()::regnamespace AND NOT tgisinternal",
    "SELECT 'type ' || typname || ' ' || typtype::text || ' ' || typbasetype::regtype || ' ' || typnotnull \
       || ' ' || coalesce(typdefault, '') || ' ' || coalesce((SELECT string_agg(enumlabel, ',' \
         ORDER BY enumsortorder) FROM pg_enum WHERE enumtypid = t.oid), '') \
       || ' ' || coalesce((SELECT rngsubtype::regtype || ' ' || rngsubdiff FROM pg_range \
         WHERE rngtypid = t.oid), '') \
     FROM pg_type t WHERE typnamespace = current_schema()::regnamespace AND typcategory <> 'A'",
    // An index keeps the name its column had when it was made: its place says which one it is.
    "SELECT 'storage ' || c.relname || '.' || CASE c.relkind WHEN 'i' THEN a.attnum::text ELSE a.attname END || ' ' || a.attcompression::text || ' ' || a.attstorage::text \
       || ' ' || coalesce(a.attstattarget, -1) || ' ' || coalesce((SELECT string_agg(o, ',') \
         FROM unnest(a.attoptions) o WHERE o LIKE 'n_distinct%'), '') \
     FROM pg_attribute a JOIN pg_class c ON c.oid = attrelid \
     WHERE relnamespace = current_schema()::regnamespace AND attnum > 0 AND NOT attisdropped",
    "SELECT 'options ' || c.relname || ' ' || coalesce(c.reloptions::text, '') || ' ' \
       || coalesce(t.reloptions::text, '') || ' ' || c.reloftype::regtype \
     FROM pg_class c LEFT JOIN pg_class t ON t.oid = c.reltoastrelid \
     WHERE c.relnamespace = current_schema()::regnamespace",
    "SELECT 'rule ' || pg_get_ruledef(r.oid) || coalesce(obj_description(r.oid, 'pg_rewrite'), '') \
     FROM pg_rewrite r JOIN pg_class c ON c.oid = ev_class \
     WHERE relnamespace = current_schema()::regnamespace",
    "SELECT 'statistics ' || pg_get_statisticsobjdef(oid) || coalesce(obj_description(oid, 'pg_statistic_ext'), '') \
     FROM pg_statistic_ext WHERE stxnamespace = current_schema()::regnamespace",
    "SELECT 'constraint comment ' || conname || ' ' || coalesce(obj_description(oid, 'pg_constraint'), '') \
     FROM pg_constraint WHERE connamespace = current_schema()::regnamespace AND contype <> 'n'",
    "SELECT 'inherits ' || inhrelid::regclass || ' ' || inhparent::regclass || ' ' || inhseqno \
     FROM pg_inherits JOIN pg_class c ON c.oid = inhrelid WHERE relnamespace = current_schema()::regnamespace",
    "SELECT 'collation ' || collname || ' ' || collprovider::text || ' ' || collisdeterministic \
       || ' ' || coalesce(obj_description(oid, 'pg_collation'), '') \
     FROM pg_collation WHERE collnamespace = current_schema()::regnamespace",
    "SELECT 'aggregate ' || aggfnoid::regprocedure || ' ' || aggtransfn || ' ' || aggtranstype::regtype \
       || ' ' || coalesce(agginitval, '') \
     FROM pg_aggregate JOIN pg_proc p ON p.oid = aggfnoid WHERE pronamespace = current_schema()::regnamespace",
];

const SQLITE_CATALOG: &[&str] = &[
    "SELECT 'column ' || m.name || '.' || c.name || ' ' || upper(c.type) || ' notnull=' \
       || (c.\"notnull\" OR c.pk > 0) || ' pk=' || c.pk || ' hidden=' || c.hidden \
       || ' default=' || coalesce(c.dflt_value, '') \
     FROM sqlite_master m, pragma_table_xinfo(m.name) c \
     WHERE m.type IN ('table', 'view') AND m.name NOT LIKE 'sqlite_%'",
    // A `UNIQUE` of a column is an index without a name of its own.
    "SELECT 'index ' || m.name || ' ' || CASE WHEN i.name LIKE 'sqlite_autoindex%' THEN '' \
       ELSE i.name END || ' unique=' || i.\"unique\" || ' partial=' || i.partial || ' ' \
       || (SELECT group_concat(coalesce(x.name, '()') || ' ' || x.coll || ' ' || x.\"desc\") \
           FROM pragma_index_xinfo(i.name) x WHERE x.key) \
     FROM sqlite_master m, pragma_index_list(m.name) i WHERE m.type = 'table'",
    "SELECT 'foreign key ' || m.name || ' ' || f.\"from\" || ' ' || f.\"table\" || '.' || f.\"to\" || ' ' \
       || f.on_update || ' ' || f.on_delete || ' ' || f.seq \
     FROM sqlite_master m, pragma_foreign_key_list(m.name) f WHERE m.type = 'table'",
    "SELECT type || ' ' || sql FROM sqlite_master WHERE type IN ('index', 'view', 'trigger') \
       AND sql IS NOT NULL",
    "SELECT 'virtual ' || sql FROM sqlite_master WHERE sql LIKE 'CREATE VIRTUAL%'",
    "SELECT 'strict ' || name || strict FROM pragma_table_list WHERE strict",
];

/// What the database says it holds, one line per thing.
async fn catalog(db: &Db) -> Vec<String> {
    let postgres = db.dialect() == Dialect::Postgres;
    let schema = if postgres {
        let (name,) = raw::query::<(String,)>("SELECT current_schema()::text")
            .one()
            .on(db)
            .await
            .unwrap();
        format!("{name}.")
    } else {
        "\u{0}".to_owned()
    };
    let mut lines = Vec::new();
    for sql in if postgres { PG_CATALOG } else { SQLITE_CATALOG } {
        let rows: Vec<(Option<String>,)> = raw::query(sql)
            .all()
            .on(db)
            .await
            .unwrap_or_else(|e| panic!("{e}: {sql}"));
        for (line,) in rows {
            let line = line
                .unwrap_or_else(|| panic!("null: {sql}"))
                .replace(&schema, "");
            // SQLite keeps a name as it was typed, quoted or not, and `INT` is `INTEGER`.
            lines.push(if postgres {
                line
            } else {
                line.replace('"', "").replace(" INT ", " INTEGER ")
            });
        }
    }
    lines.sort();
    lines
}

/// The dump, without the extensions and schemas other tests put in the same PostgreSQL database.
async fn dump(db: &Db) -> String {
    let mut dump = db
        .dump_schema(&DumpOptions::default().versions())
        .await
        .unwrap();
    dump.extensions.retain(|e| e.contains("plpgsql"));
    dump.schemas.clear();
    if db.dialect() == Dialect::Sqlite {
        assert_eq!(dump.not_dumped, Vec::<String>::new());
    }
    dump.render()
}

async fn accepts(db: &Db, sql: &str) -> bool {
    raw::execute(sql).run().on(db).await.is_ok()
}

async fn round_trip(from: Db, to: Db, schema: fn(&mut Schema), file: &str, committed: &str) {
    let dialect = from.dialect();
    Migrator::new(&from, migrations(dialect))
        .up()
        .await
        .unwrap();
    let text = dump(&from).await;
    if std::env::var_os("BLESS_SCHEMA_DUMP").is_some() {
        let path = format!(
            "{}/tests/st_schema_round_trip/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::write(path, &text).unwrap();
        return;
    }
    assert!(
        text == committed,
        "the dump differs from tests/st_schema_round_trip/{file} (BLESS_SCHEMA_DUMP=1 rewrites \
         it):\n{text}"
    );

    let migrator = Migrator::new(&to, migrations(dialect));
    migrator.load_schema(schema).await.unwrap();
    // Again, over what the first one built.
    migrator.load_schema(schema).await.unwrap();
    assert!(
        migrator.up().await.unwrap().is_empty(),
        "nothing is pending"
    );
    let (original, loaded) = (catalog(&from).await, catalog(&to).await);
    let missing: Vec<_> = original.iter().filter(|l| !loaded.contains(l)).collect();
    let added: Vec<_> = loaded.iter().filter(|l| !original.contains(l)).collect();
    assert!(
        missing.is_empty() && added.is_empty(),
        "not loaded: {missing:#?}\nloaded instead: {added:#?}"
    );
    assert_eq!(dump(&to).await, text, "the loaded database dumps the same");

    // What a catalog shows only as text: the constraints hold.
    for db in [&from, &to] {
        for (sql, ok) in [
            (
                "INSERT INTO raw_things (id, b, c) VALUES (1, 'a', 'u')",
                true,
            ),
            (
                "INSERT INTO raw_things (id, b, c) VALUES (2, 'a', 'u')",
                false,
            ),
            (
                "INSERT INTO raw_things (id, b, c) VALUES (3, 'z', 'v')",
                false,
            ),
            (
                "INSERT INTO countries (iso, name) VALUES ('fr', 'France')",
                true,
            ),
            (
                "INSERT INTO countries (iso, name) VALUES ('fx', 'France')",
                false,
            ),
        ] {
            assert_eq!(accepts(db, sql).await, ok, "{sql}");
        }
    }
}

#[tokio::test]
async fn sqlite_round_trip() {
    round_trip(
        common::sqlite().await,
        common::sqlite().await,
        dumped_sqlite::schema,
        "schema_sqlite.rs",
        include_str!("../../st_schema_round_trip/schema_sqlite.rs"),
    )
    .await;
}

#[tokio::test]
async fn pg_round_trip() {
    if let (Some(from), Some(to)) = (common::pg("st_rt_from").await, common::pg("st_rt_to").await) {
        round_trip(
            from,
            to,
            dumped_pg::schema,
            "schema_pg.rs",
            include_str!("../../st_schema_round_trip/schema_pg.rs"),
        )
        .await;
    }
}
