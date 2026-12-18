//! Deterministic seed over raw sqlx (CONVENTIONS section 1). Stock levels are derived from the
//! generated moves so the invariants hold at seed.

#[path = "../seedvary.rs"]
mod seedvary;

use std::collections::BTreeMap;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const WAREHOUSES: &[(i64, &str, &str, &str)] = &[
    (1, "EAST", "East DC", "east"),
    (2, "WEST", "West DC", "west"),
    (3, "ÖST", "Östra lagret", "nordic"),
];

// (id, sku, name, unit_cost cents, reorder_point, perishable)
const PRODUCTS: &[(i64, &str, &str, i64, i32, bool)] = &[
    (1, "SKU-001", "Widget", 250, 30, false),
    (2, "SKU-002", "Gadget 100%", 1999, 20, false),
    (3, "SKU-003", "Milk_Carton", 120, 60, true),
    (4, "SKU-004", "Éclair Box", 475, 25, true),
    (5, "SKU-005", "Bolt M8", 5, 200, false),
    (6, "SKU-006", "Cable 2m", 899, 15, false),
    (7, "SKU-007", "Lamp", 3450, 10, false),
    (8, "SKU-008", "Discontinued", 100, 0, false),
];

struct Mv {
    wh: i64,
    p: i64,
    kind: &'static str,
    qty: i32,
    reason: Option<&'static str>,
    at: String,
    transfer: Option<i64>,
}

// (id, from, to, status, received?) and lines (transfer, product, qty)
const TRANSFERS: &[(i64, i64, i64, &str, bool)] = &[
    (1, 1, 2, "received", true),
    (2, 2, 3, "in_transit", false),
    (3, 1, 3, "draft", false),
];
const LINES: &[(i64, i64, i32)] = &[(1, 1, 5), (1, 2, 4), (2, 3, 6), (3, 5, 2)];

// (id, ref, product, wh, qty, status, expires)
const RESERVATIONS: &[(i64, &str, i64, i64, i32, &str, &str)] = &[
    (
        1,
        "SO-0001",
        1,
        1,
        3,
        "active",
        "2026-03-10 00:00:00.000000",
    ),
    (
        2,
        "SO-0002",
        1,
        1,
        2,
        "active",
        "2026-02-27 00:00:00.000000",
    ),
    (
        3,
        "SO-0003",
        3,
        2,
        4,
        "active",
        "2026-03-05 00:00:00.000000",
    ),
    (
        4,
        "SO-0004",
        5,
        1,
        7,
        "fulfilled",
        "2026-02-20 00:00:00.000000",
    ),
    (
        5,
        "SO-0005",
        6,
        3,
        1,
        "released",
        "2026-02-15 00:00:00.000000",
    ),
    (
        6,
        "SO_100%",
        7,
        3,
        2,
        "active",
        "2026-03-03 12:00:00.000000",
    ),
];

fn dec(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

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
    for (id, code, name, region) in WAREHOUSES {
        sqlx::query("INSERT INTO warehouses (id, code, name, region) VALUES (?,?,?,?)")
            .bind(id)
            .bind(code)
            .bind(name)
            .bind(region)
            .execute(&mut *tx)
            .await?;
    }
    for (id, sku, name, cost, rp, per) in PRODUCTS {
        sqlx::query("INSERT INTO products (id, sku, name, unit_cost, reorder_point, perishable, lock_version) VALUES (?,?,?,?,?,?,0)")
            .bind(id).bind(sku).bind(name).bind(dec(*cost)).bind(rp).bind(per).execute(&mut *tx).await?;
    }
    // moves: receipts, issues, transfer legs
    let mut mv: Vec<Mv> = vec![];
    for w in 1..=3i64 {
        for p in 1..=8i64 {
            if (w + p) % 4 == 0 {
                continue;
            }
            mv.push(Mv {
                wh: w,
                p,
                kind: "receipt",
                qty: 40,
                reason: Some("initial"),
                at: format!("2026-02-01 08:{:02}:00.000000", (w * 8 + p)),
                transfer: None,
            });
            if (w + p) % 2 == 0 {
                mv.push(Mv {
                    wh: w,
                    p,
                    kind: "issue",
                    qty: -(3 + (p % 3) as i32),
                    reason: None,
                    at: "2026-02-10 10:00:00.000000".into(),
                    transfer: None,
                });
            }
        }
    }
    for (tid, from, to, _status, received) in TRANSFERS {
        for (t, p, q) in LINES.iter().filter(|l| l.0 == *tid) {
            let _ = t;
            let out = *tid <= 2;
            if out {
                mv.push(Mv {
                    wh: *from,
                    p: *p,
                    kind: "transfer_out",
                    qty: -*q,
                    reason: None,
                    at: "2026-02-20 09:00:00.000000".into(),
                    transfer: Some(*tid),
                });
            }
            if *received {
                mv.push(Mv {
                    wh: *to,
                    p: *p,
                    kind: "transfer_in",
                    qty: *q,
                    reason: None,
                    at: "2026-02-22 09:00:00.000000".into(),
                    transfer: Some(*tid),
                });
            }
        }
    }
    let mut level: BTreeMap<(i64, i64), i32> = BTreeMap::new();
    for m in &mv {
        *level.entry((m.wh, m.p)).or_default() += m.qty;
    }
    let mut reserved: BTreeMap<(i64, i64), i32> = BTreeMap::new();
    for (_, _, p, w, q, st, _) in RESERVATIONS {
        if *st == "active" {
            *reserved.entry((*w, *p)).or_default() += q;
        }
    }
    for ((w, p), on) in &level {
        sqlx::query("INSERT INTO stock_levels (warehouse_id, product_id, on_hand, reserved, lock_version) VALUES (?,?,?,?,0)")
            .bind(w).bind(p).bind(on).bind(reserved.get(&(*w, *p)).copied().unwrap_or(0))
            .execute(&mut *tx).await?;
    }
    for (id, from, to, status, received) in TRANSFERS {
        sqlx::query("INSERT INTO transfers (id, from_wh_id, to_wh_id, status, created_at, received_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(from).bind(to).bind(status).bind("2026-02-19 09:00:00.000000")
            .bind(if *received { Some("2026-02-22 09:00:00.000000") } else { None })
            .execute(&mut *tx).await?;
    }
    for (i, (t, p, q)) in LINES.iter().enumerate() {
        sqlx::query(
            "INSERT INTO transfer_lines (id, transfer_id, product_id, qty) VALUES (?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(t)
        .bind(p)
        .bind(q)
        .execute(&mut *tx)
        .await?;
    }
    for (i, m) in mv.iter().enumerate() {
        sqlx::query("INSERT INTO stock_moves (id, warehouse_id, product_id, kind, qty, reason, moved_at, transfer_id) VALUES (?,?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(m.wh).bind(m.p).bind(m.kind).bind(m.qty).bind(m.reason)
            .bind(&m.at).bind(m.transfer).execute(&mut *tx).await?;
    }
    for (id, r, p, w, q, st, exp) in RESERVATIONS {
        sqlx::query("INSERT INTO reservations (id, order_ref, product_id, warehouse_id, qty, status, created_at, expires_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(r).bind(p).bind(w).bind(q).bind(st).bind("2026-02-25 09:00:00.000000").bind(exp)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
