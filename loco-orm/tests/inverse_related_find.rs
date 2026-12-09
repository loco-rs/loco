//! `human.interests.find(id)` sets the inverse on the child (inverse_associations_test 611 and
//! 619, D1104): `related(..).with_owner(Interest::human, &human)` hands each row the record it
//! was read through, so `child.human()` answers with no statement of its own, and the read
//! does not load the whole `interests` collection. SQLite always, Postgres with `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, StatementEvent};

#[path = "w4_support/common.rs"]
mod common;

#[model(table = "irf_humans")]
#[has_many(interests: Interest, inverse_of = human)]
pub struct Human {
    pub id: Id<Human>,
    pub name: String,
}

#[model(table = "irf_interests")]
#[belongs_to(human: Human, inverse_of = interests)]
pub struct Interest {
    pub id: Id<Interest>,
    pub human_id: Id<Human>,
    pub topic: String,
}

async fn schema(db: &Db) -> Result<()> {
    let pk = if db.dialect() == loco_orm::Dialect::Postgres {
        "bigserial PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    let big = if db.dialect() == loco_orm::Dialect::Postgres {
        "bigint"
    } else {
        "INTEGER"
    };
    for ddl in [
        format!("CREATE TABLE irf_humans (id {pk}, name text NOT NULL)"),
        format!(
            "CREATE TABLE irf_interests (id {pk}, human_id {big} NOT NULL REFERENCES irf_humans(id), \
             topic text NOT NULL)"
        ),
    ] {
        raw::execute(&ddl).run(db).await?;
    }
    Ok(())
}

/// The statements `f` sends.
async fn counted<F, T>(db: &Db, f: F) -> Result<(T, Vec<String>)>
where
    F: AsyncFnOnce() -> Result<T>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |event: &StatementEvent<'_>| {
        if !event.is_transaction_control() {
            sink.lock().unwrap().push(event.sql().to_string());
        }
    });
    let value = f().await?;
    let sent = std::mem::take(&mut *seen.lock().unwrap());
    Ok((value, sent))
}

async fn check(db: &Db) -> Result<()> {
    schema(db).await?;
    let human = Human::new().name("Ada").create(db).await?;
    let mut ids = Vec::new();
    for topic in ["a", "b"] {
        ids.push(
            Interest::new()
                .human_id(human.id)
                .topic(topic)
                .create(db)
                .await?
                .id,
        );
    }

    // test_find_on_child_instance_with_id_should_set_inverse_instances: one statement, and the
    // child answers `human` from memory.
    let (child, sent) = counted(db, async || {
        human
            .related(Human::interests)
            .with_owner(Interest::human, &human)
            .find(ids[0], db)
            .await
    })
    .await?;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(child.human().name, "Ada");
    assert_eq!(child.topic, "a");

    // test_find_on_child_instances_with_ids_should_set_inverse_instances.
    let (children, sent) = counted(db, async || {
        human
            .related(Human::interests)
            .with_owner(Interest::human, &human)
            .find_many(ids.clone(), db)
            .await
    })
    .await?;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(children.len(), 2);
    for child in &children {
        assert_eq!(child.human().id, human.id);
    }

    // test_find_on_child_instance_with_id_should_not_load_all_child_records: `find` reads the
    // one row; a plain related read has no slot to answer from.
    let plain = human.related(Human::interests).find(ids[1], db).await?;
    assert_eq!(plain.topic, "b");
    Ok(())
}

#[tokio::test]
async fn find_through_related_sets_the_inverse() -> Result<()> {
    for db in common::dbs("irf_find").await {
        check(&db).await?;
    }
    Ok(())
}
