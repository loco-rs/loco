//! What `migrationsx2` found (D2206). A boolean default in migration DDL is `TRUE`/`FALSE` on SQLite as in
//! Rails (`quoted_true`; a bind is `1`/`0`), and `change_column_comment` / `change_table_comment` raise on SQLite
//! (Rails: "`SQLite3Adapter` does not support changing column comments") while a `create_table` comment is
//! ignored there.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;

struct Make;
impl Change for Make {
    fn change(&self, s: &mut Schema) {
        s.create_table("xc_x2_items", |t| {
            t.id();
            t.boolean("flag").default(true);
            t.boolean("off").default(false);
            t.integer("n").null();
            t.comment("kept on PG, ignored on SQLite");
        });
    }
}

struct Retype;
impl Change for Retype {
    fn change(&self, s: &mut Schema) {
        s.change_column_default("xc_x2_items", "n", DefaultValue::none(), true);
        s.add_column("xc_x2_items", "seen", |c| {
            c.boolean().default(true);
        });
        s.change_column_null("xc_x2_items", "n", false)
            .backfill(false);
    }
}

struct Comment;
impl Change for Comment {
    fn change(&self, s: &mut Schema) {
        s.change_column_comment("xc_x2_items", "flag", None, Some("on or off"));
    }
}

struct TableComment;
impl Change for TableComment {
    fn change(&self, s: &mut Schema) {
        s.change_table_comment("xc_x2_items", None, Some("things"));
    }
}

#[tokio::test]
async fn sqlite_boolean_defaults_are_true_and_false() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let migrations = Migrations::new().add(20_260_301_000_301, "make", Make).add(
        20_260_301_000_302,
        "retype",
        Retype,
    );
    Migrator::new(&db, migrations).up().await.unwrap();
    let rows: Vec<(String, String)> = raw::query(
        "SELECT name, COALESCE(dflt_value, '~') FROM pragma_table_info('xc_x2_items') ORDER BY cid",
    )
    .all()
    .on(&db)
    .await
    .unwrap();
    let want = |n: &str| rows.iter().find(|(c, _)| c == n).unwrap().1.clone();
    assert_eq!(want("flag"), "TRUE");
    assert_eq!(want("off"), "FALSE");
    assert_eq!(want("seen"), "TRUE");
    assert_eq!(want("n"), "TRUE");
}

#[tokio::test]
async fn sqlite_change_comments_raise() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let base = Migrations::new().add(20_260_301_000_301, "make", Make);
    Migrator::new(&db, base).up().await.unwrap();
    for (name, change) in [
        ("column", Box::new(Comment) as Box<dyn Change>),
        ("table", Box::new(TableComment)),
    ] {
        let migrations = Migrations::new().add(20_260_301_000_301, "make", Make).add(
            20_260_301_000_399,
            name,
            BoxChange(change),
        );
        let err = Migrator::new(&db, migrations).up().await.unwrap_err();
        assert!(err.to_string().contains("comment"), "{name}: {err}");
    }
}

struct BoxChange(Box<dyn Change>);
impl Change for BoxChange {
    fn change(&self, s: &mut Schema) {
        self.0.change(s);
    }
}
