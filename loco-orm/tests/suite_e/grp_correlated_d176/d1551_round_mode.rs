//! D1551: `round_mode` matches `rust_decimal`'s strategies on SQLite (always) and PostgreSQL
//! (when `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::round_mode;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::RoundMode;
use rust_decimal::RoundingStrategy as S;

#[model(table_name = "d1551_amounts")]
pub struct Amt {
    pub id: Id<Amt>,
    pub v: Decimal,
}

// The last five are not exact in binary: 19.99 * 100 is 1998.9999999999998 as a double, and
// 2.675 * 100 is 267.49999999999997, which SQLite must still floor to 1999 and see as a tie.
const VALUES: [&str; 19] = [
    "0", "0.5", "1.5", "2.5", "3.5", "-0.5", "-1.5", "-2.5", "0.125", "0.375", "-0.125", "2.25",
    "0.3", "-7.6", "19.99", "-19.99", "2.675", "-2.675", "12.345",
];

#[allow(
    clippy::cast_sign_loss,
    reason = "the test values are small and in range"
)]
async fn check(db: &Db) -> Result<()> {
    for v in VALUES {
        Amt::new()
            .set(Amt::v, v.parse::<Decimal>().unwrap())
            .create()
            .on(db)
            .await?;
    }
    let modes = [
        (RoundMode::HalfDown, S::MidpointTowardZero),
        (RoundMode::HalfEven, S::MidpointNearestEven),
        (RoundMode::TowardZero, S::ToZero),
        (RoundMode::Floor, S::ToNegativeInfinity),
        (RoundMode::Ceiling, S::ToPositiveInfinity),
    ];
    for digits in [0_i32, 2] {
        for (mode, strat) in modes {
            let rows: Vec<(Decimal, Decimal)> = Amt::query()
                .select((Amt::v, round_mode(Amt::v, digits, mode)))
                .order(Amt::id)
                .all()
                .on(db)
                .await?;
            assert_eq!(rows.len(), VALUES.len());
            for (v, got) in rows {
                let want = v.round_dp_with_strategy(digits as u32, strat);
                assert_eq!(
                    got.normalize(),
                    want.normalize(),
                    "{mode:?} {digits} of {v}"
                );
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_matches_rust_decimal() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE d1551_amounts (id INTEGER PRIMARY KEY AUTOINCREMENT, v NUMERIC NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    check(&db).await
}

#[tokio::test]
async fn postgres_matches_rust_decimal() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1551_amounts")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE d1551_amounts (id BIGSERIAL PRIMARY KEY, v NUMERIC(18,4) NOT NULL)")
        .run()
        .on(&db)
        .await?;
    let r = check(&db).await;
    raw::execute("DROP TABLE d1551_amounts")
        .run()
        .on(&db)
        .await?;
    r
}
