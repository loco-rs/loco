//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (id, meta) in [
        (1, r#"{"kind":"pro","rank":"9"}"#),
        (2, r#"{"kind":"free","rank":"10"}"#),
        (3, r#"{"kind":null,"rank":"2"}"#),
        (4, r#"{"rank":"1"}"#),
        (5, r#"{"kind":7,"rank":"3"}"#),
        (6, r#"{}"#),
        (7, r#"{"a.b":"dot","kind":"pro","rank":"11"}"#),
        (8, r#"{"kind":{"nested":"pro"},"rank":"4"}"#),
        (9, r#"{"n":1e2,"s":"x"}"#),
        (10, r#"{"dup":"first","dup":"last"}"#),
    ] {
        sqlx::query("INSERT INTO docs (id, meta) VALUES (?, ?)")
            .bind(id)
            .bind(meta)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
