//! W4: every operation of SPEC §10.2 is inverted by `down`: up then down leaves the
//! schema as it was, on SQLite and (with `ORM_PG_URL`) on Postgres, each in its own
//! schema.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::{dbs, round_trip, round_trip_if, F};
use loco_orm::migrate::prelude::*;

fn base(s: &mut Schema) {
    s.create_enum("w4_mood", ["happy", "sad"]);
    s.create_table("authors", |t| {
        t.id();
        t.string("name").limit(100);
        t.timestamps();
    });
    s.create_table("posts", |t| {
        t.id();
        t.references("author_id", "authors").foreign_key(true);
        t.string("title");
        t.text("body").null();
        t.integer("votes").default(0);
        t.bigint("editor_id").null();
        t.timestamps();
        t.index(["title", "created_at"]);
        t.check_constraint("title_present", "length(title) > 0");
    });
    s.create_table("notes", |t| {
        t.id();
        t.string("title").limit(50);
        t.timestamps();
        t.index("title");
    });
    s.create_view("author_names", "SELECT name FROM authors");
}

macro_rules! inversion {
    ($name:ident, $op:expr) => {
        #[tokio::test]
        async fn $name() {
            for db in dbs(concat!("w4_inv_", stringify!($name))).await {
                round_trip(&db, F(base), F($op)).await;
            }
        }
    };
    ($name:ident, pg_only_visible, $op:expr) => {
        #[tokio::test]
        async fn $name() {
            for db in dbs(concat!("w4_inv_", stringify!($name))).await {
                let pg = db.dialect() == Dialect::Postgres;
                common::round_trip_if(&db, F(base), F($op), pg).await;
            }
        }
    };
}

inversion!(create_table, |s| {
    s.create_table("comments", |t| {
        t.id();
        t.references("post_id", "posts")
            .foreign_key(true)
            .on_delete(OnDelete::Cascade);
        t.text("body");
        t.enum_text("state", ["draft", "live"]).default("draft");
        t.enum_int("level", [1, 2, 3]).default(1_i16);
        t.enum_native("mood", "w4_mood").null();
        t.decimal("price", 10, 2).null();
        t.char("code", 3).null();
        t.boolean("ok").default(true);
        t.uuid("token").null();
        t.jsonb("meta").null();
        t.binary("data").null();
        t.date("day").null();
        t.time("at").null();
        t.datetime("local").null();
        t.float("f").null();
        t.double("g").null();
        t.small_integer("si").null();
        t.string("note")
            .limit(20)
            .collation(Collation::Binary)
            .null();
        t.morph("subject");
        t.soft_delete();
        t.lock_version();
        t.timestamps();
        t.unique(["post_id", "state"]);
        t.check_constraint("body_len", "length(body) > 0");
    });
});

inversion!(create_join_table, |s| {
    s.create_join_table("posts", "tags", |t| {
        t.unique(["post_id", "tag_id"]);
    });
});

inversion!(drop_table_with, |s| {
    s.drop_table_with("notes", |t| {
        t.id();
        t.string("title").limit(50);
        t.timestamps();
        t.index("title");
    });
});

inversion!(rename_table, |s| s.rename_table("notes", "memos"));

inversion!(add_column_with_index, |s| {
    s.add_column("posts", "subtitle", |c| {
        c.string().limit(80).null().index();
    });
});

inversion!(add_column_not_null_with_default, |s| {
    s.add_column("posts", "rank", |c| {
        c.integer().default(5);
    });
});

inversion!(add_column_unique, |s| {
    s.add_column("posts", "slug", |c| {
        c.string().null().unique();
    });
});

inversion!(add_column_default_sql, |s| {
    s.add_column("posts", "seen_at", |c| {
        c.timestamp().default_sql("CURRENT_TIMESTAMP");
    });
});

inversion!(remove_column_with, |s| {
    s.remove_column_with("posts", "body", |c| {
        c.text().null();
    });
});

