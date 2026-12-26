//! A batch walk over a custom cursor (`cursor((dept_id, id))`) reads each batch with
//! one statement, as Rails does: the next cursor value comes from the loaded rows, not from a second
//! `LIMIT 1 OFFSET n` read. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "xa_people")]
pub struct Person {
    pub id: Id<Person>,
    pub team: i32,
    pub name: String,
}

#[tokio::test]
async fn a_custom_cursor_reads_one_statement_per_batch() {
    for db in common::dbs("xa_cursor_stmts").await {
        raw::execute("DROP TABLE IF EXISTS xa_people")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_people ({id}, team integer NOT NULL, name varchar(10) NOT NULL)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        for (team, name) in [
            (2, "a"),
            (1, "b"),
            (2, "c"),
            (1, "d"),
            (3, "e"),
            (3, "f"),
            (1, "g"),
        ] {
            Person::new()
                .set(Person::team, team)
                .set(Person::name, name)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let seen = Arc::new(Mutex::new(0_u32));
        let sink = Arc::clone(&seen);
        db.on_statement(move |_| *sink.lock().unwrap() += 1);
        let batches = Mutex::new(Vec::<Vec<String>>::new());
        Person::query()
            .batch_size(3)
            .in_batches()
            .cursor((Person::team, Person::id))
            .load(true)
            .each(async |b| {
                let rows = b.all().on(&db).await?;
                let names = rows.into_iter().map(|p| p.name).collect();
                batches.lock().unwrap().push(names);
                Ok(())
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            batches.into_inner().unwrap(),
            vec![vec!["b", "d", "g"], vec!["a", "c", "e"], vec!["f"]]
        );
        // Three batches, three reads: the walk stops after the short batch.
        assert_eq!(*seen.lock().unwrap(), 3);
    }
}
