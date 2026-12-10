//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1): the table starts empty.

pub async fn seed(_url: &str) -> Result<(), sqlx::Error> {
    Ok(())
}
