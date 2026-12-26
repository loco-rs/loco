//! Estate seed over raw sqlx (D1841): five estates, parcels, leases (one locked), tenants, deeds, notes
//! (one without an estate), liens, heirs.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (name, status)
const ESTATES: &[(&str, &str)] = &[
    ("Oakfield", "active"),
    ("Pinehurst", "active"),
    ("Hollow", "idle"),
    ("Briar", "active"),
    ("Marsh", "idle"),
];
/// (estate, label, acres)
const PARCELS: &[(i64, &str, i32)] = &[
    (1, "A1", 10),
    (1, "A2", 20),
    (2, "B1", 5),
    (2, "B2", 8),
    (4, "D1", 3),
    (5, "E1", 7),
];
const TENANTS: &[&str] = &["Ann", "Bo", "Cy", "Dot"];
/// (parcel, tenant, rent, locked)
const LEASES: &[(i64, i64, i32, i32)] = &[
    (1, 1, 100, 0),
    (1, 2, 150, 0),
    (2, 1, 90, 0),
    (3, 3, 70, 0),
    (5, 2, 60, 0),
    (6, 1, 40, 1),
];
/// (estate, title)
const DEEDS: &[(i64, &str)] = &[(1, "Oak deed"), (2, "Pine deed"), (4, "Briar deed")];
/// (estate or none, body)
const NOTES: &[(Option<i64>, &str)] = &[
    (Some(1), "n1"),
    (Some(1), "n2"),
    (Some(2), "n3"),
    (Some(4), "n4"),
    (None, "n5"),
];
/// (estate, amount)
const LIENS: &[(i64, i32)] = &[(1, 500), (1, 200), (2, 300), (5, 10)];
/// (estate, name)
const HEIRS: &[(i64, &str)] = &[(2, "Dee"), (2, "Eve")];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(
        url,
        &[
            "estates", "parcels", "tenants", "leases", "notes", "liens", "heirs",
        ],
    )
    .await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (n, s)) in ESTATES.iter().enumerate() {
        sqlx::query("INSERT INTO estates (id, name, status) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (e, l, a)) in PARCELS.iter().enumerate() {
        sqlx::query("INSERT INTO parcels (id, estate_id, label, acres) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(e)
            .bind(l)
            .bind(a)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in TENANTS.iter().enumerate() {
        sqlx::query("INSERT INTO tenants (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (p, t, r, l)) in LEASES.iter().enumerate() {
        sqlx::query(
            "INSERT INTO leases (id, parcel_id, tenant_id, rent, locked) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(p)
        .bind(t)
        .bind(r)
        .bind(l != &0)
        .execute(&mut *tx)
        .await?;
    }
    for (i, (e, t)) in DEEDS.iter().enumerate() {
        sqlx::query("INSERT INTO deeds (id, estate_id, title) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(e)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (e, b)) in NOTES.iter().enumerate() {
        sqlx::query("INSERT INTO notes (id, estate_id, body) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(e)
            .bind(b)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (e, a)) in LIENS.iter().enumerate() {
        sqlx::query("INSERT INTO liens (id, estate_id, amount) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(e)
            .bind(a)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (e, n)) in HEIRS.iter().enumerate() {
        sqlx::query("INSERT INTO heirs (id, estate_id, name) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(e)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
