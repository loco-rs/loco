//! `migration_test.rb` advisory-lock-id rows (D3613, PostgreSQL): the migrator's lock id is Rails'
//! `Zlib.crc32(current_database) * MIGRATOR_SALT`, so Rails and Loco migrators exclude one another,
//! and it is a lock PostgreSQL accepts.
use loco_orm::migrate::{advisory_lock_id, Migrations, Migrator, MIGRATOR_SALT};
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__test_migrator_generates_valid_lock_id() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let lock_id = Migrator::new(m.db(), Migrations::new())
        .advisory_lock_id()
        .await
        .unwrap();
    let conn = m.db().acquire().await.unwrap();
    let got: Vec<(bool,)> = raw::query(&format!("SELECT pg_try_advisory_lock({lock_id})"))
        .all(&conn)
        .await
        .unwrap();
    check_passes("L1038", got.first().is_some_and(|(b,)| *b));
    let released: Vec<(bool,)> = raw::query(&format!("SELECT pg_advisory_unlock({lock_id})"))
        .all(&conn)
        .await
        .unwrap();
    check_passes("L1040", released.first().is_some_and(|(b,)| *b));
}

#[tokio::test]
async fn migration__test_generate_migrator_advisory_lock_id() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let lock_id = Migrator::new(m.db(), Migrations::new())
        .advisory_lock_id()
        .await
        .unwrap();
    let names: Vec<(String,)> = raw::query("SELECT current_database()")
        .all(m.db())
        .await
        .unwrap();
    let current_database = &names[0].0;
    // `Zlib.crc32(current_database) * MIGRATOR_SALT`, from the zlib CRC of the name.
    let expected = i64::from(crc32_ieee(current_database.as_bytes())) * MIGRATOR_SALT;
    check_passes(
        "L1056",
        lock_id == expected && lock_id == advisory_lock_id(current_database),
    );
    // `lock_id.bit_length <= 63`: a positive `i64`.
    check_passes("L1057", lock_id >= 0);
}

/// zlib's CRC-32, written out here so the check does not reuse the library's own.
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
