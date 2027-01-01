//! `prepare`: how it finds out whether the database is new.
use loco_orm::migrate::prelude::*;
use loco_orm::Dialect;

use super::common::{dbs, F};
use super::support::statements;

/// SQLite has no lock for a whole run: what `prepare` reads of the ledger and of the tables is read in one
/// transaction. PostgreSQL holds its lock and needs none.
#[tokio::test]
async fn a_new_database_is_looked_at_in_one_transaction() {
    for db in dbs("own_mg_found").await {
        let one = Migrations::new().add(1, "one", F(|s| s.execute_with_down("SELECT 1", "")));
        let sent = statements(&db);
        let done = Migrator::new(&db, one).prepare(None, &[]).await.unwrap();
        assert_eq!(done.applied.len(), 1);
        let sent = sent.all();
        // What is read before the ledger is created: whether it is there, and the tables.
        let created = sent
            .iter()
            .position(|s| s.starts_with("CREATE TABLE") && s.contains("schema_migrations"));
        let before = &sent[..created.unwrap()];
        let begin = before.iter().position(|s| *s == "BEGIN");
        let end = before.iter().position(|s| *s == "ROLLBACK");
        if db.dialect() == Dialect::Sqlite {
            let (begin, end) = (begin.unwrap(), end.unwrap());
            assert_eq!(end - begin, 3, "{sent:?}");
            assert!(sent[begin + 1].contains("type = 'table'"), "{sent:?}");
            assert!(sent[begin + 2].contains("'view'"), "{sent:?}");
        } else {
            assert_eq!((begin, end), (None, None), "{sent:?}");
        }
        db.close().await;
    }
}
