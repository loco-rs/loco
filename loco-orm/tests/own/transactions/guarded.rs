//! A write that runs in a savepoint of its own keeps the guards of the executor it was given.
use loco_orm::prelude::*;
use loco_orm::{Db, InTransaction, Op, Primary, TxOptions};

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

pub(super) async fn tables(db: &Db) {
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

/// A write of several statements opens its own transaction, and a reading role or a
/// `preventing_writes` guard refuses it there too.
#[tokio::test]
async fn a_write_of_several_statements_is_refused_where_writes_are() {
    use loco_orm::{Base, Registry, Role, Scope, ShardKey};
    for db in dbs("own_refused").await {
        tables(&db).await;
        let club = Club::new().create().on(&db).await.unwrap();
        let new = || {
            Member::new()
                .set(Member::club_id, club.id)
                .set(Member::name, "Ann")
        };
        let member = new().create().on(&db).await.unwrap();
        let notes = Note::query().count().on(&db).await.unwrap();

        let refused = |what: &str, error: Option<Error>| match error {
            Some(Error::ReadOnly { .. }) => {}
            other => panic!("{what}: {other:?}"),
        };
        let base = Base::ROOT;
        let registry = Registry::new().connect(base, ShardKey::DEFAULT, db.clone());
        for scope in [
            Scope::new().preventing_writes(true),
            Scope::new().role_preventing(Role::Writing, true),
        ] {
            let routed = registry.route(base, &scope).unwrap();
            routed
                .scope(async {
                    refused("create", new().create().await.err());
                    let named = member.change().set(Member::name, "Bob");
                    refused("update", named.update().await.err());
                    refused("destroy", member.clone().destroy().await.err());
                    refused("dependents", club.clone().destroy().await.err());
                    refused("touch", club.touch().await.err());
                    let block = loco_orm::transaction(async |_| new().create().await);
                    refused("a block", block.await.err());
                    // Reads go through, in a block too.
                    let read = loco_orm::transaction(async |_| Member::query().count().await);
                    assert_eq!(read.await.unwrap(), 1);
                })
                .await;
        }

        // Nothing was written, and the handle without the guard writes.
        new().create().on(&db.begin().await.unwrap()).await.unwrap();
        assert_eq!(Member::query().count().on(&db).await.unwrap(), 1);
        assert_eq!(Note::query().count().on(&db).await.unwrap(), notes);
        assert_eq!(member.clone().reload().on(&db).await.unwrap().name, "Ann");
        raw::execute("DELETE FROM own_members")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}

/// `no_touching` on clubs and `suppress` on notes hold on `on`; a suppressed write is not sent, so nothing refuses it.
async fn both_hold<E: Primary>(on: &E, what: &str) {
    assert!(on.no_touching_for::<Club>(), "{what}");
    let note = Note::new().set(Note::body, "never").create().on(on).await;
    assert!(
        matches!(note, Err(Error::Suppressed { .. })),
        "{what}: {note:?}"
    );
}

async fn guards_around<E: Primary>(on: &E, what: &str) {
    let quiet = on.no_touching::<Club>();
    let both = quiet.suppress::<Note>();
    both_hold(&both, what).await;
    let reading = both.preventing_writes();
    both_hold(&reading, &format!("{what}, preventing writes")).await;
    let more = both.no_touching::<Member>();
    both_hold(&more, &format!("{what}, no touching of another")).await;
    let more = both.suppress::<Member>();
    both_hold(&more, &format!("{what}, suppress of another")).await;
    let twice = reading.preventing_writes();
    both_hold(&twice, &format!("{what}, preventing writes twice")).await;

    // A guard adds only what it is for.
    let only = on.preventing_writes();
    assert!(!only.no_touching_for::<Club>(), "{what}");
    let note = Note::new().set(Note::body, "never").create().on(&only);
    assert!(matches!(note.await, Err(Error::ReadOnly { .. })), "{what}");
    let only = on.suppress::<Club>();
    assert!(!only.no_touching_for::<Club>(), "{what}");
}

/// A touch that `no_touching` leaves out is no write to refuse; any other is.
async fn touches<E: InTransaction + Primary>(on: &E, club: &Club) {
    club.touch()
        .on(&on.no_touching::<Club>().preventing_writes())
        .await
        .unwrap();
    club.touch()
        .on(&on.no_touching_all().preventing_writes())
        .await
        .unwrap();
    let refused = club.touch().on(&on.preventing_writes()).await;
    assert!(matches!(refused, Err(Error::ReadOnly { .. })));
}

/// A guard over another keeps it, on every kind of handle.
#[tokio::test]
async fn a_guard_over_a_guard_keeps_it() {
    for db in dbs("own_guard_stack").await {
        tables(&db).await;
        let club = Club::new().create().on(&db).await.unwrap();
        let log = statements(&db);
        guards_around(&db, "database").await;
        let tx = db.begin().await.unwrap();
        guards_around(&tx, "transaction").await;
        touches(&tx, &club).await;
        let point = tx.begin_savepoint().await.unwrap();
        guards_around(&point, "savepoint").await;
        touches(&point, &club).await;
        point.release().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            log.count("UPDATE") + log.count("INSERT"),
            0,
            "{:?}",
            log.all()
        );
        db.close().await;
    }
}
