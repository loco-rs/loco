//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";
pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const SECTIONS: &[(i64, i64, &str, i32)] = &[
    (1, 1, "Floor", 1),
    (2, 1, "Balcony", 2),
    (3, 1, "Gallery", 3),
    (4, 2, "Standing", 1),
];

// (id, venue, title, starts_at, meta json)
const EVENTS: &[(i64, i64, &str, &str, &str)] = &[
    (
        1,
        1,
        "Rock Night",
        "2026-03-20 19:00:00.000000",
        r#"{"age":18,"doors":"18:00","tags":["live","rock"]}"#,
    ),
    (
        2,
        1,
        "Jazz Evening",
        "2026-03-27 20:00:00.000000",
        r#"{"age":0,"doors":"19:00","tags":["jazz"]}"#,
    ),
    (
        3,
        2,
        "Club Ünder 100%",
        "2026-04-02 22:00:00.000000",
        r#"{"age":21,"doors":"21:30","tags":[]}"#,
    ),
];

const CUSTOMERS: &[(i64, &str, &str, Option<&str>)] = &[
    (
        1,
        "ann@example.com",
        "Ann",
        Some(r#"{"news":true,"seat":"aisle"}"#),
    ),
    (2, "bob@example.com", "Bob", None),
    (3, "cy@example.com", "Cy", None),
    (
        4,
        "dee@example.com",
        "Dée",
        Some(r#"{"news":false,"seat":"front"}"#),
    ),
    (5, "walkup@example.com", "Walk-up", None),
    (6, "eve@example.com", "Eve", None),
];

fn base(tier: i32) -> i64 {
    match tier {
        1 => 100,
        2 => 60,
        _ => 30,
    }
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
    for (id, name) in [(1, "Grand Hall"), (2, "Club Nine")] {
        sqlx::query("INSERT INTO venues (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, v, name, tier) in SECTIONS {
        sqlx::query("INSERT INTO sections (id, venue_id, name, tier) VALUES (?,?,?,?)")
            .bind(id)
            .bind(v)
            .bind(name)
            .bind(tier)
            .execute(&mut *tx)
            .await?;
    }
    for (id, v, title, at, meta) in EVENTS {
        let secs = SECTIONS.iter().filter(|s| s.1 == *v).count() as i32;
        sqlx::query("INSERT INTO events (id, venue_id, title, starts_at, capacity, sold_count, lock_version, meta) VALUES (?,?,?,?,?,0,0,?)")
            .bind(id).bind(v).bind(title).bind(at).bind(secs * 10).bind(meta)
            .execute(&mut *tx).await?;
    }
    // seats: per event, per section of its venue, rows A,B x numbers 1..5; ids sequential
    let mut sid = 0i64;
    for (e, v, ..) in EVENTS {
        for (s, sv, _, tier) in SECTIONS {
            if sv != v {
                continue;
            }
            for (ri, row) in ["A", "B"].iter().enumerate() {
                for n in 1..=5 {
                    sid += 1;
                    let price = base(*tier) + if ri == 0 { 10 } else { 0 };
                    sqlx::query("INSERT INTO seats (id, event_id, section_id, row_label, number, price, status) VALUES (?,?,?,?,?,?,'open')")
                        .bind(sid).bind(e).bind(s).bind(row).bind(n).bind(price)
                        .execute(&mut *tx).await?;
                }
            }
        }
    }
    for (id, email, name, prefs) in CUSTOMERS {
        sqlx::query(
            "INSERT INTO customers (id, email, name, prefs, created_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(email)
        .bind(name)
        .bind(prefs)
        .bind(NOW)
        .execute(&mut *tx)
        .await?;
    }
    // (order, customer, event, [seats])
    let orders: &[(i64, i64, i64, &[i64])] =
        &[(1, 1, 1, &[1, 2]), (2, 2, 1, &[11]), (3, 1, 2, &[31])];
    let mut tid = 0;
    for (o, cu, e, seats) in orders {
        let mut total = 0i64;
        for s in *seats {
            let price: i64 = sqlx::query_scalar("SELECT price FROM seats WHERE id = ?")
                .bind(s)
                .fetch_one(&mut *tx)
                .await?;
            total += price;
        }
        sqlx::query(
            "INSERT INTO orders (id, customer_id, event_id, placed_at, total) VALUES (?,?,?,?,?)",
        )
        .bind(o)
        .bind(cu)
        .bind(e)
        .bind(NOW)
        .bind(total)
        .execute(&mut *tx)
        .await?;
        for s in *seats {
            tid += 1;
            let price: i64 = sqlx::query_scalar("SELECT price FROM seats WHERE id = ?")
                .bind(s)
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO tickets (id, order_id, seat_id, price) VALUES (?,?,?,?)")
                .bind(tid)
                .bind(o)
                .bind(s)
                .bind(price)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE seats SET status='sold' WHERE id = ?")
                .bind(s)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE events SET sold_count = sold_count + ? WHERE id = ?")
            .bind(seats.len() as i64)
            .bind(e)
            .execute(&mut *tx)
            .await?;
    }
    for (id, ty, tid2, body) in [
        (1, "Event", 1, "Headliner late?"),
        (2, "Customer", 2, "Prefers 100% aisle_seats"),
        (3, "Order", 1, "Paid in cash"),
    ] {
        sqlx::query("INSERT INTO notes (id, noteable_type, noteable_id, body, created_at) VALUES (?,?,?,?,?)")
            .bind(id).bind(ty).bind(tid2).bind(body).bind(NOW).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
