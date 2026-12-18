//! Validatesx3 seed over raw sqlx (D2805): two teams and three members.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "red"), (2, "blue")] {
        sqlx::query("INSERT INTO teams (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, nick, email, age, role, bio, team) in [
        (
            1i64,
            Some("alice"),
            Some("ally"),
            Some("a@x.io"),
            Some(30i64),
            Some("admin"),
            Some("hi"),
            Some(1i64),
        ),
        (
            2,
            Some("bob"),
            None,
            None,
            None,
            Some("user"),
            None,
            Some(1),
        ),
        (3, None, Some(""), Some(""), Some(5), None, None, None),
    ] {
        sqlx::query("INSERT INTO members (id, name, nick, email, age, role, bio, team_id) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(name).bind(nick).bind(email).bind(age).bind(role).bind(bio).bind(team)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
