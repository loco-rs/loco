//! `#[has_secure_password(algorithm = argon2id)]`: new digests are argon2id, both kinds of stored
//! digest sign in, and a bcrypt one is replaced when its password matches.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::MessageVerifiers;

#[model(table_name = "xb_argon_users", timestamps)]
#[has_secure_password(algorithm = argon2id, cost = 4)]
pub struct Member {
    pub id: Id<Member>,
    pub email: String,
}

/// The same table through a column that keeps Rails' default.
#[model(table_name = "xb_argon_users", timestamps)]
#[has_secure_password(cost = 4)]
pub struct Plain {
    pub id: Id<Plain>,
    pub email: String,
}

/// `12341234`, as a Loco 1.x app stored it.
const LOCO_1X: &str = "$argon2id$v=19$m=19456,t=2,p=1$ETQBx4rTgNAZhSaeYZKOZg$eYTdH26CRT6nUJtacLDEboP0li6xUwUF/q5nSlQ8uuc";
/// `password`, as Rails stores it (cost 4).
const RAILS: &str = "$2b$04$IfYdFfWEb65Hy0j8V22lUO.rNPxoDWwbQvXCE1Lz7Ordib97iKxAC";

/// The tests share one table, so they take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn databases(table: &str) -> (tokio::sync::MutexGuard<'static, ()>, Vec<Db>) {
    let turn = TURN.lock().await;
    MessageVerifiers::new("secret").unwrap().install();
    let dbs = crate::common::dbs(table).await;
    for db in &dbs {
        let (key, stamp) = if db.dialect() == loco_orm::Dialect::Postgres {
            ("bigserial primary key", "timestamptz")
        } else {
            ("integer primary key", "timestamp")
        };
        run(
            db,
            &format!(
                "create table {table} (id {key}, email text not null, \
                 password_digest text not null, created_at {stamp} not null, \
                 updated_at {stamp} not null)"
            ),
        )
        .await;
    }
    (turn, dbs)
}

async fn run(db: &Db, sql: &str) {
    loco_orm::raw::execute(sql).run().on(db).await.unwrap();
}

/// A user whose row holds `digest`, last changed in 2020.
async fn stored(db: &Db, email: &str, digest: &str) {
    run(
        db,
        &format!(
            "insert into xb_argon_users (email, password_digest, created_at, updated_at) values \
             ('{email}', '{digest}', '2020-01-01 00:00:00', '2020-01-01 00:00:00')"
        ),
    )
    .await;
}

async fn digest_of(db: &Db, email: &str) -> String {
    Member::find_by(Member::email.eq(email))
        .on(db)
        .await
        .unwrap()
        .unwrap()
        .password_digest
}

