// This file is auto-generated from the current state of the database. Instead
// of editing this file, please use the migrations feature to incrementally
// modify your database, and then regenerate this schema definition.

use loco_orm::migrate::prelude::*;

pub fn schema(s: &mut Schema) {
    s.create_table("accounts", |t| {
        t.id();
        t.string("name").limit(40).null();
        t.string("email").null();
        t.integer("age").null().default(0);
        t.big_integer("big").null();
        t.float("ratio").null();
        t.decimal("balance", 10, 2).null().default_sql("0.0");
        t.boolean("active").default(true);
        t.date("born_on").null();
        t.datetime("seen_at").null();
        t.time("alarm").precision(6).null();
        t.binary("avatar").null();
        t.json("prefs").null();
        t.timestamp("created_at");
        t.timestamp("updated_at");
        t.string("handle").limit(60).null();
        t.integer("score").default(7);
        t.index(Vec::<&str>::new())
            .expression("lower(email::text)")
            .name("idx_accounts_lower_email");
        t.check("accounts_age_nonneg", "age >= 0");
    });

    s.create_table("audits", |t| {
        t.id();
        t.string("action").null();
        t.integer("n").null().default(1);
    });

    s.create_table("comments", |t| {
        t.id();
        t.big_integer("post_id");
        t.string("author_type").null();
        t.big_integer("author_id").null();
        t.text("body").null();
        t.timestamp("created_at");
        t.timestamp("updated_at");
        t.index(["author_type", "author_id"])
            .name("index_comments_on_author");
        t.index("post_id").name("index_comments_on_post_id");
    });

    s.create_table("labels", |t| {
        t.id();
        t.string("name");
        t.index("name").name("index_labels_on_name").unique();
    });

    s.create_table("posts", |t| {
        t.id();
        t.big_integer("account_id").null();
        t.string("headline");
        t.text("body");
        t.integer("views");
        t.timestamp("created_at");
        t.timestamp("updated_at");
        t.index("account_id").name("index_posts_on_account_id");
        t.index(["account_id", "headline"])
            .name("index_posts_on_account_id_and_headline")
            .unique();
        t.check("posts_views_nonneg", "views >= 0");
    });

    s.add_foreign_key("comments", "post_id", "posts", "id");
    s.add_foreign_key("posts", "account_id", "accounts", "id")
        .on_delete(OnDelete::SetNull);
}
