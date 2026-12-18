//! Warehouse seed (anchors 1-99, shape rows 100-999, bulk 1000+). SQLite only; the PG tier loads
//! the snapshot (corpus_diff.py). Deterministic: no clock, no random source.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::DateTime;
use sqlx::{Connection, SqliteConnection};

pub const NOW: i64 = 1_772_809_200;

pub fn db_ts(utc: i64) -> String {
    DateTime::from_timestamp(utc, 0)
        .unwrap()
        .format("%Y-%m-%d %H:%M:%S.000000")
        .to_string()
}

pub const WAREHOUSES: &[(i64, &str, &str)] = &[
    (1, "EAST", "East Hub"),
    (2, "WEST", "West Hub"),
    (3, "SOUTH", "South Depot"),
];

/// (id, sku, name, unit cost)
pub const ITEMS: &[(i64, &str, &str, &str)] = &[
    (1, "BIKE", "Bicycle", "0.00"),
    (2, "TRIKE", "Tricycle", "0.00"),
    (3, "WHEEL", "Wheel assembly", "0.00"),
    (4, "FRAME", "Frame assembly", "0.00"),
    (5, "RIM", "Rim", "11.50"),
    (6, "SPOKE", "Spoke", "0.07"),
    (7, "TYRE", "Tyre", "9.25"),
    (8, "TUBES", "Tube set", "31.40"),
    (9, "BOLT", "Bolt", "0.12"),
    (10, "ALLOY", "Alloy sheet", "4.80"),
    (11, "SEAT", "Seat", "14.00"),
    (12, "BELL", "Bell", "2.35"),
];

/// (parent, component, qty per parent). Three levels, and BOLT/ALLOY/SEAT reached by several paths.
pub const BOM: &[(i64, i64, i32)] = &[
    (1, 3, 2),
    (1, 4, 1),
    (1, 11, 1),
    (1, 12, 1),
    (2, 3, 3),
    (2, 4, 1),
    (2, 11, 1),
    (3, 5, 1),
    (3, 6, 32),
    (3, 7, 1),
    (4, 8, 1),
    (4, 9, 4),
    (5, 10, 2),
    (8, 9, 2),
];

pub fn level_qty(wh: i64, item: i64) -> i32 {
    match (wh, item) {
        (1, 11) => 12, // the decrement race
        (1, 7) => 20,  // the reservation race
        (1, 6) => 1000,
        (_, 1) | (_, 2) => 0, // finished goods are built, not stocked
        _ => ((wh * 7 + item * 13) % 40 + 5) as i32,
    }
}

pub async fn seed_with(
    url: &str,
    _seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    seed_with_base(url, _seed, scale, shapes).await?;
    seedvary::vary(url).await
}

async fn seed_with_base(
    url: &str,
    _seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let now = db_ts(NOW);
    let scale = i64::from(scale.max(1));
    let on = |s: &str| shapes.iter().any(|x| x == s);

    for (id, code, name) in WAREHOUSES {
        sqlx::query(
            "INSERT INTO warehouses (id, code, name, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(code)
        .bind(name)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    // an empty warehouse: no levels, no moves (deletable)
    sqlx::query("INSERT INTO warehouses (id, code, name, created_at, updated_at) VALUES (4,'NORTH','North (closed)',?,?)")
        .bind(&now).bind(&now).execute(&mut *tx).await?;

    let mut items: Vec<(i64, String, String, String)> = ITEMS
        .iter()
        .map(|(i, s, n, c)| (*i, s.to_string(), n.to_string(), c.to_string()))
        .collect();
    for k in 0..10 * scale {
        items.push((
            100 + k,
            format!("G{:04}", k),
            format!("Generated {k}"),
            format!("{}.{:02}", 1 + k % 17, (k * 7) % 100),
        ));
    }
    for (id, sku, name, cost) in &items {
        sqlx::query("INSERT INTO items (id, sku, name, unit_cost, active, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(sku).bind(name).bind(cost).bind(*id != 12).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }
    for (p, comp, q) in BOM {
        sqlx::query("INSERT INTO bom_lines (parent_id, component_id, qty_per) VALUES (?,?,?)")
            .bind(p)
            .bind(comp)
            .bind(q)
            .execute(&mut *tx)
            .await?;
    }
    // generated chains of ten items: g0 -> g1 -> ... -> g9, two of each below
    for k in 0..10 * scale {
        if k % 10 != 9 {
            sqlx::query("INSERT INTO bom_lines (parent_id, component_id, qty_per) VALUES (?,?,2)")
                .bind(100 + k)
                .bind(101 + k)
                .execute(&mut *tx)
                .await?;
        }
    }

    let mut lid = 1i64;
    let mut mid = 1i64;
    for (wh, _, _) in WAREHOUSES {
        for (id, _, _, _) in &items {
            let q = if *id >= 100 {
                ((wh * 5 + id) % 30 + 1) as i32
            } else {
                level_qty(*wh, *id)
            };
            sqlx::query("INSERT INTO stock_levels (id, warehouse_id, item_id, on_hand, reserved, lock_version, created_at, updated_at) VALUES (?,?,?,?,0,0,?,?)")
                .bind(lid).bind(wh).bind(id).bind(q).bind(&now).bind(&now).execute(&mut *tx).await?;
            lid += 1;
            if q > 0 {
                sqlx::query("INSERT INTO stock_moves (id, warehouse_id, item_id, delta, kind, reference, created_at) VALUES (?,?,?,?,'receipt','seed',?)")
                    .bind(mid).bind(wh).bind(id).bind(q).bind(&now).execute(&mut *tx).await?;
                mid += 1;
            }
        }
    }
    // reservations (anchors); level.reserved follows the active ones
    type Reservation = (i64, i64, i64, i32, &'static str, Option<&'static str>);
    let res: &[Reservation] = &[
        (1, 1, 7, 4, "active", Some("SO-1")),
        (2, 1, 7, 2, "active", Some("SO-2")),
        (3, 2, 6, 5, "released", None),
        (4, 1, 6, 10, "fulfilled", Some("SO-3")),
        (5, 3, 9, 3, "active", Some("SO-4")),
    ];
    for (id, wh, it, q, st, r) in res {
        sqlx::query("INSERT INTO reservations (id, warehouse_id, item_id, qty, status, order_ref, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(wh).bind(it).bind(q).bind(st).bind(r).bind(&now).bind(&now).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE stock_levels SET reserved = COALESCE((SELECT SUM(qty) FROM reservations r WHERE r.warehouse_id = stock_levels.warehouse_id AND r.item_id = stock_levels.item_id AND r.status = 'active'), 0)")
        .execute(&mut *tx).await?;

    if on("S.rows.large") {
        let n = (50_000 * scale).min(500_000);
        sqlx::query("WITH RECURSIVE c(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM c WHERE i < ?) INSERT INTO stock_moves (warehouse_id, item_id, delta, kind, reference, created_at) SELECT 1, 6, CASE WHEN i % 2 = 0 THEN 1 ELSE -1 END, 'adjust', NULL, ? FROM c")
            .bind(n - 1).bind(&now).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
