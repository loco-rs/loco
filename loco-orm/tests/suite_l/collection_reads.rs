//! One member of a collection that is not loaded is read with a `LIMIT`, as Rails'
//! `collection.second`, `.last` and `.take(n)` are, and the collection stays unloaded.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::query_assertions::capture_queries;
use loco_orm::{raw, Dialect, Entry};

#[model(table_name = "crd_firms")]
#[has_many(clients: CrdClient, foreign_key = firm_id)]
#[has_many(by_name: CrdClient, foreign_key = firm_id, scope = |q| q.order(CrdClient::name.asc()))]
pub struct CrdFirm {
    pub id: Id<CrdFirm>,
}

#[model(table_name = "crd_clients")]
#[belongs_to(firm: CrdFirm)]
pub struct CrdClient {
    pub id: Id<CrdClient>,
    pub firm_id: Id<CrdFirm>,
    pub name: String,
}

fn name(entry: Option<Entry<CrdClient>>) -> Option<String> {
    entry.map(|entry| entry.stored().unwrap().name.clone())
}

#[tokio::test]
async fn an_unloaded_collection_reads_only_what_is_asked() {
    let mut all = vec![sqlite().await];
    all.extend(pg("crd").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigint PRIMARY KEY"
        };
        for statement in [
            "CREATE TABLE crd_firms (id PK)",
            "CREATE TABLE crd_clients (id PK, firm_id bigint NOT NULL, name text NOT NULL)",
            "INSERT INTO crd_firms VALUES (1)",
            "INSERT INTO crd_clients VALUES (1, 1, 'd'), (2, 1, 'c'), (3, 1, 'b'), (4, 1, 'a')",
        ] {
            raw::execute(&statement.replace("PK", pk))
                .run()
                .on(db)
                .await
                .unwrap();
        }
        let firm = CrdFirm::find(1).on(db).await.unwrap();

        let mut clients = firm.assoc(CrdFirm::clients).collection();
        let mut by_name = firm.assoc(CrdFirm::by_name).collection();
        let (read, sent) = capture_queries(async {
            [
                name(clients.nth(0).on(db).await.unwrap()),
                name(clients.nth(2).on(db).await.unwrap()),
                name(clients.nth(4).on(db).await.unwrap()),
                name(clients.last_entry().on(db).await.unwrap()),
                name(by_name.nth(1).on(db).await.unwrap()),
                name(by_name.last_entry().on(db).await.unwrap()),
            ]
        })
        .on(db)
        .await;
        let read = read.each_ref().map(Option::as_deref);
        let expected = ["d", "b", "", "a", "b", "d"].map(|n| (!n.is_empty()).then_some(n));
        assert_eq!(read, expected);
        assert_eq!(sent.queries.len(), 6);
        assert!(
            sent.queries.iter().all(|sql| sql.contains("LIMIT")),
            "{sent:?}"
        );
        assert!(!clients.loaded());

        let (taken, sent) = capture_queries(clients.take(2).on(db)).on(db).await;
        assert_eq!(taken.unwrap().len(), 2);
        assert_eq!(sent.queries.len(), 1);
        assert!(sent.queries[0].contains("LIMIT"), "{sent:?}");
        assert!(!sent.queries[0].contains("ORDER BY"), "{sent:?}");

        // A new record in the target loads the collection, once.
        clients.build(CrdClient::new().set(CrdClient::name, "new"));
        let (last, sent) = capture_queries(async {
            let second = name(clients.nth(1).on(db).await.unwrap());
            assert_eq!(second.as_deref(), Some("c"));
            clients.last_entry().on(db).await.unwrap()
        })
        .on(db)
        .await;
        assert!(last.unwrap().stored().is_none());
        assert_eq!(sent.queries.len(), 1);
        assert!(clients.loaded());
    }
}
