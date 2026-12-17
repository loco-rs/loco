//! Migrations steps M01..M16 (D1854): one migration per step, then the schema it left, read with SQL both sides share.

use std::future::Future;
use std::pin::Pin;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

pub type Step = for<'a> fn(&'a Db, &'a str) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("M01", |db, _| Box::pin(step(db, 1))),
    ("M02", |db, _| Box::pin(step(db, 2))),
    ("M03", |db, _| Box::pin(step(db, 3))),
    ("M04", |db, _| Box::pin(step(db, 4))),
    ("M05", |db, _| Box::pin(step(db, 5))),
    ("M06", |db, _| Box::pin(step(db, 6))),
    ("M07", |db, _| Box::pin(step(db, 7))),
    ("M08", |db, _| Box::pin(step(db, 8))),
    ("M09", |db, _| Box::pin(step(db, 9))),
    ("M10", |db, _| Box::pin(step(db, 10))),
    ("M11", |db, _| Box::pin(step(db, 11))),
    ("M12", |db, _| Box::pin(step(db, 12))),
    ("M13", |db, _| Box::pin(step(db, 13))),
    ("M14", |db, _| Box::pin(step(db, 14))),
    ("M15", |db, _| Box::pin(step(db, 15))),
    ("M16", |db, _| Box::pin(redo(db))),
    ("M17", |db, _| Box::pin(reload(db))),
];

fn migrator(db: &Db) -> Migrator<'_> {
    Migrator::new(
        db,
        Migrations::new()
            .add(1, "m01_accounts", M01)
            .add(2, "m02_posts", M02)
            .add(3, "m03_tags", M03)
            .add(4, "m04_account_columns", M04)
            .add(5, "m05_rename_column", M05)
            .add(6, "m06_rename_table", M06)
            .add(7, "m07_indexes", M07)
            .add(8, "m08_remove_index", M08)
            .add(9, "m09_join_foreign_keys", M09)
            .add(10, "m10_check", M10)
            .add(11, "m11_defaults", M11)
            .add(12, "m12_change_column", M12)
            .add(13, "m13_nullify", M13)
            .add(14, "m14_comments", M14)
            .add(15, "m15_drop_and_rename", M15),
    )
}

/// The schema as the dump renders it, after all fifteen migrations.
pub async fn dump_text(db: &Db) -> String {
    migrator(db).up().await.expect("migrate");
    db.dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .expect("dump")
        .render()
}

struct Load(bool);
impl Change for Load {
    fn change(&self, s: &mut Schema) {
        if self.0 {
            crate::dump_pg::schema(s);
        } else {
            crate::dump_sqlite::schema(s);
        }
    }
}

/// Dump the schema, empty the database, load the dump, read the schema again.
async fn reload(db: &Db) -> Value {
    let pg = db.dialect() == loco_orm::Dialect::Postgres;
    let current = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .expect("dump")
        .render();
    let committed = if pg {
        include_str!("dump_pg.rs")
    } else {
        include_str!("dump_sqlite.rs")
    };
    assert_eq!(
        current, committed,
        "the dump changed: regenerate src/dump_{{sqlite,pg}}.rs with `migrations dump <url>`"
    );
    let tables = lines(db, if pg {
        "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' AND table_name NOT IN ('schema_migrations', 'ar_internal_metadata')"
    } else {
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT IN ('schema_migrations', 'ar_internal_metadata')"
    }).await;
    if !pg {
        raw::execute("PRAGMA foreign_keys = OFF")
            .run(db)
            .await
            .expect("pragma");
    }
    for t in tables {
        raw::execute(&format!(
            "DROP TABLE \"{t}\"{}",
            if pg { " CASCADE" } else { "" }
        ))
        .run(db)
        .await
        .expect("drop");
    }
    if !pg {
        raw::execute("PRAGMA foreign_keys = ON")
            .run(db)
            .await
            .expect("pragma");
    }
    Migrator::new(db, Migrations::new().add(100, "load_dump", Load(pg)))
        .up()
        .await
        .expect("load the dump");
    introspect(db).await
}

