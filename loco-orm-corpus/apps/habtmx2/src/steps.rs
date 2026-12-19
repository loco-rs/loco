//! Habtmx2 steps X01..X09. Every list is ordered by id.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Link, Work, Writer};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("X01", |db| Box::pin(x01(db))),
    ("X02", |db| Box::pin(x02(db))),
    ("X03", |db| Box::pin(x03(db))),
    ("X04", |db| Box::pin(x04(db))),
    ("X05", |db| Box::pin(x05(db))),
    ("X06", |db| Box::pin(x06(db))),
    ("X07", |db| Box::pin(x07(db))),
    ("X08", |db| Box::pin(x08(db))),
    ("X09", |db| Box::pin(x09(db))),
];

async fn writer(db: &Db, id: i64) -> Writer {
    Writer::find(Id::<Writer>::new(id), db).await.unwrap()
}
async fn work(db: &Db, id: i64) -> Work {
    Work::find(Id::<Work>::new(id), db).await.unwrap()
}

async fn works_of(db: &Db, w: i64) -> Vec<String> {
    writer(db, w)
        .await
        .related(Writer::works)
        .order(Work::id)
        .select(Work::title)
        .all(db)
        .await
        .unwrap()
}

async fn links(db: &Db) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = Link::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|l| (l.writer_id, l.work_id))
        .collect();
    v.sort_unstable();
    v
}

/// X01: reads through the named join table, the scoped association, the other side.
async fn x01(db: &Db) -> Value {
    let a = writer(db, 1).await;
    let published = a
        .related(Writer::published_works)
        .order(Work::id)
        .select(Work::title)
        .all(db)
        .await
        .unwrap();
    let writers_of_3 = work(db, 3)
        .await
        .related(Work::writers)
        .order(Writer::id)
        .select(Writer::name)
        .all(db)
        .await
        .unwrap();
    json!({"works_of_1": works_of(db, 1).await, "published_of_1": published, "writers_of_3": writers_of_3, "links": links(db).await})
}

/// X02: `<<` twice adds two join rows.
async fn x02(db: &Db) -> Value {
    let (a, w) = (writer(db, 4).await, work(db, 4).await);
    a.assoc(Writer::works).push(&w, db).await.unwrap();
    a.assoc(Writer::works).push(&w, db).await.unwrap();
    json!({"works": works_of(db, 4).await, "rows_of_4": links(db).await.iter().filter(|l| l.0 == 4).count()})
}

/// X03: `delete` removes every join row of the pair (writer 3 holds work 3 twice).
async fn x03(db: &Db) -> Value {
    let (c, w) = (writer(db, 3).await, work(db, 3).await);
    let removed = c.assoc(Writer::works).delete(&w, db).await.unwrap();
    json!({"removed": removed, "works_of_3": works_of(db, 3).await, "work_3_still": Work::find_by(Work::id.eq(Id::<Work>::new(3)), db).await.unwrap().is_some()})
}

/// X04: `collection_singular_ids=` with a repeated id, then replace.
async fn x04(db: &Db) -> Value {
    let a = writer(db, 1).await;
    a.assoc(Writer::works)
        .set_ids(
            [Id::<Work>::new(3), Id::<Work>::new(3), Id::<Work>::new(4)],
            db,
        )
        .await
        .unwrap();
    let ids = (
        works_of(db, 1).await,
        links(db).await.iter().filter(|l| l.0 == 1).count(),
    );
    let (w1, w2) = (work(db, 1).await, work(db, 2).await);
    a.assoc(Writer::works).replace(&[w1, w2], db).await.unwrap();
    json!({"after_ids": ids, "after_replace": works_of(db, 1).await})
}

/// X05: clear, and the join table afterwards.
async fn x05(db: &Db) -> Value {
    let b = writer(db, 2).await;
    let cleared = b.assoc(Writer::works).clear(db).await.unwrap();
    json!({"cleared": cleared, "works_of_2": works_of(db, 2).await, "links": links(db).await})
}

/// X06: push onto the scoped association: the unpublished work is linked, the scope hides it.
async fn x06(db: &Db) -> Value {
    let (d, w2) = (writer(db, 4).await, work(db, 2).await);
    d.assoc(Writer::published_works)
        .push(&w2, db)
        .await
        .unwrap();
    let scoped = d
        .related(Writer::published_works)
        .order(Work::id)
        .select(Work::title)
        .all(db)
        .await
        .unwrap();
    json!({"scoped": scoped, "all": works_of(db, 4).await})
}

/// X07: create through the association adds the join row.
async fn x07(db: &Db) -> Value {
    let (c, made) = {
        let c = writer(db, 3).await;
        let made = c
            .assoc(Writer::works)
            .create(
                Work::new()
                    .set(Work::title, "W5")
                    .set(Work::published, true),
                db,
            )
            .await
            .unwrap();
        (c, made)
    };
    let found = c
        .related(Writer::works)
        .filter(Work::title.eq("W5"))
        .count(db)
        .await
        .unwrap();
    json!({"title": made.title, "found": found, "works_of_3": works_of(db, 3).await})
}

/// X08: destroying a writer or a work takes their join rows.
async fn x08(db: &Db) -> Value {
    let before = links(db).await.len();
    writer(db, 4).await.destroy(db).await.unwrap();
    let after_writer = links(db).await.len();
    work(db, 1).await.destroy(db).await.unwrap();
    json!({"before": before, "after_writer": after_writer, "after_work": links(db).await})
}

/// X09: joins and grouping over the named table.
async fn x09(db: &Db) -> Value {
    let with_published = Writer::query()
        .joins(Writer::published_works)
        .count(db)
        .await
        .unwrap();
    let with_any = Writer::query()
        .joins(Writer::works)
        .count(db)
        .await
        .unwrap();
    let writers_with_works = Writer::query()
        .joins(Writer::works)
        .distinct()
        .count(db)
        .await
        .unwrap();
    json!({"join_published": with_published, "join_any": with_any, "distinct_writers": writers_with_works})
}
