//! Deterministic hand-written seed: empty tables (the steps build their own people). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(_url: &str) -> Result<(), sqlx::Error> {
    seed_base(_url).await?;
    seedvary::vary_synth(_url).await
}

async fn seed_base(_url: &str) -> Result<(), sqlx::Error> {
    Ok(())
}
