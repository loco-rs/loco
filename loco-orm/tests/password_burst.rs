//! Many callers create users at once. It is a binary of its own: the places in the hashing queue
//! belong to the process, and other tests would take some.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::prelude::*;

#[model(table_name = "password_burst_players")]
#[has_secure_password(algorithm = argon2id, cost = 4)]
pub struct Player {
    pub id: Id<Player>,
    #[validate(uniqueness)]
    pub email: String,
}

fn new(email: &str) -> loco_orm::write::Build<Player> {
    Player::new()
        .set(Player::email, email)
        .set(Player::password, "one")
}

/// SQLite in a file, so that its pool has more than one connection; PostgreSQL when `ORM_PG_URL`
/// is set. Both with the pool's defaults.
async fn databases() -> Vec<Db> {
    let file = std::env::temp_dir().join(format!("password_burst_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let sqlite = format!("sqlite://{}?mode=rwc", file.display());
    let mut out = Vec::new();
    for (url, key) in [
        (Some(sqlite), "integer primary key"),
        (common::pg_url().ok(), "bigserial primary key"),
    ] {
        let Some(url) = url else { continue };
        let db = Db::connect(&url).await.unwrap();
        for sql in [
            "drop table if exists password_burst_players".to_owned(),
            format!(
                "create table password_burst_players (id {key}, email text not null unique, \
                 password_digest text not null)"
            ),
        ] {
            loco_orm::raw::execute(&sql).run().on(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

/// 64 callers for the same new user: one row, or the uniqueness error of the rule.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sixty_four_callers_at_once() {
    for db in databases().await {
        for round in 0..3 {
            let email = format!("{round}@x.io");
            let start = std::sync::Arc::new(tokio::sync::Barrier::new(64));
            let callers: Vec<_> = (0..64)
                .map(|_| {
                    let (db, email, start) = (db.clone(), email.clone(), start.clone());
                    tokio::spawn(async move {
                        start.wait().await;
                        Player::query()
                            .find_or_create_by(Player::email.eq(&email), new(&email))
                            .on(&db)
                            .await
                    })
                })
                .collect();
            for caller in callers {
                match caller.await.unwrap() {
                    Ok((row, _)) => assert_eq!(row.email, email),
                    Err(Error::Validation(_)) => {}
                    Err(other) => panic!("{other:?}"),
                }
            }
            let rows = Player::filter(Player::email.eq(&email))
                .count()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(rows, 1);
        }
    }
}