async fn step(db: &Db, n: i64) -> Value {
    migrator(db).up_to(n).await.expect("migrate");
    introspect(db).await
}

/// Revert migration 14 and apply it again: the schema must come back the same.
async fn redo(db: &Db) -> Value {
    let m = migrator(db);
    m.down_matching(|v, _| v == 14).await.expect("down");
    let down = introspect(db).await;
    m.up_matching(|v, _| v == 14).await.expect("up");
    json!({"down": down, "up": introspect(db).await})
}

struct M01;
impl Change for M01 {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(40);
            t.string("email").null();
            t.text("bio").null();
            t.integer("age").default(0).null();
            t.bigint("big").null();
            t.float("ratio").null();
            t.decimal("balance", 10, 2).default(0).null();
            t.boolean("active").default(true);
            t.date("born_on").null();
            t.datetime("seen_at").null();
            t.time("alarm").null();
            t.binary("avatar").null();
            t.json("prefs").null();
            t.timestamps();
        });
    }
}

struct M02;
impl Change for M02 {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.references("account_id", "accounts")
                .foreign_key(true)
                .on_delete(OnDelete::Cascade);
            t.string("title");
            t.text("body").null();
            t.integer("views").default(0);
            t.check_constraint("posts_views_nonneg", "views >= 0");
            t.timestamps();
        });
    }
}

struct M03;
impl Change for M03 {
    fn change(&self, s: &mut Schema) {
        s.create_table("tags", |t| {
            t.id();
            t.string("name");
            t.unique("name");
        });
        s.create_table("posts_tags", |t| {
            t.bigint("post_id");
            t.bigint("tag_id");
            t.unique(["post_id", "tag_id"]);
        });
    }
}

struct M04;
impl Change for M04 {
    fn change(&self, s: &mut Schema) {
        s.add_column("accounts", "nickname", |c| {
            c.string().limit(20).null();
        });
        s.add_column("accounts", "score", |c| {
            c.integer().default(5);
        });
        s.remove_column_with("accounts", "bio", |c| {
            c.text().null();
        });
    }
}

struct M05;
impl Change for M05 {
    fn change(&self, s: &mut Schema) {
        s.rename_column("accounts", "nickname", "handle");
    }
}

struct M06;
impl Change for M06 {
    fn change(&self, s: &mut Schema) {
        s.rename_table("tags", "labels");
    }
}

struct M07;
impl Change for M07 {
    fn change(&self, s: &mut Schema) {
        s.add_index("posts", ["account_id", "title"]).unique();
        s.add_index("posts", "title")
            .where_("views > 0")
            .name("index_posts_on_title_active");
        s.add_index("accounts", Vec::<&str>::new())
            .expression("lower(email)")
            .name("idx_accounts_lower_email");
    }
}

struct M08;
impl Change for M08 {
    fn change(&self, s: &mut Schema) {
        s.remove_index("posts", "title")
            .name("index_posts_on_title_active")
            .where_("views > 0");
    }
}

struct M09;
impl Change for M09 {
    fn change(&self, s: &mut Schema) {
        s.add_foreign_key("posts_tags", "posts")
            .column("post_id")
            .on_delete(OnDelete::Cascade);
        s.add_foreign_key("posts_tags", "labels")
            .column("tag_id")
            .on_delete(OnDelete::Restrict);
    }
}

struct M10;
impl Change for M10 {
    fn change(&self, s: &mut Schema) {
        s.add_check_constraint("accounts", "accounts_age_nonneg", "age >= 0");
    }
}

struct M11;
impl Change for M11 {
    fn change(&self, s: &mut Schema) {
        s.change_column_default("accounts", "score", 5, 7);
        s.change_column_null("accounts", "name", true);
        s.change_column_default("posts", "views", 0, DefaultValue::none());
    }
}

struct M12;
impl Change for M12 {
    fn change(&self, s: &mut Schema) {
        s.change_column("accounts", "handle", |c| {
            c.string().limit(60).null();
        })
        .from(|c| {
            c.string().limit(20).null();
        });
        s.change_column_null("posts", "body", false)
            .backfill("".to_owned());
    }
}

