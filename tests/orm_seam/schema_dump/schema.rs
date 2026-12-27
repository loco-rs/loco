// This file is auto-generated from the current state of the database. Instead
// of editing this file, please use the migrations feature to incrementally
// modify your database, and then regenerate this schema definition.

use loco_rs::orm::migrate::prelude::*;

pub fn schema(s: &mut Schema) {
    s.compat(Compat::V8_1);
    // The migrations this schema holds.
    s.versions([
        20240101000001,
        20240101000002,
    ]);

    s.create_table("authors", |t| {
        t.id();
        t.string("name");
        t.json("settings").null();
        t.datetime("created_at");
        t.datetime("updated_at");
        t.index("name").name("index_authors_on_name").unique();
    });

    s.create_table("books", |t| {
        t.id();
        t.string("title");
        t.bigint("copies").default(5000000000_i64);
        t.bigint("author_id");
    });

    s.add_foreign_key("books", "authors").column("author_id").on_delete(OnDelete::Cascade);
}