#[tokio::test]
async fn both_kinds_of_digest_sign_in_and_bcrypt_is_replaced() {
    let (_turn, dbs) = databases("xb_argon_users").await;
    for db in dbs {
        let new = Member::new()
            .set(Member::email, "new@example.com")
            .set(Member::password, "correct horse")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(new
            .password_digest
            .starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(new.authenticate("correct horse") && !new.authenticate("wrong"));

        stored(&db, "loco@example.com", LOCO_1X).await;
        stored(&db, "rails@example.com", RAILS).await;
        let by = |email: &'static str, password: &'static str| {
            Member::authenticate_by(Member::email.eq(email), password).on(&db)
        };

        // A digest that is argon2id already stays.
        let user = by("loco@example.com", "12341234").await.unwrap().unwrap();
        assert_eq!(user.password_digest, LOCO_1X);
        assert_eq!(digest_of(&db, "loco@example.com").await, LOCO_1X);

        // A wrong password replaces nothing.
        assert!(by("rails@example.com", "wrong").await.unwrap().is_none());
        assert_eq!(digest_of(&db, "rails@example.com").await, RAILS);

        let user = by("rails@example.com", "password").await.unwrap().unwrap();
        let replaced = digest_of(&db, "rails@example.com").await;
        assert!(replaced.starts_with("$argon2id$"), "{replaced}");
        assert_eq!(user.password_digest, replaced);
        let row = Member::find(user.id).on(&db).await.unwrap();
        assert_eq!(row.updated_at.to_string()[..4], *"2020");
        let again = by("rails@example.com", "password").await.unwrap().unwrap();
        assert_eq!(again.password_digest, replaced);
    }
}

#[tokio::test]
async fn a_bcrypt_column_accepts_both_kinds_and_replaces_neither() {
    let (_turn, dbs) = databases("xb_argon_users").await;
    for db in dbs {
        for (email, digest, password) in [
            ("loco@example.com", LOCO_1X, "12341234"),
            ("rails@example.com", RAILS, "password"),
        ] {
            stored(&db, email, digest).await;
            let user = Plain::authenticate_by(Plain::email.eq(email), password)
                .on(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(user.password_digest, digest);
            assert_eq!(digest_of(&db, email).await, digest);
        }
    }
}

/// The digest cannot be written: the password was right, so the sign-in still succeeds.
#[tokio::test]
async fn a_digest_that_cannot_be_replaced_does_not_stop_the_sign_in() {
    let (_turn, dbs) = databases("xb_argon_users").await;
    for db in dbs {
        stored(&db, "rails@example.com", RAILS).await;
        if db.dialect() == loco_orm::Dialect::Postgres {
            run(
                &db,
                "alter table xb_argon_users add constraint xb_keeps_bcrypt \
                 check (password_digest not like '$argon2id$%')",
            )
            .await;
        } else {
            run(
                &db,
                "create trigger xb_keeps_bcrypt before update on xb_argon_users \
                 begin select raise(abort, 'read only'); end",
            )
            .await;
        }
        let user = Member::authenticate_by(Member::email.eq("rails@example.com"), "password")
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(user.password_digest, RAILS);
    }
}

#[tokio::test]
async fn argon2id_takes_1024_bytes() {
    let (_turn, dbs) = databases("xb_argon_users").await;
    for db in dbs {
        let with = |password: String| {
            Member::new()
                .set(Member::email, "long@example.com")
                .set(Member::password, password)
                .create()
                .on(&db)
        };
        let error = with("x".repeat(1025)).await.unwrap_err();
        let loco_orm::Error::Validation(errors) = error else {
            panic!("expected a validation error, got {error:?}");
        };
        assert_eq!(errors.full_messages(), ["Password is too long"]);
        let user = with("x".repeat(1024)).await.unwrap();
        assert!(user.authenticate(&"x".repeat(1024)));
        // Every byte counts, not the first 72.
        assert!(!user.authenticate(&format!("{}y", "x".repeat(1023))));
    }
}

#[tokio::test]
async fn a_reset_token_ends_with_an_argon2id_password_too() {
    let (_turn, dbs) = databases("xb_argon_users").await;
    for db in dbs {
        let user = Member::new()
            .set(Member::email, "reset@example.com")
            .set(Member::password, "one")
            .create()
            .on(&db)
            .await
            .unwrap();
        let token = user.password_reset_token().unwrap();
        let found = || Member::find_by_password_reset_token(&token).on(&db);
        assert!(found().await.unwrap().is_some());
        user.change()
            .set(Member::password, "two")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(found().await.unwrap().is_none());
    }
}

/// `é` as one character and as `e` with an accent: two passwords, as in Rails.
#[tokio::test]
async fn a_password_is_compared_byte_for_byte() {
    let (_turn, mut dbs) = databases("xb_argon_users").await;
    let db = dbs.remove(0);
    let user = Member::new()
        .set(Member::email, "e@example.com")
        .set(Member::password, "caf\u{e9}")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(user.authenticate("caf\u{e9}") && !user.authenticate("cafe\u{301}"));
}

/// With the only blocking thread busy, whatever hashes has to wait: the async worker does not do
/// it instead.
#[test]
fn passwords_are_hashed_off_the_async_workers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (_turn, mut dbs) = databases("xb_argon_users").await;
        let db = dbs.remove(0);
        let new = || {
            Member::new()
                .set(Member::email, "worker@example.com")
                .set(Member::password, "one")
        };
        let user = new().create().on(&db).await.unwrap();

        let waits = Duration::from_millis(300);
        let (free, busy) = std::sync::mpsc::channel::<()>();
        let blocker = tokio::task::spawn_blocking(move || busy.recv());

        // A write without a password does not wait.
        let user = user
            .change()
            .set(Member::email, "other@example.com")
            .update()
            .on(&db)
            .await
            .unwrap();
        let struct_create = Member::create(NewMember {
            email: "struct@example.com".into(),
            password: Some("one".into()),
            ..Default::default()
        });
        assert!(tokio::time::timeout(waits, new().create().on(&db))
            .await
            .is_err());
        assert!(tokio::time::timeout(waits, struct_create.on(&db))
            .await
            .is_err());
        let update = user.change().set(Member::password, "two").update();
        assert!(tokio::time::timeout(waits, update.on(&db)).await.is_err());
        let sign_in = Member::authenticate_by(Member::email.eq("other@example.com"), "one");
        assert!(tokio::time::timeout(waits, sign_in.on(&db)).await.is_err());

        free.send(()).unwrap();
        blocker.await.unwrap().unwrap();
        new().create().on(&db).await.unwrap();
    });
}

