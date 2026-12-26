//! Migrations seed: nothing. The steps create every table themselves.

#[path = "../seedvary.rs"]
mod seedvary;

pub async fn seed(_url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(_url, _scale, _seed).await?;
    seedvary::vary_synth(_url).await
}

async fn seed_base(_url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    Ok(())
}
