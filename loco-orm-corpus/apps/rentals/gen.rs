//! rentals seed (SPEC section 5): anchors only. Raw sqlx so the generator never depends on the
//! ORM under test. SQLite only (the PG tier loads this snapshot, D646).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str, _seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, _seed, _scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys=ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let ts = "2025-01-01 00:00:00.000000";

    for (id, name, superhost) in [
        (1, "Ana Ruiz", 1),
        (2, "Ben Okoye", 0),
        (3, "Chloe Park", 0),
    ] {
        sqlx::query(
            "INSERT INTO hosts (id, name, superhost, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(superhost)
        .bind(ts)
        .bind(ts)
        .execute(&mut *tx)
        .await?;
    }
    for (id, name, cat) in [
        (1, "WiFi", "tech"),
        (2, "Pool", "outdoor"),
        (3, "Parking", "outdoor"),
        (4, "Kitchen", "indoor"),
        (5, "Washer", "indoor"),
        (6, "Hot tub", "outdoor"),
    ] {
        sqlx::query("INSERT INTO amenities (id, name, category) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(cat)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, email) in [
        (1, "Dee Lane", "dee@example.com"),
        (2, "Eli Moss", "eli@example.com"),
        (3, "Fay Chen", "fay@example.com"),
        (4, "Gus Ortiz", "gus@example.com"),
    ] {
        sqlx::query(
            "INSERT INTO guests (id, name, email, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(email)
        .bind(ts)
        .bind(ts)
        .execute(&mut *tx)
        .await?;
    }
    // (id, host, title, city, description, bedrooms, rate, cleaning fee, rating_count, rating_sum, active)
    type Listing = (
        i64,
        i64,
        &'static str,
        &'static str,
        Option<&'static str>,
        i64,
        &'static str,
        &'static str,
        i64,
        i64,
        i64,
    );
    let listings: [Listing; 10] = [
        (
            1,
            1,
            "Sunny Loft near the park",
            "San Diego",
            Some("Bright corner unit."),
            1,
            "120.00",
            "25.00",
            2,
            9,
            1,
        ),
        (
            2,
            1,
            "Harbor LOFT with view",
            "San Francisco",
            Some("Sixth floor."),
            2,
            "210.00",
            "40.00",
            0,
            0,
            1,
        ),
        (
            3,
            2,
            "Cozy cabin, 100% off-grid",
            "Denver",
            None,
            2,
            "95.50",
            "30.00",
            1,
            4,
            1,
        ),
        (
            4,
            2,
            "Beach house",
            "San Diego",
            Some("Steps from the sand."),
            3,
            "310.00",
            "60.00",
            0,
            0,
            1,
        ),
        (
            5,
            2,
            "Downtown loft",
            "Austin",
            None,
            1,
            "120.00",
            "20.00",
            1,
            2,
            1,
        ),
        (
            6,
            3,
            "san juan bungalow",
            "santa cruz",
            Some("Quiet street."),
            2,
            "180.25",
            "35.00",
            1,
            3,
            1,
        ),
        (
            7,
            3,
            "Garden Studio",
            "Austin",
            None,
            1,
            "92.55",
            "15.00",
            0,
            0,
            1,
        ),
        (
            8,
            1,
            "Mountain A-frame",
            "Denver",
            Some("Wood stove."),
            2,
            "140.00",
            "25.00",
            0,
            0,
            1,
        ),
        (
            9,
            3,
            "Lakeside cottage (50% deposit)",
            "Austin",
            Some("Dock included."),
            3,
            "120.00",
            "45.00",
            0,
            0,
            1,
        ),
        (
            10,
            2,
            "Old Town LOFT",
            "San Diego",
            None,
            1,
            "95.50",
            "10.00",
            0,
            0,
            0,
        ),
    ];
    for l in listings {
        sqlx::query(
            "INSERT INTO listings (id, host_id, title, city, description, bedrooms, nightly_rate, \
             cleaning_fee, rating_count, rating_sum, active, created_at, updated_at) \
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(l.0)
        .bind(l.1)
        .bind(l.2)
        .bind(l.3)
        .bind(l.4)
        .bind(l.5)
        .bind(l.6)
        .bind(l.7)
        .bind(l.8)
        .bind(l.9)
        .bind(l.10)
        .bind(ts)
        .bind(ts)
        .execute(&mut *tx)
        .await?;
    }
    let links: [(i64, &[i64]); 10] = [
        (1, &[1, 4, 5]),
        (2, &[1, 2, 4]),
        (3, &[3, 4]),
        (4, &[1, 2, 3, 4, 5]),
        (5, &[1, 4]),
        (6, &[2, 3]),
        (7, &[1, 5]),
        (8, &[3, 4, 5]),
        (9, &[1, 2, 4]),
        (10, &[1]),
    ];
    for (l, ams) in links {
        for a in ams {
            sqlx::query(
                "INSERT INTO listing_amenities (listing_id, amenity_id, created_at) VALUES (?,?,?)",
            )
            .bind(l)
            .bind(a)
            .bind(ts)
            .execute(&mut *tx)
            .await?;
        }
    }
    for (id, l, s, e, kind, note) in [
        (
            1,
            1,
            "2025-08-01",
            "2025-08-05",
            "blocked",
            Some("owner stay"),
        ),
        (2, 1, "2025-08-20", "2025-08-25", "maintenance", None),
        (3, 2, "2025-07-10", "2025-07-20", "blocked", None),
        (
            4,
            4,
            "2025-07-15",
            "2025-07-16",
            "blocked",
            Some("one night"),
        ),
        (5, 5, "2025-09-01", "2025-10-01", "blocked", None),
    ] {
        sqlx::query(
            "INSERT INTO availability_blocks (id, listing_id, starts_on, ends_on, kind, note, created_at, updated_at) \
             VALUES (?,?,?,?,?,?,?,?)",
        )
        .bind(id).bind(l).bind(s).bind(e).bind(kind).bind(note).bind(ts).bind(ts)
        .execute(&mut *tx).await?;
    }
    // (id, listing, guest, check_in, check_out, nights, rate, deposit (15%), status)
    type Booking = (
        i64,
        i64,
        i64,
        &'static str,
        &'static str,
        i64,
        &'static str,
        &'static str,
        &'static str,
    );
    let bookings: [Booking; 11] = [
        (
            1,
            1,
            1,
            "2025-06-10",
            "2025-06-14",
            4,
            "120.00",
            "72.00",
            "completed",
        ),
        (
            2,
            1,
            2,
            "2025-07-05",
            "2025-07-08",
            3,
            "120.00",
            "54.00",
            "confirmed",
        ),
        (
            3,
            1,
            3,
            "2025-08-10",
            "2025-08-15",
            5,
            "120.00",
            "90.00",
            "confirmed",
        ),
        (
            4,
            2,
            1,
            "2025-07-25",
            "2025-07-28",
            3,
            "210.00",
            "94.50",
            "confirmed",
        ),
        (
            5,
            3,
            4,
            "2025-06-01",
            "2025-06-03",
            2,
            "95.50",
            "28.65",
            "completed",
        ),
        (
            6,
            4,
            2,
            "2025-07-01",
            "2025-07-04",
            3,
            "310.00",
            "139.50",
            "pending",
        ),
        (
            7,
            6,
            3,
            "2025-06-20",
            "2025-06-23",
            3,
            "180.25",
            "81.11",
            "completed",
        ),
        (
            8,
            1,
            4,
            "2025-07-12",
            "2025-07-14",
            2,
            "120.00",
            "36.00",
            "cancelled",
        ),
        (
            9,
            1,
            2,
            "2025-05-02",
            "2025-05-04",
            2,
            "120.00",
            "36.00",
            "completed",
        ),
        (
            10,
            5,
            1,
            "2025-05-10",
            "2025-05-12",
            2,
            "120.00",
            "36.00",
            "completed",
        ),
        (
            11,
            1,
            3,
            "2025-06-20",
            "2025-06-22",
            2,
            "120.00",
            "36.00",
            "completed",
        ),
    ];
    for b in bookings {
        sqlx::query(
            "INSERT INTO bookings (id, listing_id, guest_id, check_in, check_out, nights, nightly_rate, \
             deposit, status, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(b.0).bind(b.1).bind(b.2).bind(b.3).bind(b.4).bind(b.5).bind(b.6).bind(b.7).bind(b.8)
        .bind(ts).bind(ts)
        .execute(&mut *tx).await?;
    }
    for (id, bk, l, g, rating, body) in [
        (1, 1, 1, 1, 5, Some("Great loft")),
        (2, 9, 1, 2, 4, Some("Good value")),
        (3, 5, 3, 4, 4, Some("Cold but cozy")),
        (4, 7, 6, 3, 3, None),
        (5, 10, 5, 1, 2, Some("Noisy")),
    ] {
        sqlx::query(
            "INSERT INTO reviews (id, booking_id, listing_id, guest_id, rating, body, created_at, updated_at) \
             VALUES (?,?,?,?,?,?,?,?)",
        )
        .bind(id).bind(bk).bind(l).bind(g).bind(rating).bind(body).bind(ts).bind(ts)
        .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
