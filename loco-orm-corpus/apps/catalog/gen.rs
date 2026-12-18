//! Catalog seed over raw sqlx: three departments, twelve products over five kinds (the base class stores NULL),
//! ten reviews, four tags, ten taggings. Counter columns match the rows. updated_at is 00:00, the run clock is 00:30,
//! so a touch is visible.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const TS: &str = "2025-01-01 00:00:00.000000";
const DEPTS: &[&str] = &["Media", "Electronics", "Clearance"];
/// (department, name, kind, price, stock)
const PRODUCTS: &[(i64, &str, Option<&str>, i32, i32)] = &[
    (1, "Gift card", None, 25, 100),
    (1, "Mixtape", Some("Media"), 10, 5),
    (1, "Dune", Some("Book"), 18, 12),
    (1, "Emma", Some("Book"), 9, 30),
    (1, "Ulysses", Some("Book"), 14, 0),
    (1, "Alien", Some("Film"), 12, 8),
    (1, "Heat", Some("Film"), 11, 3),
    (2, "Cable", None, 7, 200),
    (2, "Radio", Some("Gadget"), 45, 15),
    (2, "Drone", Some("Gadget"), 150, 4),
    (2, "Pixel", Some("Phone"), 600, 9),
    (2, "Nokia", Some("Phone"), 80, 0),
];
/// (type, id, rating, body)
const REVIEWS: &[(&str, i64, i32, &str)] = &[
    ("Product", 3, 5, "Classic"),
    ("Product", 3, 4, "Dense"),
    ("Product", 4, 3, "Fine"),
    ("Product", 6, 5, "Scary"),
    ("Product", 11, 4, "Sharp"),
    ("Product", 11, 2, "Pricey"),
    ("Product", 12, 5, "Tough"),
    ("Department", 1, 4, "Great shop"),
    ("Department", 2, 3, "Okay"),
    ("Product", 1, 1, "Meh"),
];
const TAGS: &[&str] = &["classic", "scifi", "gadget", "sale"];
/// (tag, type, id)
const TAGGINGS: &[(i64, &str, i64)] = &[
    (1, "Product", 3),
    (1, "Product", 4),
    (2, "Product", 6),
    (2, "Product", 3),
    (3, "Product", 9),
    (3, "Product", 11),
    (3, "Department", 2),
    (4, "Product", 8),
    (4, "Department", 1),
];

fn count_p(t: &str, id: i64, f: impl Fn(&(&str, i64, i32, &str)) -> bool) -> i32 {
    REVIEWS
        .iter()
        .filter(|r| r.0 == t && r.1 == id && f(r))
        .count() as i32
}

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
    for (i, n) in DEPTS.iter().enumerate() {
        let id = i as i64 + 1;
        let products = PRODUCTS.iter().filter(|p| p.0 == id).count() as i32;
        let reviews = count_p("Department", id, |_| true);
        let taggings = TAGGINGS
            .iter()
            .filter(|t| t.1 == "Department" && t.2 == id)
            .count() as i32;
        sqlx::query("INSERT INTO departments (id, name, products_count, reviews_count, taggings_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(n).bind(products).bind(reviews).bind(taggings).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    for (i, (d, n, k, p, st)) in PRODUCTS.iter().enumerate() {
        let id = i as i64 + 1;
        let reviews = count_p("Product", id, |_| true);
        let taggings = TAGGINGS
            .iter()
            .filter(|t| t.1 == "Product" && t.2 == id)
            .count() as i32;
        sqlx::query("INSERT INTO products (id, department_id, name, kind, price, stock, reviews_count, taggings_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(d).bind(n).bind(k).bind(p).bind(st).bind(reviews).bind(taggings).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    for (i, (t, rid, r, b)) in REVIEWS.iter().enumerate() {
        sqlx::query("INSERT INTO reviews (id, reviewable_type, reviewable_id, rating, body, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(t).bind(rid).bind(r).bind(b).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    for (i, n) in TAGS.iter().enumerate() {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (tag, t, id)) in TAGGINGS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO taggings (id, tag_id, taggable_type, taggable_id) VALUES (?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(tag)
        .bind(t)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
