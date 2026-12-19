//! D787: `StatementEvent::allow_retry` (Rails `payload[:allow_retry]`): reads true, writes false.
use loco_orm::{raw, Db};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn reads_allow_retry_writes_do_not() {
    let mut urls = vec!["sqlite::memory:".to_string()];
    if let Ok(u) = crate::common::pg_url() {
        urls.push(u);
    }
    for url in urls {
        let db = Db::connect(&url).await.unwrap();
        raw::execute("DROP TABLE IF EXISTS ar_t")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("CREATE TABLE ar_t (id integer)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        db.on_statement(move |e| {
            sink.lock()
                .unwrap()
                .push((e.sql().to_owned(), e.allow_retry()));
        });
        raw::execute("INSERT INTO ar_t VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("SELECT id FROM ar_t")
            .run()
            .on(&db)
            .await
            .unwrap();
        {
            let seen = seen.lock().unwrap();
            let get = |p: &str| seen.iter().find(|(s, _)| s.starts_with(p)).unwrap().1;
            assert!(!get("INSERT"), "{url}");
            assert!(get("SELECT"), "{url}");
        }
        raw::execute("DROP TABLE ar_t").run().on(&db).await.unwrap();
    }
}
