//! Row-value ordering comparison (D1155): `(a, b).gt(..)` / `ge` / `lt` / `le`, the keyset
//! predicate. Rails shape: `where("(created_at, id) > (?, ?)", ..)`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::Dialect;

use super::common;
use common::UpOnly;

#[model(table_name = "d1155_events")]
pub struct Event {
    pub id: Id<Event>,
    pub day: i64,
    pub seq: i64,
}

fn migrations() -> Migrations {
    Migrations::new().add(
        1,
        "m",
        UpOnly(|s: &mut loco_orm::migrate::Schema| {
            s.create_table("d1155_events", |t| {
                t.id();
                t.integer("day");
                t.integer("seq");
            });
        }),
    )
}

async fn seed(db: &Db) {
    Migrator::new(db, migrations()).up().await.unwrap();
    // (day, seq): (1,1) (1,2) (2,1) (2,2) (3,1)
    for (day, seq) in [(1, 1), (1, 2), (2, 1), (2, 2), (3, 1)] {
        Event::new()
            .set(Event::day, day)
            .set(Event::seq, seq)
            .create()
            .on(db)
            .await
            .unwrap();
    }
}

macro_rules! ids {
    ($db:expr, $cond:expr) => {
        Event::filter($cond)
            .order(Event::day)
            .order(Event::seq)
            .select((Event::day, Event::seq))
            .all()
            .on($db)
            .await
            .unwrap()
    };
}

#[tokio::test]
async fn row_value_ordering_compares_lexicographically() {
    for db in common::dbs("d1155_rows").await {
        seed(&db).await;
        let key = (Event::day, Event::seq);
        // Not a per-column AND: (1,2) is below (2,1) although seq 2 > 1.
        assert_eq!(ids!(&db, key.gt((1, 2))), [(2, 1), (2, 2), (3, 1)]);
        assert_eq!(ids!(&db, key.ge((2, 1))), [(2, 1), (2, 2), (3, 1)]);
        assert_eq!(ids!(&db, key.lt((2, 1))), [(1, 1), (1, 2)]);
        assert_eq!(ids!(&db, key.le((2, 1))), [(1, 1), (1, 2), (2, 1)]);
    }
}

#[test]
fn row_value_ordering_sql() {
    let q = |d| {
        Event::filter((Event::day, Event::seq).gt((1, 2)))
            .select(Event::id)
            .to_sql(d)
            .unwrap()
    };
    assert_eq!(
        q(Dialect::Sqlite),
        r#"SELECT "d1155_events"."id" FROM "d1155_events" WHERE ("d1155_events"."day", "d1155_events"."seq") > (?, ?)"#
    );
    assert_eq!(
        q(Dialect::Postgres),
        r#"SELECT "d1155_events"."id" FROM "d1155_events" WHERE ("d1155_events"."day", "d1155_events"."seq") > ($1, $2)"#
    );
}
