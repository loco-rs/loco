//! A write that runs in a savepoint of its own keeps the guards of the executor it was given.
use loco_orm::prelude::*;
use loco_orm::{Db, Op, Primary, TxOptions};

use super::{dbs, run, statements};

#[model(table_name = "own_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

/// Its hook writes a note, whatever becomes of it.
#[model(table_name = "own_members", callbacks)]
#[belongs_to(club: Club, touch)]
pub struct Member {
    pub id: Id<Member>,
    pub club_id: Id<Club>,
    pub name: String,
}

#[model(table_name = "own_clubs")]
#[has_many(members: Member, dependent = delete)]
pub struct Club {
    pub id: Id<Club>,
    pub updated_at: Timestamp,
}

impl Callbacks for Member {
    async fn before_save_in<E: Primary>(_: &mut Draft<'_, Self>, _: Op, db: &E) -> Result<()> {
        match Note::new().set(Note::body, "hook").create().on(db).await {
            Ok(_) | Err(Error::Suppressed { .. }) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

async fn tables(db: &Db) {
    let (key, at) = if db.dialect() == loco_orm::Dialect::Postgres {
        ("bigserial PRIMARY KEY", "timestamptz")
    } else {
        ("INTEGER PRIMARY KEY", "text")
    };
    for sql in [
        format!("CREATE TABLE own_notes (id {key}, body text NOT NULL)"),
        format!("CREATE TABLE own_clubs (id {key}, updated_at {at} NOT NULL)"),
        format!("CREATE TABLE own_members (id {key}, club_id bigint NOT NULL, name text NOT NULL)"),
    ] {
        run(db, &sql).await;
    }
}

#[tokio::test]
async fn a_write_in_its_own_savepoint_keeps_its_guards() {
    for db in dbs("own_guarded").await {
        tables(&db).await;
        let club = Club::new().create().on(&db).await.unwrap();
        let new = || {
            Member::new()
                .set(Member::club_id, club.id)
                .set(Member::name, "Ada")
        };
        let member = new().create().on(&db).await.unwrap();
        let notes =
            async |tx: &loco_orm::Transaction<'_>| Note::query().count().on(tx).await.unwrap();

        let tx = db
            .begin_with(TxOptions::new().joinable(false))
            .await
            .unwrap();
        let quiet = tx.suppress::<Note>();
        new().create().on(&quiet).await.unwrap();
        let created = notes(&tx).await - 1;
        let renamed = member.change().set(Member::name, "Bo");
        let member = renamed.update().on(&quiet).await.unwrap();
        let updated = notes(&tx).await - 1 - created;

        // The club's stamp of the two writes goes out with this commit.
        tx.commit().await.unwrap();

        let log = statements(&db);
        let tx = db
            .begin_with(TxOptions::new().joinable(false))
            .await
            .unwrap();
        let still = tx.no_touching::<Club>();
        let renamed = member.change().set(Member::name, "Cy");
        renamed.update().on(&still).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(log.count("UPDATE \"own_members\""), 1);
        let touched = log.count("UPDATE \"own_clubs\"");

        let tx = db.begin().await.unwrap();
        let refused = club.clone().destroy().on(&tx.preventing_writes()).await;
        let refused = matches!(refused, Err(Error::ReadOnly { .. }));
        let left = Member::query().count().on(&tx).await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(
            (created, updated, touched, refused, left),
            (0, 0, 0, true, 2)
        );
    }
}
