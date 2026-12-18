//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.
//! Amounts are written as decimal text so each side reads exactly what the spec lists.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const SELLERS: &[(&str, &str)] = &[
    ("acme", "0.0275"),
    ("globex", "0.0500"),
    ("initech", "0.0125"),
];

// (seller_id, title, price, weight, tax_rate, stock)
const LISTINGS: &[(i64, &str, &str, &str, &str, i32)] = &[
    (1, "widget", "10.10", "0.250", "0.0825", 5),
    (1, "gadget", "19.99", "1.500", "0.0825", 3),
    (1, "gizmo", "0.99", "0.050", "0.0000", 100),
    (2, "doohickey", "249.50", "12.750", "0.1000", 2),
    (2, "thingamajig", "20.00", "1.500", "0.1000", 7),
    (2, "whatsit", "0.01", "0.001", "0.1000", 1000),
    (3, "contraption", "1234.56", "2.000", "0.0625", 1),
    (3, "sprocket", "5.55", "0.333", "0.0625", 40),
    (3, "cog", "0.10", "0.020", "0.0625", 500),
];

// (listing_id, qty, unit_price, discount, total, placed_on); total = qty * unit * (1 - discount), cents half away
const ORDERS: &[(i64, i32, &str, &str, &str, &str)] = &[
    (1, 3, "10.10", "0.0500", "28.79", "2026-02-26"),
    (2, 2, "19.99", "0.1000", "35.98", "2026-02-26"),
    (3, 10, "0.99", "0.0000", "9.90", "2026-02-27"),
    (4, 1, "249.50", "0.0250", "243.26", "2026-02-27"),
    (7, 1, "1234.56", "0.0000", "1234.56", "2026-02-27"),
    (8, 7, "5.55", "0.1250", "33.99", "2026-02-28"),
    (5, 5, "20.00", "0.0000", "100.00", "2026-02-28"),
    (9, 3, "0.10", "0.0000", "0.30", "2026-02-28"),
];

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
    for (name, fee) in SELLERS {
        sqlx::query("INSERT INTO sellers (name, fee_rate) VALUES (?,?)")
            .bind(name)
            .bind(fee)
            .execute(&mut *tx)
            .await?;
    }
    for (s, title, price, weight, tax, stock) in LISTINGS {
        sqlx::query("INSERT INTO listings (seller_id, title, price, weight, tax_rate, stock) VALUES (?,?,?,?,?,?)")
            .bind(s).bind(title).bind(price).bind(weight).bind(tax).bind(stock)
            .execute(&mut *tx).await?;
    }
    for (l, q, u, d, t, on) in ORDERS {
        sqlx::query("INSERT INTO orders (listing_id, qty, unit_price, discount, total, placed_on) VALUES (?,?,?,?,?,?)")
            .bind(l).bind(q).bind(u).bind(d).bind(t).bind(on)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
