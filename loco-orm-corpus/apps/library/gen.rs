//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! Timestamps are written in the text form ActiveRecord reads; NOW is 2026-03-01 12:00 UTC.

use chrono::{Duration, NaiveDate};
use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn cents(c: i64) -> String {
    format!("{}.{:02}", c / 100, c % 100)
}

const WORDS: &[&str] = &[
    "War", "Peace", "Garden", "Harbour", "Winter", "Atlas", "Orchard", "Signal", "Lantern", "Salt",
    "Ledger", "Compass",
];
const SUBJECTS: &[&str] = &["history", "travel", "fiction", "science", "cooking", "poetry"];

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let mut r = Rng(seed.wrapping_mul(7919) + 13);
    let s = scale.max(1) as i64;

    for (id, code, name) in [(1, "MAIN", "Main Library"), (2, "EAST", "East Branch"), (3, "WEST", "West Branch")] {
        sqlx::query("INSERT INTO branches (id, code, name) VALUES (?,?,?)")
            .bind(id).bind(code).bind(name).execute(&mut *tx).await?;
    }
    let n_pat = 40 * s;
    let n_aut = 25 * s;
    let n_tit = 60 * s;
    let n_cop = 150 * s;

    for id in 1..=n_pat {
        let status = match id % 13 {
            0 => "suspended",
            7 => "expired",
            _ => "active",
        };
        let joined = d(2022, 1, 1) + Duration::days((id * 37 % 1500) as i64);
        let email = if id % 6 == 0 { None } else { Some(format!("patron{id}@example.org")) };
        sqlx::query("INSERT INTO patrons (id, branch_id, card_no, name, email, status, joined_on, fines, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(id % 3 + 1).bind(format!("P{id:04}")).bind(format!("Patron {id}"))
            .bind(email).bind(status).bind(joined.to_string()).bind("0.00").bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for id in 1..=n_aut {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id).bind(format!("Author {id:02}")).execute(&mut *tx).await?;
    }
    for id in 1..=n_tit {
        let w1 = WORDS[(id as usize) % WORDS.len()];
        let w2 = WORDS[(id as usize * 5 + 3) % WORDS.len()];
        // mixed case so the case-insensitive search has something to do
        let title = match id % 4 {
            0 => format!("{} and {}", w1, w2),
            1 => format!("the {} of {}", w1.to_lowercase(), w2),
            2 => format!("{} {} {}", w1.to_uppercase(), id, w2.to_lowercase()),
            _ => format!("A {} Story", w1),
        };
        let subjects = if id % 5 == 0 {
            None
        } else {
            let a = SUBJECTS[(id as usize) % SUBJECTS.len()];
            let b = SUBJECTS[(id as usize * 3 + 1) % SUBJECTS.len()];
            Some(if a == b { format!("[\"{a}\"]") } else { format!("[\"{a}\",\"{b}\"]") })
        };
        sqlx::query("INSERT INTO titles (id, isbn, title, published_year, language, subjects) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(format!("978{:010}", 1000 + id)).bind(title)
            .bind(1950 + (id * 7 % 75)).bind(if id % 9 == 0 { "fr" } else { "en" }).bind(subjects)
            .execute(&mut *tx).await?;
        let a1 = id % n_aut + 1;
        sqlx::query("INSERT INTO authorships (title_id, author_id, role) VALUES (?,?,?)")
            .bind(id).bind(a1).bind("author").execute(&mut *tx).await?;
        if id % 3 == 0 {
            let a2 = (id * 7 + 5) % n_aut + 1;
            if a2 != a1 {
                sqlx::query("INSERT INTO authorships (title_id, author_id, role) VALUES (?,?,?)")
                    .bind(id).bind(a2).bind("editor").execute(&mut *tx).await?;
            }
        }
    }

    let today = d(2026, 3, 1);
    let mut loan_id = 0i64;
    let mut fine_id = 0i64;
    let mut owed: std::collections::BTreeMap<i64, i64> = Default::default();
    for id in 1..=n_cop {
        let title = (id - 1) % n_tit + 1;
        let branch = (id - 1) % 3 + 1;
        let price = 800 + (r.next(3000) as i64);
        let open = id % 5 == 0;
        let lost = id % 47 == 0;
        let status = if lost { "lost" } else if open { "on_loan" } else { "available" };
        sqlx::query("INSERT INTO copies (id, title_id, branch_id, barcode, status, price, acquired_on) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(title).bind(branch).bind(format!("C-{id:05}")).bind(status)
            .bind(cents(price)).bind(d(2020, 1, 1) + Duration::days((id * 11 % 1800) as i64))
            .execute(&mut *tx).await?;
        // returned loans, oldest first, never overlapping
        let mut start = d(2025, 5, 1) + Duration::days(r.next(30) as i64);
        for _ in 0..r.next(4) {
            let patron = (r.next(n_pat as u64) as i64) + 1;
            let due = start + Duration::days(21);
            let late = r.next(4) == 0;
            let back = if late { due + Duration::days(1 + r.next(12) as i64) } else { due - Duration::days(r.next(10) as i64) };
            loan_id += 1;
            sqlx::query("INSERT INTO loans (id, copy_id, patron_id, loaned_at, due_on, returned_at, renewals) VALUES (?,?,?,?,?,?,?)")
                .bind(loan_id).bind(id).bind(patron)
                .bind(format!("{} 10:00:00.000000", start)).bind(due.to_string())
                .bind(format!("{} 15:30:00.000000", back)).bind(r.next(3) as i64)
                .execute(&mut *tx).await?;
            if late {
                let days = (back - due).num_days();
                let amt = (days * 25).min(price);
                fine_id += 1;
                let paid = r.next(2) == 0;
                sqlx::query("INSERT INTO fines (id, loan_id, amount, paid) VALUES (?,?,?,?)")
                    .bind(fine_id).bind(loan_id).bind(cents(amt)).bind(paid).execute(&mut *tx).await?;
                if !paid {
                    *owed.entry(patron).or_default() += amt;
                }
            }
            start = back + Duration::days(2 + r.next(20) as i64);
        }
        if open && !lost {
            let patron = (r.next(n_pat as u64) as i64) + 1;
            let loaned = today - Duration::days(3 + r.next(45) as i64);
            loan_id += 1;
            sqlx::query("INSERT INTO loans (id, copy_id, patron_id, loaned_at, due_on, returned_at, renewals) VALUES (?,?,?,?,?,?,?)")
                .bind(loan_id).bind(id).bind(patron)
                .bind(format!("{} 11:00:00.000000", loaned)).bind((loaned + Duration::days(21)).to_string())
                .bind(None::<String>).bind(r.next(3) as i64)
                .execute(&mut *tx).await?;
        } else if open {
            // a lost copy that was on loan has no open loan; status stays 'lost'
        }
    }
    // an on_loan copy needs an open loan; fix copies whose open loan was skipped (lost)
    for (patron, amt) in owed {
        sqlx::query("UPDATE patrons SET fines = ? WHERE id = ?")
            .bind(cents(amt)).bind(patron).execute(&mut *tx).await?;
    }
    // reservations: a few titles are in demand
    let mut rid = 0i64;
    for title in [3i64, 7, 12, 20] {
        for k in 0..(3 + r.next(3) as i64) {
            let patron = (title * 3 + k * 5) % n_pat + 1;
            rid += 1;
            let _ = sqlx::query("INSERT INTO reservations (id, title_id, patron_id, placed_at, status) VALUES (?,?,?,?,?)")
                .bind(rid).bind(title).bind(patron)
                .bind(format!("2026-02-{:02} 09:{:02}:00.000000", 1 + k, (rid * 7) % 60))
                .bind("pending").execute(&mut *tx).await;
        }
    }
    tx.commit().await?;
    Ok(())
}
