// This file is auto-generated from the current state of the database. Instead
// of editing this file, please use the migrations feature to incrementally
// modify your database, and then regenerate this schema definition.

use loco_orm::migrate::prelude::*;

pub fn schema(s: &mut Schema) {
    s.compat(Compat::V8_1);
    // The migrations this schema holds.
    s.versions([
        20260101000001,
        20260101000002,
        20260101000003,
        20260101000004,
        20260101000005,
        20260101000006,
        20260101000007,
        20260101000008,
        20260101000009,
        20260101000010,
        20260101000011,
        20260101000012,
        20260101000013,
    ]);

    // Custom types defined in this database.
    // Note that some types may not work with other database engines. Be careful if changing database.
    s.create_enum("\"dotted.enum\"", ["a b"]);
    s.create_enum("mood", ["happy", "sad", "it's", "angry"]);
    s.execute("CREATE TYPE \"nothing\" AS ENUM ()");
    s.create_enum("unused", ["a", "b"]);

    s.execute("CREATE COLLATION no_case (provider = icu, locale = 'und-u-ks-level2', deterministic = false)");
    s.execute("CREATE TYPE address AS (street text, zip integer)");
    s.execute("CREATE DOMAIN any_case AS text COLLATE no_case");
    s.execute("CREATE DOMAIN custom_money AS numeric(8,2)");
    s.execute("CREATE TYPE floatrange AS RANGE (subtype = double precision, subtype_diff = float8mi, multirange_type_name = floatmultirange)");
    s.execute("CREATE TYPE pair AS (one integer, two integer)");
    s.execute("CREATE DOMAIN positive AS integer DEFAULT 1 CONSTRAINT positive_check CHECK ((VALUE > 0))");
    s.execute("CREATE DOMAIN small AS integer CONSTRAINT small_low CHECK ((VALUE > 0))");
    s.execute("CREATE SEQUENCE before_id_seq");
    s.execute("CREATE SEQUENCE invoice_no INCREMENT BY 5 START WITH 1000");
    s.execute("CREATE SEQUENCE loose_n_seq AS integer");
    s.execute("CREATE SEQUENCE spare INCREMENT BY 5");

    s.create_table("rowed", |t| {
        t.integer("id").primary_key();
        t.integer("a").null();
    });

    s.execute("SET LOCAL check_function_bodies = off");
    s.execute(r#"CREATE OR REPLACE FUNCTION a_of(rowed)
 RETURNS integer
 LANGUAGE sql
 IMMUTABLE
AS $function$SELECT $1.a$function$
"#);
    s.execute(r#"CREATE OR REPLACE FUNCTION next_code(prefix text)
 RETURNS text
 LANGUAGE sql
AS $function$ SELECT prefix || nextval('invoice_no') $function$
"#);
    s.execute(r#"CREATE OR REPLACE FUNCTION touch()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$ BEGIN
  NEW.at = now(); -- "now"
  RETURN NEW;
END $function$
"#);
    s.execute("CREATE AGGREGATE total(integer) (SFUNC = int4pl, STYPE = integer, INITCOND = '0')");

    s.create_table("Other Ancestor", |t| {
        t.integer("z").null();
    });

    s.create_table("accounts", |t| {
        t.bigserial("account_no").primary_key();
        t.decimal_unbounded("n").null().default_sql("0");
        t.float("f").null().default_sql("1");
    });

    s.create_table("ancestor", |t| {
        t.integer("id");
        t.text("note").null().default("x");
        t.check_constraint("ancestor_note_check", "note <> ''::text");
    });

    s.create_table("authors", |t| {
        t.id();
        t.string("name").limit(80);
        t.string("email");
        t.string("bio").null().default("it's \"quoted\" \\ back\nand a line");
        t.boolean("active").default(true);
        t.datetime("created_at");
        t.datetime("updated_at");
        t.index(Vec::<&str>::new()).expression("lower(name::text)").name("authors_lower_name");
        t.index(["name", "email"]).name("index_authors_on_name_and_email").unique();
        t.check_constraint("name_or_mail", "name::text <> ''::text OR email::text ~~ '%@%'::text");
    });
    s.add_check_constraint_not_valid("authors", "bio_len", "length(bio::text) < 1000");
    s.execute("ALTER TABLE \"authors\" ADD CONSTRAINT \"authors_email_key\" UNIQUE (\"email\")");

    s.create_table("behind", |t| {
        t.bigint("id").primary_key().default_sql("nextval('before_id_seq'::regclass)");
        t.bigint("k").identity();
    });

    s.create_table("bits", |t| {
        t.bit_varying_unsized("a").null().default_sql("'101'::\"bit\"");
        t.bit("b", 3).default_sql("'101'");
        t.bit_varying("c", 5).null().default_sql("''::\"bit\"");
        t.real("d").null().default_sql("'10000000000'::numeric");
    });

    s.create_table("books", |t| {
        t.id();
        t.string("title").default("");
        t.string("isbn").limit(20).null();
        t.char("lang", 2).default("en");
        t.text("blurb");
        t.small_integer("rank");
        t.integer("pages").default(0);
        t.bigint("sold").default(5000000000_i64);
        t.bigint("owed").default(-5000000000_i64);
        t.float("weight").default(1.5);
        t.float("score").default(-0.25);
        t.decimal("price", 10, 2).default_sql("9.90");
        t.decimal_unbounded("ratio").null();
        t.binary("cover").null();
        t.date("published_on").null().default_sql("CURRENT_DATE");
        t.time("opens_at").precision(6).null();
        t.timestamp("sold_at").null().default_sql("CURRENT_TIMESTAMP");
        t.datetime("starts_at").precision(0).null();
        t.datetime("plain_at").precision(None).null();
        t.uuid("token").null();
        t.json("doc").null();
        t.jsonb("meta").default_sql("'{\"a\": [1, 2]}'");
        t.string("status").default("draft");
        t.small_integer("level").default(1);
        t.string("code").null();
        t.integer("total").generated("(pages * 2)");
        t.bigint("author_id");
        t.bigint("editor_id").null();
        t.uuid("publisher_id").null();
        t.integer("lock_version").default(0);
        t.datetime("deleted_at").null();
        t.datetime("created_at");
        t.datetime("updated_at");
        t.string("subtitle").default("untitled");
        t.index("author_id").name("books_author_incl").include("title");
        t.index("token").name("books_by_token");
        t.index("isbn").name("books_live_isbn").unique().where_("(deleted_at IS NULL)");
        t.index(Vec::<&str>::new()).expression("lower(title::text), pages DESC").name("books_mixed").where_("(pages > 1)");
        t.index("title").name("books_pub").where_("(((status)::text = 'published'::text) AND (pages > 10))");
        t.index("sold_at").name("books_sold_at_desc").order("sold_at", "DESC NULLS LAST");
        t.index("blurb").name("index_books_on_blurb").opclass("blurb", "text_pattern_ops");
        t.index("code").name("index_books_on_code").unique().nulls_not_distinct();
        t.index("meta").name("index_books_on_meta").using("gin");
        t.index("sold").name("index_books_on_sold");
        t.index(["title", "published_on"]).name("index_books_on_title_and_published_on").desc("published_on");
        t.check_constraint("books_level_check", "level = ANY (ARRAY[1, 2, 3])");
        t.check_constraint("books_price_check", "price >= 0::numeric");
        t.check_constraint("books_status_check", "status::text = ANY ((ARRAY['draft', 'published']::character varying[])::text[])");
        t.check_constraint("pages_ok", "pages >= 0 AND pages < 100000");
    });

    s.create_table("books_tags", |t| {
        t.bigint("book_id");
        t.bigint("tag_id");
        t.index(["tag_id", "book_id"]).name("index_books_tags_on_tag_id_and_book_id").unique();
    });

    s.create_table("checked_marker", |t| {
        t.options("");
        t.check_constraint("checked_marker_check", "1 < 2");
    });

    s.create_table("collated", |t| {
        t.integer("id").primary_key();
        t.text("name").collation(Collation::Named("no_case".into())).null();
        t.composite("tag", "any_case").null();
    });
    s.execute("ALTER TABLE \"collated\" ADD CONSTRAINT \"collated_name_key\" UNIQUE (\"name\")");

    s.create_table("copied", |t| {
        t.bigint("id").null();
        t.string("name").limit(80).null();
    });

    s.create_table("countries", |t| {
        t.string("iso").limit(2).primary_key();
        t.string("name");
    });
    s.execute("ALTER TABLE \"countries\" ADD CONSTRAINT \"countries_name_key\" UNIQUE (\"name\")");

    s.create_table("\"dot.ted\"", |t| {
        t.bigint("id").primary_key();
        t.integer("n").null();
        t.bigint("late_id").null();
        t.index("n").name("dot_n");
    });

    s.create_table("\"dotted.table\"", |t| {
        t.enum_native("e", "\"dotted.enum\"").null().default_sql("'a b'");
        t.composite("es", "\"dotted.enum\"[]").null();
    });

    s.create_table("engines", |t| {
        t.integer("power").null();
    });

    s.create_table("forced", |t| {
        t.id();
    });

    s.create_table("heir", |t| {
        t.options("() INHERITS (ancestor)");
        t.index("note").name("heir_note");
    });

    s.create_table("heirs", |t| {
        t.options("INHERITS (ancestor, \"Other Ancestor\")");
        t.integer("own").null();
    });

    s.create_table("invoices", |t| {
        t.bigint("id").primary_key();
        t.bigint("no").default_sql("nextval('invoice_no'::regclass)");
        t.text("code").null().default_sql("next_code('c'::text)");
        t.interval("took").null().default_sql("'P1D'");
        t.composite("moods", "mood[]").null().default_sql("'{sad}'");
        t.composite("amount", "positive").null();
        t.timestamp("at").precision(None).default_sql("now()");
    });

    s.create_table("late", |t| {
        t.bigint("id").primary_key();
        t.bigint("packed_id").null();
    });

    s.create_table("leases", |t| {
        t.id();
        t.bigint("tenant_region_id");
        t.bigint("tenant_id");
        t.bigint("author_id").default(1);
    });

    s.create_table("loose", |t| {
        t.serial("id");
        t.integer("n").null().default_sql("nextval('loose_n_seq'::regclass)");
    });

    s.create_table("marker", |t| {
        t.comment("no columns");
        t.options("()");
    });

    s.create_table("measures", |t| {
        t.options("PARTITION BY RANGE (taken_on)");
        t.date("taken_on");
        t.integer("value");
    });

    s.create_table("moods", |t| {
        t.id();
        t.enum_native("mood", "mood").default_sql("'sad'");
        t.enum_native("prev", "mood").null();
    });

    s.create_table("new_name", |t| {
        t.id();
        t.string("caption").null().default("cap");
        t.string("slug").null();
        t.index("caption").name("index_new_name_on_caption");
        t.index("slug").name("index_new_name_on_slug").unique();
        t.check_constraint("slug_ok", "slug::text <> ''::text");
    });

    s.create_table("packed", |t| {
        t.bigint("id").primary_key();
        t.text("note").null();
        t.integer("code").null();
        t.composite("n", "numeric(4,-2)").null();
        t.integer("price").null();
        t.index(Vec::<&str>::new()).expression("(price * 2)").name("packed_twice");
    });

    s.create_table("pairs", |t| {
        t.integer("one").null();
        t.integer("two").null();
    });

    s.create_table("parted", |t| {
        t.options("PARTITION BY RANGE (a)");
        t.integer("a").null();
        t.text("b").null();
        t.index("a").name("parted_a");
    });

    s.create_table("parted_high", |t| {
        t.integer("a").null();
        t.text("b").null();
        t.index("a").name("parted_high_a_idx");
    });

    s.create_table("parted_low", |t| {
        t.integer("a").null();
        t.text("b").null();
        t.index("a").name("parted_low_a_idx");
        t.index("b").name("parted_low_b");
        t.index("a").name("a_twin");
    });

    s.create_table("parts", |t| {
        t.bigserial("id");
        t.bigserial("no");
        t.primary_key(["id", "no"]);
    });

    s.create_table("pg_things", |t| {
        t.comment("a table's comment");
        t.id();
        t.serial("seq");
        t.bigserial("big_seq");
        t.array("words", |e| { e.text(); }).default_sql("'{}'");
        t.composite("home", "address").null();
        t.composite("cash", "custom_money").null();
        t.composite("span", "floatrange").null();
        t.bit("flags", 8).null();
        t.bit_varying("more_flags", 9).null();
        t.uuid("ref").default_sql("gen_random_uuid()");
        t.string("coll").collation(Collation::Binary).null().comment("a column's comment");
        t.integer("room");
        t.timestamp("from_at");
        t.timestamp("to_at");
        t.index("cash").name("index_pg_things_on_cash");
    });
    s.execute("ALTER TABLE \"pg_things\" ADD CONSTRAINT \"room_seq_uq\" UNIQUE (\"room\", \"seq\") DEFERRABLE INITIALLY DEFERRED");
    s.execute("ALTER TABLE \"pg_things\" ADD CONSTRAINT \"no_overlap\" EXCLUDE USING gist (tstzrange(from_at, to_at) WITH &&) WHERE (room > 0)");

    s.create_table("publishers", |t| {
        t.uuid("id").primary_key();
        t.string("name");
        t.index("name").name("index_publishers_on_name");
    });

    s.create_table("quick", |t| {
        t.id();
    });

    s.create_table("raw_things", |t| {
        t.integer("id").primary_key();
        t.integer("a").null().default_sql("(1 + 2)");
        t.text("b").default("q");
        t.string("c").limit(5).null();
        t.check_constraint("raw_things_b_check", "b <> 'z'::text");
    });
    s.execute("ALTER TABLE \"raw_things\" ADD CONSTRAINT \"raw_things_c_key\" UNIQUE (\"c\")");

    s.create_table("reviews", |t| {
        t.id();
        t.bigint("book_id");
        t.bigint("author_id").null();
        t.uuid("publisher_id").null();
        t.string("subject_type").null().default("Book");
        t.string("subject_id").null();
        t.datetime("created_at").precision(3).null();
        t.datetime("updated_at").precision(3).null();
        t.index("book_id").name("index_reviews_on_book_id");
        t.index("publisher_id").name("index_reviews_on_publisher_id");
        t.index(["subject_type", "subject_id"]).name("index_reviews_on_subject");
    });

    s.create_table("scratch", |t| {
        t.id();
        t.string("z").null().default("zed");
        t.datetime("created_at").null();
        t.datetime("updated_at").null();
        t.bigint("book_id").null();
        t.bigint("review_id").null();
        t.string("owner_type").null();
        t.bigint("owner_id").null();
        t.index(["owner_type", "owner_id"]).name("index_scratch_on_owner");
        t.index("review_id").name("index_scratch_on_review_id");
    });

    s.create_table("searched", |t| {
        t.id();
        t.tsvector("body").null();
        t.integer("n").null();
        t.index(Vec::<&str>::new()).expression("n int4_minmax_multi_ops (values_per_range='16')").name("searched_range").using("brin");
        t.index(Vec::<&str>::new()).expression("body tsvector_ops (siglen='32')").name("searched_sig").using("gist");
        t.index(Vec::<&str>::new()).expression("n, n DESC").name("searched_twice");
    });

    s.create_table("tags", |t| {
        t.id();
        t.string("name");
    });

    s.create_table("tenants", |t| {
        t.bigint("region_id");
        t.bigint("id");
        t.string("name");
        t.primary_key(["region_id", "id"]);
    });

    s.create_table("vehicles", |t| {
        t.id();
        t.text("name").default("x");
        t.integer("wheels").null();
        t.check_constraint("some_wheels", "wheels > 0");
    });

    s.create_table("trains", |t| {
        t.options("INHERITS (vehicles, engines)");
        t.integer("power").null();
        t.integer("cars").null();
        t.index("name").name("trains_by_name");
    });

    s.execute("ALTER TABLE late DROP CONSTRAINT late_pkey, ADD CONSTRAINT late_id PRIMARY KEY (id) DEFERRABLE INITIALLY DEFERRED");
    s.execute("ALTER TABLE packed DROP CONSTRAINT packed_pkey, ADD CONSTRAINT packed_pkey PRIMARY KEY (id) INCLUDE (note)");
    s.execute("ALTER TABLE packed ADD CONSTRAINT packed_code UNIQUE (code) INCLUDE (note)");

    s.add_foreign_key("books", "authors").column("author_id").on_delete(OnDelete::Cascade).on_update(OnDelete::Restrict);
    s.add_foreign_key("books", "authors").column("editor_id").name("books_editor_fk").on_delete(OnDelete::SetNull).on_update(OnDelete::Cascade).deferrable();
    s.add_foreign_key("books", "publishers").column("publisher_id").deferrable_immediate();
    s.add_foreign_key("\"dot.ted\"", "packed").column("late_id").primary_key("code").name("dot.ted_late_id_fkey");
    s.add_foreign_key("late", "packed").column("packed_id").name("late_packed").on_delete(OnDelete::Cascade);
    s.add_foreign_key("leases", "authors").column("author_id").on_delete(OnDelete::SetDefault);
    s.add_foreign_key("leases", "tenants").column(["tenant_region_id", "tenant_id"]).primary_key(["region_id", "id"]);
    s.add_foreign_key("reviews", "books").column("book_id").on_delete(OnDelete::Cascade);
    s.add_foreign_key("reviews", "publishers").column("publisher_id");
    s.add_foreign_key("scratch", "books").column("book_id").validate(false);
    s.add_foreign_key("scratch", "reviews").column("review_id");
    s.create_view("z_base", "SELECT id AS book,\n    title AS \"as\",\n    author_id\n   FROM books\n  WHERE ((status)::text = 'published'::text)");
    s.create_view("b_on_z", "SELECT book AS b,\n    'x as y'::text AS label\n   FROM z_base");
    s.create_materialized_view("book_counts", "SELECT author_id,\n    count(*) AS n\n   FROM books\n  GROUP BY author_id");
    s.create_view("cheap", "SELECT id,\n    price\n   FROM packed");
    s.create_view("collated_names", "SELECT name,\n    ('a'::text COLLATE no_case) AS a\n   FROM collated");
    s.execute(r#"CREATE VIEW "dotted.view" AS SELECT e
   FROM "dotted.table""#);
    s.create_view("totals", "SELECT total(a) AS a\n   FROM rowed");
    s.execute("ALTER TABLE rowed ADD CONSTRAINT rowed_positive CHECK ((a_of(rowed.*) > 0))");
    s.execute("ALTER TABLE rowed ALTER COLUMN a SET DEFAULT a_of(NULL::rowed)");
    s.execute("CREATE INDEX rowed_a ON rowed USING btree (a_of(rowed.*))");
    s.execute("COMMENT ON INDEX \"rowed_a\" IS 'of the row'");
    s.execute("ALTER DOMAIN small ADD CONSTRAINT small_high CHECK ((VALUE < 9)) NOT VALID");
    s.execute("ALTER SEQUENCE before_id_seq OWNED BY \"behind\".\"id\"");
    s.execute("ALTER SEQUENCE behind_k_seq RENAME TO \"before_k_seq\"");
    s.execute("ALTER SEQUENCE loose_n_seq OWNED BY \"loose\".\"n\"");
    s.execute("ALTER SEQUENCE spare OWNED BY \"accounts\".\"account_no\"");
    s.execute("ALTER TABLE behind RENAME CONSTRAINT behind_pkey TO before_pkey");
    s.execute("ALTER TABLE behind ALTER COLUMN k SET GENERATED ALWAYS");
    s.execute("ALTER TABLE packed ALTER COLUMN note SET COMPRESSION pglz");
    s.execute("ALTER TABLE packed ALTER COLUMN price SET (n_distinct = '7')");
    s.execute("ALTER VIEW cheap ALTER COLUMN price SET DEFAULT 5");
    s.execute("ALTER TABLE pairs OF pair");
    s.execute("ALTER TABLE packed SET (toast.autovacuum_enabled = 'false')");
    s.execute("ALTER TABLE parted ATTACH PARTITION parted_high FOR VALUES FROM (10) TO (20)");
    s.execute("ALTER TABLE parted ATTACH PARTITION parted_low FOR VALUES FROM (0) TO (10)");
    s.execute("CREATE INDEX parted_b ON ONLY parted USING btree (b)");
    s.execute("ALTER INDEX parted_b ATTACH PARTITION parted_low_b");
    s.execute("ALTER INDEX packed_twice ALTER COLUMN 1 SET STATISTICS 50");
    s.execute("CREATE STATISTICS packed_xy ON code, price FROM packed");
    s.execute(r#"CREATE RULE keep AS
    ON DELETE TO late DO INSTEAD NOTHING"#);
    s.execute("CREATE TRIGGER invoices_touch BEFORE UPDATE ON invoices FOR EACH ROW EXECUTE FUNCTION touch()");
    s.execute("COMMENT ON COLLATION no_case IS 'any case'");
    s.execute("COMMENT ON COLUMN pair.two IS 'attribute'");
    s.execute("COMMENT ON CONSTRAINT late_packed on late IS 'fk'");
    s.execute("COMMENT ON CONSTRAINT small_high ON DOMAIN small IS 'not yet'");
    s.execute("COMMENT ON RULE keep on late IS 'rule'");
    s.execute("COMMENT ON SEQUENCE before_id_seq IS 'sequence'");
    s.execute("COMMENT ON STATISTICS packed_xy IS 'statistics'");
}
