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
        let ledger = sent
            .iter()
            .position(|s| s.starts_with("SELECT version, name"));
        let at = ledger.unwrap();
        // The ledger, the tables, and what is sent around the two.
        let around = [&sent[at - 1], &sent[at + 2]];
        let one = around == ["BEGIN", "ROLLBACK"];
        assert_eq!(one, db.dialect() == Dialect::Sqlite, "{sent:?}");
        let any = around.iter().any(|s| *s == "BEGIN" || *s == "ROLLBACK");
        assert_eq!(any, one, "{sent:?}");
        db.close().await;
    }
}
