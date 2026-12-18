//! Franchise seed over raw sqlx: two franchises, five stores (numbers repeat across franchises), nine employees,
//! ten sales, sixteen sale items, five shifts. employees_count matches the employees.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const TS: &str = "2025-01-01 00:00:00.000000";
const FRANCHISES: &[&str] = &["Bagel Barn", "Taco Town"];
/// (franchise, number, name, city)
const STORES: &[(i32, i32, &str, &str)] = &[
    (1, 1, "Downtown", "NYC"),
    (1, 2, "Harbor", "Boston"),
    (1, 3, "Airport", "NYC"),
    (2, 1, "Central", "Denver"),
    (2, 2, "Mall", "Denver"),
];
/// (franchise, store, name, role, salary)
const EMPLOYEES: &[(i32, i32, &str, &str, i32)] = &[
    (1, 1, "Ann", "manager", 90),
    (1, 1, "Bob", "clerk", 50),
    (1, 1, "Cat", "clerk", 55),
    (1, 2, "Dan", "manager", 85),
    (1, 2, "Eve", "clerk", 48),
    (2, 1, "Fox", "manager", 80),
    (2, 1, "Gil", "cook", 60),
    (2, 2, "Hal", "manager", 70),
    (2, 2, "Ida", "cook", 58),
];
/// (franchise, id, store, amount, day)
const SALES: &[(i32, i32, i32, i32, &str)] = &[
    (1, 1, 1, 1200, "2025-01-01"),
    (1, 2, 1, 800, "2025-01-01"),
    (1, 3, 2, 450, "2025-01-02"),
    (1, 4, 2, 2200, "2025-01-02"),
    (1, 5, 1, 300, "2025-01-03"),
    (2, 1, 1, 900, "2025-01-01"),
    (2, 2, 1, 1500, "2025-01-02"),
    (2, 3, 2, 600, "2025-01-02"),
    (2, 4, 2, 100, "2025-01-03"),
    (2, 5, 1, 1500, "2025-01-03"),
];
/// (franchise, sale, sku, qty)
const ITEMS: &[(i32, i32, &str, i32)] = &[
    (1, 1, "bagel", 12),
    (1, 1, "coffee", 4),
    (1, 2, "bagel", 6),
    (1, 3, "muffin", 3),
    (1, 4, "bagel", 24),
    (1, 4, "tray", 2),
    (1, 5, "coffee", 2),
    (2, 1, "taco", 10),
    (2, 1, "salsa", 3),
    (2, 2, "taco", 20),
    (2, 3, "taco", 8),
    (2, 3, "soda", 4),
    (2, 4, "soda", 2),
    (2, 5, "taco", 15),
    (2, 5, "salsa", 5),
    (2, 5, "soda", 6),
];
/// (franchise, label, hours)
const SHIFTS: &[(i32, &str, i32)] = &[
    (1, "morning", 6),
    (1, "evening", 5),
    (1, "night", 8),
    (2, "lunch", 4),
    (2, "dinner", 6),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, n) in FRANCHISES.iter().enumerate() {
        sqlx::query("INSERT INTO franchises (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (f, n, name, city) in STORES {
        let count = EMPLOYEES.iter().filter(|e| e.0 == *f && e.1 == *n).count() as i32;
        sqlx::query("INSERT INTO stores (franchise_id, number, name, city, employees_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(f).bind(n).bind(name).bind(city).bind(count).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    for (i, (f, s, n, r, sal)) in EMPLOYEES.iter().enumerate() {
        sqlx::query("INSERT INTO employees (id, franchise_id, store_number, name, role, salary) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(f).bind(s).bind(n).bind(r).bind(sal)
            .execute(&mut *tx).await?;
    }
    for (f, id, s, a, d) in SALES {
        sqlx::query(
            "INSERT INTO sales (franchise_id, id, store_number, amount, day) VALUES (?,?,?,?,?)",
        )
        .bind(f)
        .bind(id)
        .bind(s)
        .bind(a)
        .bind(d)
        .execute(&mut *tx)
        .await?;
    }
    for (i, (f, s, sku, q)) in ITEMS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO sale_items (id, franchise_id, sale_id, sku, qty) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(f)
        .bind(s)
        .bind(sku)
        .bind(q)
        .execute(&mut *tx)
        .await?;
    }
    for (i, (f, l, h)) in SHIFTS.iter().enumerate() {
        sqlx::query("INSERT INTO shifts (id, franchise_id, label, hours) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(f)
            .bind(l)
            .bind(h)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
