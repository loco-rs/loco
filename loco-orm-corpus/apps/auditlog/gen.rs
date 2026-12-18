//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Timestamps are
//! `YYYY-MM-DD HH:MM:SS.ffffff`; NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const STREAMS: &[(i64, &str, &str)] = &[
    (1, "acct-alice", "account"),
    (2, "acct-bob", "account"),
    (3, "acct-carol", "account"),
];

// (id, stream, seq, kind, payload, caused_by, actor, occurred_at)
type E = (
    i64,
    i64,
    i32,
    &'static str,
    &'static str,
    Option<i64>,
    &'static str,
    &'static str,
);
const EVENTS: &[E] = &[
    (
        1,
        1,
        1,
        "opened",
        r#"{"amount":500,"channel":"branch"}"#,
        None,
        "alice",
        "2026-02-27 09:00:00.000000",
    ),
    (
        2,
        1,
        2,
        "deposited",
        r#"{"amount":200,"channel":"web","meta":{"ip":"10.0.0.1"}}"#,
        None,
        "alice",
        "2026-02-27 09:30:00.000000",
    ),
    (
        3,
        1,
        3,
        "withdrawn",
        r#"{"amount":150,"channel":"atm"}"#,
        None,
        "alice",
        "2026-02-27 14:10:00.000000",
    ),
    (
        4,
        1,
        4,
        "fee",
        r#"{"amount":2,"rate":0.0133}"#,
        Some(3),
        "system",
        "2026-02-27 14:10:05.000000",
    ),
    (
        5,
        1,
        5,
        "deposited",
        r#"{"amount":75,"channel":"web","meta":{"ip":"10.0.0.2"}}"#,
        None,
        "alice",
        "2026-02-28 08:05:00.000000",
    ),
    (
        6,
        1,
        6,
        "withdrawn",
        r#"{"amount":300,"channel":"web"}"#,
        None,
        "alice",
        "2026-02-28 08:50:00.000000",
    ),
    (
        7,
        1,
        7,
        "fee",
        r#"{"amount":3}"#,
        Some(6),
        "system",
        "2026-02-28 08:50:03.000000",
    ),
    (
        8,
        1,
        8,
        "adjusted",
        r#"{"amount":3,"reason":"refund"}"#,
        Some(7),
        "support",
        "2026-02-28 17:00:00.000000",
    ),
    (
        9,
        2,
        1,
        "opened",
        r#"{"amount":1000,"channel":"branch"}"#,
        None,
        "bob",
        "2026-02-26 10:00:00.000000",
    ),
    (
        10,
        2,
        2,
        "withdrawn",
        r#"{"amount":400,"channel":"transfer"}"#,
        None,
        "bob",
        "2026-02-27 14:10:30.000000",
    ),
    (
        11,
        2,
        3,
        "fee",
        r#"{"amount":2}"#,
        Some(10),
        "system",
        "2026-02-27 14:10:35.000000",
    ),
    (
        12,
        2,
        4,
        "deposited",
        r#"{"amount":50,"channel":"web","meta":{"ip":"10.0.0.3"}}"#,
        None,
        "bob",
        "2026-02-28 09:00:00.000000",
    ),
    (
        13,
        2,
        5,
        "deposited",
        r#"{"amount":60,"channel":"web"}"#,
        None,
        "bob",
        "2026-02-28 09:00:00.000000",
    ),
    (
        14,
        2,
        6,
        "withdrawn",
        r#"{"amount":25,"channel":"atm"}"#,
        None,
        "bob",
        "2026-03-01 07:30:00.000000",
    ),
    (
        15,
        2,
        7,
        "fee",
        r#"{"amount":1}"#,
        Some(14),
        "system",
        "2026-03-01 07:30:02.000000",
    ),
    (
        16,
        3,
        1,
        "opened",
        r#"{"amount":100,"channel":"branch"}"#,
        None,
        "carol",
        "2026-02-25 12:00:00.000000",
    ),
    (
        17,
        3,
        2,
        "deposited",
        r#"{"amount":400,"channel":"transfer"}"#,
        Some(10),
        "system",
        "2026-02-27 14:10:31.000000",
    ),
    (
        18,
        3,
        3,
        "fee",
        r#"{"amount":4}"#,
        Some(17),
        "system",
        "2026-02-27 14:10:36.000000",
    ),
    (
        19,
        3,
        4,
        "withdrawn",
        r#"{"amount":120,"channel":"atm"}"#,
        None,
        "carol",
        "2026-02-28 20:00:00.000000",
    ),
    (
        20,
        3,
        5,
        "fee",
        r#"{"amount":1}"#,
        Some(19),
        "system",
        "2026-02-28 20:00:01.000000",
    ),
    (
        21,
        3,
        6,
        "deposited",
        r#"{"amount":90,"channel":"web","meta":{"ip":"10.0.0.4"}}"#,
        None,
        "carol",
        "2026-03-01 11:59:59.000000",
    ),
];

// (stream, balance, version, updated_at): stream 1 current, stream 2 stale, stream 3 missing.
const SNAPSHOTS: &[(i64, i64, i32, &str)] = &[
    (1, 323, 8, "2026-02-28 17:00:01.000000"),
    (2, 620, 5, "2026-02-28 09:00:01.000000"),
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
    for (id, name, kind) in STREAMS {
        sqlx::query("INSERT INTO streams (id, name, kind) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
    }
    for (id, st, seq, kind, payload, cause, actor, at) in EVENTS {
        sqlx::query("INSERT INTO events (id, stream_id, seq, kind, payload, caused_by, actor, occurred_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(st).bind(seq).bind(kind).bind(payload).bind(cause).bind(actor).bind(at)
            .execute(&mut *tx).await?;
    }
    for (st, bal, ver, at) in SNAPSHOTS {
        sqlx::query(
            "INSERT INTO snapshots (stream_id, balance, version, updated_at) VALUES (?,?,?,?)",
        )
        .bind(st)
        .bind(bal)
        .bind(ver)
        .bind(at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
