//! `collection.clear` of a `has_many` is one statement, whose affected rows it answers.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

use crate::common;

#[model(table_name = "cs_boxes")]
#[has_many(parts: Part, foreign_key = box_id)]
#[has_many(red: Part, foreign_key = box_id, dependent = delete_all, scope = |q| q.filter(Part::red.eq(true)))]
pub struct Hamper {
    pub id: Id<Hamper>,
}

#[model(table_name = "cs_parts")]
pub struct Part {
    pub id: Id<Part>,
    pub box_id: Option<Id<Hamper>>,
    #[column(default)]
    pub red: bool,
}

#[tokio::test]
async fn clear_sends_one_statement_and_answers_its_rows() {
    let mut dbs = vec![Db::connect("sqlite::memory:").await.unwrap()];
    dbs.extend(common::pg("cs_clear").await);
    for db in &dbs {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for table in [
            format!("CREATE TABLE cs_boxes ({id})"),
            format!(
                "CREATE TABLE cs_parts ({id}, box_id BIGINT, red BOOLEAN NOT NULL DEFAULT FALSE)"
            ),
        ] {
            raw::execute(&table).run().on(db).await.unwrap();
        }
        let holder = Hamper::new().create().on(db).await.unwrap();
        for red in [true, true, false] {
            holder
                .assoc(Hamper::parts)
                .create(Part::new().set(Part::red, red))
                .on(db)
                .await
                .unwrap();
        }
        let stray = Part::new().create().on(db).await.unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&log);
        db.on_statement(move |event| seen.lock().unwrap().push(event.sql().to_owned()));
        let sent = || std::mem::take(&mut *log.lock().unwrap());

        assert_eq!(holder.assoc(Hamper::red).clear().on(db).await.unwrap(), 2);
        let sql = sent();
        assert!(sql.len() == 1 && sql[0].starts_with("DELETE"), "{sql:?}");

        assert_eq!(holder.assoc(Hamper::parts).clear().on(db).await.unwrap(), 1);
        let sql = sent();
        assert!(sql.len() == 1 && sql[0].starts_with("UPDATE"), "{sql:?}");

        assert_eq!(holder.assoc(Hamper::parts).clear().on(db).await.unwrap(), 0);
        assert_eq!(Part::count().on(db).await.unwrap(), 2);
        assert_eq!(Part::find(stray.id).on(db).await.unwrap().box_id, None);
    }
}