/// The digest a record shows before it is saved is the one the save stores, also when more is
/// assigned in between; a password assigned later has a digest of its own.
#[tokio::test]
async fn a_digest_read_before_the_save_is_the_one_stored() {
    let (_turn, mut dbs) = databases("xb_argon_users").await;
    let db = dbs.remove(0);
    let new = Member::new().set(Member::password, "one");
    let shown = new.attribute(Member::password_digest).unwrap();
    assert_eq!(new.attribute(Member::password_digest).unwrap(), shown);
    let user = new
        .set(Member::email, "shown@example.com")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(user.password_digest, shown);

    let change = user.change().set(Member::password, "two");
    let second = change.attribute(Member::password_digest).unwrap();
    assert!(second != shown);
    let user = change
        .clone()
        .set(Member::email, "second@example.com")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(user.password_digest, second);
    let user = change
        .set(Member::password, "three")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert!(user.authenticate("three") && !user.authenticate("two"));

    // Going back to the stored digest drops the password with it.
    let kept = user
        .change()
        .set(Member::password, "four")
        .restore(Member::password_digest)
        .set(Member::email, "kept@example.com")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert!(kept.authenticate("three"));
}

mod no_connection_held {
    //! While a password is hashed its write holds no database connection.
    use super::*;
    use loco_orm::Graph;

    #[model(table_name = "xb_held_teams")]
    #[has_many(players: Player, foreign_key = team_id)]
    pub struct Team {
        pub id: Id<Team>,
        pub name: String,
    }

    #[model(table_name = "xb_held_players")]
    #[has_secure_password(algorithm = argon2id, cost = 4)]
    #[belongs_to(team: Team, optional)]
    pub struct Player {
        pub id: Id<Player>,
        #[validate(uniqueness)]
        pub email: String,
        pub team_id: Option<Id<Team>>,
    }

    const WAITS: Duration = Duration::from_millis(150);

    fn player(email: &str) -> loco_orm::write::Build<Player> {
        Player::new()
            .set(Player::email, email)
            .set(Player::password, "one")
    }

    async fn tables(db: &Db) {
        let key = if db.dialect() == loco_orm::Dialect::Postgres {
            "bigserial primary key"
        } else {
            "integer primary key"
        };
        for sql in [
            "drop table if exists xb_held_players".to_owned(),
            "drop table if exists xb_held_teams".to_owned(),
            format!("create table xb_held_teams (id {key}, name text not null)"),
            format!(
                "create table xb_held_players (id {key}, email text not null unique, \
                 password_digest text not null, team_id bigint)"
            ),
        ] {
            run(db, &sql).await;
        }
    }

