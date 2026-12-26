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
        20260101000007,
        20260101000008,
        20260101000009,
    ]);

    s.create_virtual_table("notes", "fts5", ["title", "body", "tokenize = 'porter'"]);

    s.create_table("authors", |t| {
        t.id();
        t.string("name").limit(80);
        t.string("email").unique();
        t.string("bio").null().default("it's \"quoted\" \\ back\nand a line");
        t.boolean("active").default(true);
        t.datetime("created_at");
        t.datetime("updated_at");
        t.index(Vec::<&str>::new()).expression("lower(name)").name("authors_lower_name");
        t.index(["name", "email"]).name("index_authors_on_name_and_email").unique();
        t.check_constraint("name_or_mail", "name <> '' OR email LIKE '%@%'");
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
        t.double("score").default(-0.25);
        t.decimal("price", 10, 2).default_sql("9.90").check("price >= 0");
        t.decimal_unbounded("ratio").null();
        t.binary("cover").null();
        t.date("published_on").null().default_sql("CURRENT_DATE");
        t.time("opens_at").null();
        t.datetime("sold_at").null().default_sql("CURRENT_TIMESTAMP");
        t.datetime("starts_at").precision(0).null();
        t.datetime("plain_at").precision(None).null();
        t.char("token", 36).null();
        t.json("doc").null();
        t.json("meta").default_sql("'{\"a\": [1, 2]}'");
        t.string("status").default("draft").check("\"status\" IN ('draft', 'published')");
        t.small_integer("level").default(1).check("\"level\" IN (1, 2, 3)");
        t.string("code").null();
        t.integer("total").generated("pages * 2");
        t.bigint("author_id");
        t.bigint("editor_id").null();
        t.char("publisher_id", 36).null();
        t.integer("lock_version").default(0);
        t.datetime("deleted_at").null();
        t.datetime("created_at");
        t.datetime("updated_at");
        t.string("subtitle").default("untitled");
        t.index("token").name("books_by_token");
        t.index("isbn").name("books_live_isbn").unique().where_("deleted_at IS NULL");
        t.index(Vec::<&str>::new()).expression("lower(title), pages DESC").name("books_mixed").where_("pages > 1");
        t.index("title").name("books_pub").where_("status = 'published' AND pages > 10");
        t.index("sold").name("index_books_on_sold");
        t.index(["title", "published_on"]).name("index_books_on_title_and_published_on").desc("published_on");
        t.check_constraint("pages_ok", "pages >= 0 AND pages < 100000");
    });

    s.create_table("books_tags", |t| {
        t.integer("book_id");
        t.integer("tag_id");
        t.index(["tag_id", "book_id"]).name("index_books_tags_on_tag_id_and_book_id").unique();
    });

    s.create_table("copied", |t| {
        t.integer("id").null();
        t.text("name").null();
    });

    s.create_table("countries", |t| {
        t.string("iso").limit(2).primary_key();
        t.string("name").unique();
    });

    s.create_table("forced", |t| {
        t.id();
    });

    s.create_table("leases", |t| {
        t.id();
        t.bigint("tenant_region_id");
        t.bigint("tenant_id");
        t.bigint("author_id").default(1);
    });

    s.create_table("new_name", |t| {
        t.id();
        t.string("caption").null().default("cap");
        t.string("slug").null();
        t.index("caption").name("index_new_name_on_caption");
        t.index("slug").name("index_new_name_on_slug").unique();
        t.check_constraint("slug_ok", "slug <> ''");
    });

    s.create_table("nocase", |t| {
        t.id();
        t.string("code").collation(Collation::NoCase).null().unique();
        t.integer("twice").null().virtual_as("length(code) * 2");
    });

    s.create_table("publishers", |t| {
        t.char("id", 36).primary_key();
        t.string("name");
        t.index("name").name("index_publishers_on_name");
    });

    s.execute("CREATE TABLE raw_strict (a INT NOT NULL, b ANY) STRICT");
    s.execute("CREATE INDEX raw_strict_a ON raw_strict (a)");

    s.create_table("raw_things", |t| {
        t.integer("id").primary_key();
        t.integer("a").null().default_sql("1 + 2");
        t.text("b").default("q").check("b <> 'z'");
        t.string("c").limit(5).null().unique();
    });

    s.create_table("reviews", |t| {
        t.id();
        t.integer("book_id");
        t.integer("author_id").null();
        t.char("publisher_id", 36).null();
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
        t.integer("review_id").null();
        t.string("owner_type").null();
        t.bigint("owner_id").null();
        t.index(["owner_type", "owner_id"]).name("index_scratch_on_owner_type_and_owner_id");
        t.index("review_id").name("index_scratch_on_review_id");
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

    s.add_foreign_key("books", "authors").column("author_id").on_delete(OnDelete::Cascade).on_update(OnDelete::Restrict);
    s.add_foreign_key("books", "authors").column("editor_id").name("books_editor_fk").on_delete(OnDelete::SetNull).on_update(OnDelete::Cascade).deferrable();
    s.add_foreign_key("books", "publishers").column("publisher_id").deferrable_immediate();
    s.add_foreign_key("leases", "authors").column("author_id").on_delete(OnDelete::SetDefault);
    s.add_foreign_key("leases", "tenants").column(["tenant_region_id", "tenant_id"]).primary_key(["region_id", "id"]);
    s.add_foreign_key("reviews", "books").column("book_id").on_delete(OnDelete::Cascade);
    s.add_foreign_key("reviews", "publishers").column("publisher_id");
    s.add_foreign_key("scratch", "books").column("book_id");
    s.add_foreign_key("scratch", "reviews").column("review_id");
    s.create_view("z_base", "SELECT id AS book, title AS \"as\", author_id FROM books WHERE status = 'published'");
    s.create_view("b_on_z", "SELECT book AS b, 'x as y' AS label FROM z_base");
    s.execute("CREATE TRIGGER raw_touch AFTER UPDATE ON raw_things BEGIN SELECT 1; END");
}