inversion!(rename_column, |s| s
    .rename_column("posts", "title", "headline"));

inversion!(change_column_with_from, |s| {
    s.change_column("posts", "votes", |c| {
        c.bigint().default(0);
    })
    .from(|c| {
        c.integer().default(0);
    });
});

inversion!(change_null_to_not_null, |s| {
    s.change_column_null("posts", "body", false)
        .backfill(String::new());
});

inversion!(change_null_to_nullable, |s| {
    s.change_column_null("posts", "title", true);
});

inversion!(change_default, |s| s
    .change_column_default("posts", "votes", 0, 1));

inversion!(change_default_to_none, |s| {
    s.change_column_default("posts", "votes", 0, DefaultValue::none());
});

inversion!(add_index_partial_unique, |s| {
    s.add_index("posts", "title")
        .unique()
        .where_("body IS NOT NULL");
});

inversion!(add_index_expression, |s| {
    s.add_index("notes", Vec::<&str>::new())
        .expression("lower(title)")
        .name("index_notes_on_lower_title");
});

inversion!(remove_index, |s| {
    s.remove_index("posts", ["title", "created_at"]);
});

inversion!(add_foreign_key, |s| {
    s.add_foreign_key("posts", "authors")
        .column("editor_id")
        .on_delete(OnDelete::SetNull);
});

inversion!(remove_foreign_key, |s| {
    s.remove_foreign_key("posts", "authors").column("author_id");
});

inversion!(add_reference, |s| {
    s.add_reference("posts", "reviewer_id", "authors").null();
});

inversion!(remove_reference, |s| {
    s.remove_reference("posts", "author_id", "authors")
        .foreign_key(true);
});

inversion!(add_check, |s| s.add_check_constraint(
    "posts",
    "votes_positive",
    "votes >= 0"
));

inversion!(remove_check, |s| {
    s.remove_check_constraint("posts", "title_present", "length(title) > 0");
});

inversion!(create_enum_and_column, |s| {
    s.create_enum("w4_color", ["red", "green"]);
    s.add_column("posts", "color", |c| {
        c.enum_native("w4_color").null();
    });
});

inversion!(drop_enum, pg_only_visible, |s| {
    s.drop_enum("w4_mood", ["happy", "sad"]);
});

inversion!(create_view, |s| {
    s.create_view("post_titles", "SELECT id, title FROM posts");
});

inversion!(drop_view, |s| s
    .drop_view("author_names", "SELECT name FROM authors"));

inversion!(execute_with_down, |s| {
    s.execute_with_down("CREATE TABLE raw_t (x integer)", "DROP TABLE raw_t");
});

inversion!(change_table, |s| {
    s.change_table("posts", |t| {
        t.string("summary").null();
        t.index("summary");
        t.rename("body", "content");
        t.check_constraint("summary_len", "length(summary) < 500");
        t.references("reviewer_id", "authors").null();
    });
});

inversion!(revert_block, |s| {
    s.revert(|s| {
        s.add_column("posts", "body", |c| {
            c.text().null();
        });
    });
});

inversion!(on_dialect, |s| {
    s.on(Dialect::Postgres, |s| {
        s.add_column("posts", "tags", |c| {
            c.array(|e| {
                e.text();
            })
            .null();
        });
    });
    s.on(Dialect::Sqlite, |s| {
        s.add_column("posts", "tags", |c| {
            c.json().null();
        });
    });
});

inversion!(rename_then_rebuild, |s| {
    // SQLite rebuilds the renamed table from the replayed definition.
    s.rename_column("posts", "title", "headline");
    s.change_column_null("posts", "headline", true);
});

#[tokio::test]
async fn concurrently_index() {
    for db in dbs("w4_inv_concurrently").await {
        round_trip_if(
            &db,
            F(base),
            F(|s| {
                s.add_index("posts", "votes").concurrently();
            }),
            true,
        )
        .await;
    }
}
