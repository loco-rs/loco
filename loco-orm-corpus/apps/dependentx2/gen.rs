//! Deterministic hand-written seed: empty tables (the steps build their own people). NOW is 2026-03-01 12:00:00Z.

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(_url: &str) -> Result<(), sqlx::Error> {
    Ok(())
}
