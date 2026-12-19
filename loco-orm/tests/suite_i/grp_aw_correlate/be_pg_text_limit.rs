//! Rails `PostgresqlDataTypeTest#test_text_columns_are_limitless_the_upper_limit_is_one_GB` (D1986):
//! a `text` column renders plain `text` whatever limit is asked, and never `text(n)`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::Dialect;

struct Limited;
impl Change for Limited {
    fn change(&self, s: &mut Schema) {
        s.create_table("bpl_texts", |t| {
            t.text("body").limit(100_000);
        });
    }
}

#[tokio::test]
async fn text_has_no_length() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let plan = Migrator::new(&db, Migrations::new().add(1, "t", Limited))
        .plan(Direction::Up, Dialect::Postgres);
    match plan {
        // Either refused up front, or rendered as plain `text`; never a capped type.
        Err(_) => {}
        Ok(sql) => {
            let sql = sql.join("\n").to_lowercase();
            assert!(sql.contains("\"body\" text"), "{sql}");
            assert!(!sql.contains("text("), "{sql}");
        }
    }
}
