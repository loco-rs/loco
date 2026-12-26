//! `touch` of a record whose parent is about to change.
use super::*;

#[model(table_name = "boxes")]
pub struct Carton {
    pub id: Id<Carton>,
    pub label: String,
    pub updated_at: Timestamp,
}

#[model(table_name = "things")]
#[belongs_to(home: Carton, foreign_key = home_id, touch)]
#[belongs_to(named: Carton, foreign_key = named_id, primary_key = label, touch)]
pub struct Thing {
    pub id: Id<Thing>,
    pub home_id: Option<Id<Carton>>,
    pub named_id: Option<String>,
    #[polymorphic(Carton, touch)]
    pub held: Option<Held>,
    pub updated_at: Timestamp,
}

async fn things(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        let old = "'2020-01-01 00:00:00'";
        for sql in [
            format!("CREATE TABLE boxes (id {key}, label text NOT NULL, updated_at timestamp NOT NULL)"),
            format!("CREATE TABLE things (id {key}, home_id bigint, named_id text, held_type text, held_id bigint, updated_at timestamp NOT NULL)"),
            format!("INSERT INTO boxes (label, updated_at) VALUES ('a', {old}), ('b', {old}), ('c', {old})"),
            format!("INSERT INTO things (home_id, named_id, held_type, held_id, updated_at) VALUES (1, 'a', 'Carton', 1, {old})"),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

/// The labels of the boxes touched since the last call.
async fn touched(db: &Db) -> Vec<String> {
    let since = Timestamp::from_timestamp(1_600_000_000, 0).unwrap();
    let labels = Carton::filter(Carton::updated_at.gt(since))
        .order(Carton::id)
        .pluck(Carton::label)
        .on(db)
        .await
        .unwrap();
    run(db, "UPDATE boxes SET updated_at = '2020-01-01 00:00:00'").await;
    labels
}

/// Rails `record.touch` while `record.changed?`: the parent it is stored under, and the one it is about to have.
#[tokio::test]
async fn touching_a_record_that_moves_touches_both_parents() {
    for db in things("own_qm_moved").await {
        let db = &db;
        let thing = Thing::find(1).on(db).await.unwrap();
        thing.touch().on(db).await.unwrap();
        assert_eq!(touched(db).await, ["a"]);

        let to = |label: &str, id| {
            (
                thing.change().set(Thing::home_id, Some(Id::new(id))),
                thing.change().set(Thing::named_id, Some(label.to_owned())),
                thing
                    .change()
                    .set(Thing::held, Some(Held::Carton(Id::new(id)))),
            )
        };
        let (home, named, held) = to("b", 2);
        for moving in [home, named, held] {
            moving.touch_saved().on(db).await.unwrap();
            assert_eq!(touched(db).await, ["a", "b"]);
        }
        let (home, ..) = to("a", 1);
        home.touch_saved().on(db).await.unwrap();
        assert_eq!(touched(db).await, ["a"]);
        let gone = thing.change().set(Thing::home_id, None);
        gone.touch_saved().on(db).await.unwrap();
        assert_eq!(touched(db).await, ["a"]);
        // What is pending is not stored.
        let stored = Thing::find(1).on(db).await.unwrap();
        assert_eq!(stored.home_id, Some(Id::new(1)));
    }
}