    async fn every_write(db: &Db) {
        tables(db).await;
        let team = Team::new()
            .set(Team::name, "a")
            .create()
            .on(db)
            .await
            .unwrap();
        let user = player("old@x.io").create().on(db).await.unwrap();

        let (free, busy) = std::sync::mpsc::channel::<()>();
        let blocker = tokio::task::spawn_blocking(move || busy.recv());
        macro_rules! check {
            ($($name:literal: $write:expr),+ $(,)?) => {$({
                let write = $write;
                let mut write = std::pin::pin!(async { write.await.map(|_| ()) });
                let early = tokio::time::timeout(WAITS, &mut write).await;
                assert!(early.is_err(), "{} did not wait to be hashed: {early:?}", $name);
                assert_eq!(db.pool_status().busy(), 0, "{} holds a connection", $name);
            })+};
        }
        check! {
            "create": player("a").create().on(db),
            "update": user.clone().change().set(Player::password, "two").update().on(db),
            "a challenge": user.clone().change()
                .set(Player::email, "b")
                .set(Player::password_challenge, "one")
                .update().on(db),
            "insert_all": Player::insert_all([player("a"), player("b")]).run().on(db),
            "upsert_all": Player::upsert_all([player("a")])
                .on_conflict(Player::email).update_all_columns().run().on(db),
            "find_or_create_by": Player::query()
                .find_or_create_by(Player::email.eq("a"), player("a")).on(db),
            "create_or_find_by": Player::query()
                .create_or_find_by(Player::email.eq("a"), player("a")).on(db),
            "an association": team.related(Team::players).create(player("a")).on(db),
            "a graph": Graph::create(Team::new().set(Team::name, "b"))
                .has_many(Team::players, Graph::create(player("a"))).save().on(db),
            "authenticate_by": Player::authenticate_by(Player::email.eq("old@x.io"), "one").on(db),
            "authenticate_by of nobody": Player::authenticate_by(Player::email.eq("no"), "one").on(db),
        }
        // A row that is found hashes nothing.
        let (found, created) = Player::query()
            .find_or_create_by(Player::email.eq("old@x.io"), player("old@x.io"))
            .on(db)
            .await
            .unwrap();
        assert!(found.id == user.id && !created);
        free.send(()).unwrap();
        blocker.await.unwrap().unwrap();
    }

    #[test]
    fn while_a_password_is_hashed() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            for db in crate::common::dbs("xb_held").await {
                every_write(&db).await;
            }
        });
    }

    /// What `hash_passwords` hashed, the write in the transaction does not hash again.
    #[tokio::test]
    async fn hashed_before_a_transaction() {
        for db in crate::common::dbs("xb_held_before").await {
            tables(&db).await;
            let user = player("a").hash_passwords().await.unwrap();
            let digest = Player::query()
                .build(user.clone())
                .get(Player::password_digest)
                .unwrap();
            let user = db
                .transaction(async |tx| user.create().on(tx).await)
                .await
                .unwrap();
            assert_eq!(user.password_digest, digest);
            let change = user
                .change()
                .set(Player::password, "two")
                .hash_passwords()
                .await
                .unwrap();
            let user = db
                .transaction(async |tx| change.update().on(tx).await)
                .await
                .unwrap();
            assert!(user.authenticate("two") && !user.authenticate("one"));
            // A password set after the hashing is hashed as well.
            let user = user
                .change()
                .set(Player::password, "three")
                .hash_passwords()
                .await
                .unwrap()
                .set(Player::password, "four")
                .update()
                .on(&db)
                .await
                .unwrap();
            assert!(user.authenticate("four") && !user.authenticate("three"));
        }
    }
}
