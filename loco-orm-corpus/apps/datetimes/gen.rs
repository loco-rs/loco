//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1): the table starts empty.

#[path = "../seedvary.rs"]
mod seedvary;

pub async fn seed(_url: &str) -> Result<(), sqlx::Error> {
    seed_base(_url).await?;
    seedvary::vary_synth(_url).await
}

async fn seed_base(_url: &str) -> Result<(), sqlx::Error> {
    Ok(())
}
