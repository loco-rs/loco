//! Validations seed over raw sqlx: two orgs, one team with a player, three users.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "acme"), (2, "globex")] {
        sqlx::query("INSERT INTO orgs (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO teams (id, name) VALUES (1,'red')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO teams (id, name) VALUES (2,'blue')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO players (id, team_id, name) VALUES (1,1,'zed')")
        .execute(&mut *tx)
        .await?;
    // (id, email, org_id, handle, nick, code, slug, age, kind, role, status)
    for (id, email, org, handle, nick, code, slug, age, kind, role, status) in [
        (
            1i64,
            "ann@example.com",
            1i64,
            "ann",
            "Annie",
            Some("A1"),
            Some("alpha"),
            Some(30i64),
            "admin",
            "member",
            "active",
        ),
        (
            2,
            "bob@example.com",
            1,
            "bobby",
            "Bob",
            None,
            Some("beta"),
            None,
            "user",
            "member",
            "active",
        ),
        (
            3,
            "cy@example.com",
            2,
            "cyrus",
            "Cy",
            None,
            Some("alpha"),
            Some(40),
            "guest",
            "member",
            "archived",
        ),
    ] {
        sqlx::query("INSERT INTO users (id, email, org_id, handle, nick, code, slug, age, kind, role, status) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(email).bind(org).bind(handle).bind(nick).bind(code).bind(slug).bind(age).bind(kind).bind(role).bind(status)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