struct M13;
impl Change for M13 {
    fn change(&self, s: &mut Schema) {
        s.change_column_null("posts", "account_id", true);
        s.remove_foreign_key("posts", "accounts")
            .column("account_id")
            .on_delete(OnDelete::Cascade);
        s.add_foreign_key("posts", "accounts")
            .column("account_id")
            .on_delete(OnDelete::SetNull);
    }
}

struct M14;
impl Change for M14 {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
            t.references("post_id", "posts").foreign_key(true);
            t.morph("author").null();
            t.text("body").null();
            t.timestamps();
        });
    }
}

struct M15;
impl Change for M15 {
    fn change(&self, s: &mut Schema) {
        s.drop_table_with("posts_tags", |t| {
            t.bigint("post_id");
            t.bigint("tag_id");
            t.unique(["post_id", "tag_id"]);
        });
        s.create_table_if_not_exists("audits", |t| {
            t.id();
            t.string("action").null();
            t.integer("n").default(1).null();
        });
        s.rename_column("posts", "title", "headline");
    }
}

fn norm(sql: &str) -> String {
    sql.to_lowercase()
        .replace(['"', '`'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn lines(db: &Db, sql: &str) -> Vec<String> {
    raw::query::<(String,)>(sql)
        .all(db)
        .await
        .expect("introspect")
        .into_iter()
        .map(|r| r.0)
        .collect()
}

/// Every table's columns, indexes, foreign keys and constraints, read with the SQL the Ruby side runs too.
async fn introspect(db: &Db) -> Value {
    let pg = db.dialect() == loco_orm::Dialect::Postgres;
    let tables = if pg {
        lines(db, "SELECT table_name FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE' AND table_name NOT IN ('schema_migrations', 'ar_internal_metadata') ORDER BY 1").await
    } else {
        lines(db, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT IN ('schema_migrations', 'ar_internal_metadata') ORDER BY name").await
    };
    let mut out = serde_json::Map::new();
    for t in tables {
        let v = if pg {
            json!({
                "cols": lines(db, &format!("SELECT column_name || '|' || data_type || '|' || COALESCE(CAST(character_maximum_length AS TEXT), '~') || '|' || COALESCE(CAST(numeric_precision AS TEXT), '~') || '|' || COALESCE(CAST(numeric_scale AS TEXT), '~') || '|' || COALESCE(CAST(datetime_precision AS TEXT), '~') || '|' || is_nullable || '|' || COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = 'public' AND table_name = '{t}' ORDER BY ordinal_position")).await,
                "idx": lines(db, &format!("SELECT indexname || '|' || indexdef FROM pg_indexes WHERE schemaname = 'public' AND tablename = '{t}' ORDER BY indexname")).await,
                "cons": lines(db, &format!("SELECT conname || '|' || CAST(contype AS TEXT) || '|' || pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = ('public.' || '{t}')::regclass ORDER BY conname")).await,
            })
        } else {
            json!({
                "cols": lines(db, &format!("SELECT CAST(cid AS TEXT) || '|' || name || '|' || lower(type) || '|' || CAST(\"notnull\" AS TEXT) || '|' || COALESCE(dflt_value, '~') || '|' || CAST(pk AS TEXT) FROM pragma_table_info('{t}') ORDER BY cid")).await,
                "idx": lines(db, &format!("SELECT il.name || '|' || CAST(il.\"unique\" AS TEXT) || '|' || CAST(il.partial AS TEXT) || '|' || il.origin || '|' || COALESCE((SELECT sql FROM sqlite_master WHERE name = il.name), '~') FROM pragma_index_list('{t}') il ORDER BY il.name")).await.iter().map(|l| norm(l)).collect::<Vec<_>>(),
                "fk": lines(db, &format!("SELECT \"table\" || '|' || \"from\" || '|' || COALESCE(\"to\", '~') || '|' || on_update || '|' || on_delete FROM pragma_foreign_key_list('{t}') ORDER BY \"from\", \"table\"")).await,
                "sql": lines(db, &format!("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = '{t}'")).await.iter().map(|l| norm(l)).collect::<Vec<_>>(),
            })
        };
        out.insert(t, v);
    }
    Value::Object(out)
}
