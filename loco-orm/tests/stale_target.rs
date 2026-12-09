//! `belongs_to_associations_test.rb` `test_reassigning_the_parent_id_updates_the_object`,
//! `test_polymorphic_reassignment_of_associated_id_updates_the_object` and
//! `..._of_associated_type_...`: after the foreign key (and, for a polymorphic one, the type) is
//! reassigned, the association reads the new target. A loaded wrapper is a snapshot, so the typed
//! reading is: the snapshot keeps the old target, and a read after the reassignment gives the new one.
#![allow(dead_code, clippy::unwrap_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[path = "w4_support/common.rs"]
mod common;

#[model(table = "st_firms")]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

#[model(table = "st_members")]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table = "st_clients")]
#[belongs_to(firm: Firm, foreign_key = client_of)]
pub struct Client {
    pub id: Id<Client>,
    pub client_of: Id<Firm>,
}

#[model(table = "st_sponsors")]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    #[morph_to(Member, Firm)]
    pub sponsorable: Sponsorable,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Postgres => vec![
            "CREATE TABLE st_firms (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE st_members (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE st_clients (id bigserial PRIMARY KEY, client_of bigint NOT NULL)",
            "CREATE TABLE st_sponsors (id bigserial PRIMARY KEY, sponsorable_type text NOT NULL, sponsorable_id bigint NOT NULL)",
        ],
        _ => vec![
            "CREATE TABLE st_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE st_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE st_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, client_of INTEGER NOT NULL)",
            "CREATE TABLE st_sponsors (id INTEGER PRIMARY KEY AUTOINCREMENT, sponsorable_type TEXT NOT NULL, sponsorable_id INTEGER NOT NULL)",
        ],
    }
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

#[tokio::test]
async fn reassigning_the_parent_id_updates_the_object() {
    for db in dbs("st_parent").await {
        let first = Firm::new().name("first").create(&db).await.unwrap();
        let another = Firm::new().name("another").create(&db).await.unwrap();
        let client = Client::new().client_of(first.id).create(&db).await.unwrap();

        let loaded = Client::query()
            .with(Client::firm)
            .first(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.firm().name, "first");

        let moved = client.change().client_of(another.id).update(&db).await.unwrap();
        // The snapshot is what was loaded; it does not pretend to follow the key.
        assert_eq!(loaded.firm().name, "first");
        // A read after the reassignment is the new parent, from the record and from a fresh load.
        let read = moved.related(Client::firm).first(&db).await.unwrap().unwrap();
        assert_eq!(read.name, "another");
        let reloaded = Client::query()
            .with(Client::firm)
            .first(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reloaded.firm().name, "another");
    }
}

#[tokio::test]
async fn polymorphic_reassignment_of_id_and_type_updates_the_object() {
    for db in dbs("st_morph").await {
        let groucho = Member::new().name("groucho").create(&db).await.unwrap();
        let other = Member::new().name("some other guy").create(&db).await.unwrap();
        let firm = Firm::new().name("first").create(&db).await.unwrap();
        let sponsor = Sponsor::new()
            .sponsorable(Sponsorable::from(groucho.id))
            .create(&db)
            .await
            .unwrap();
        let load = || Sponsor::query().with(Sponsor::sponsorable).first(&db);

        let before = load().await.unwrap().unwrap();
        let shown = format!("{:?}", before.sponsorable());
        assert!(shown.contains("groucho"), "{shown}");

        // `sponsor.sponsorable_id = some_other_guy.id`
        let sponsor = sponsor
            .change()
            .sponsorable(Sponsorable::from(other.id))
            .update(&db)
            .await
            .unwrap();
        let shown = format!("{:?}", load().await.unwrap().unwrap().sponsorable());
        assert!(shown.contains("some other guy"), "{shown}");
        assert!(format!("{:?}", before.sponsorable()).contains("groucho"));

        // `sponsor.sponsorable_type = "Firm"`
        sponsor
            .change()
            .sponsorable(Sponsorable::from(firm.id))
            .update(&db)
            .await
            .unwrap();
        let shown = format!("{:?}", load().await.unwrap().unwrap().sponsorable());
        assert!(shown.contains("first") && !shown.contains("some other guy"), "{shown}");
    }
}
