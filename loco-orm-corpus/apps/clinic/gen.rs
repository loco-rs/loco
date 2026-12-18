//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! Timestamps are written in the text form ActiveRecord reads; NOW is 2026-03-01 12:00 UTC (a Sunday).

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Datelike, Duration, NaiveDate};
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

const SPECIALTY: &[&str] = &[
    "general",
    "cardiology",
    "dermatology",
    "pediatrics",
    "general",
];
const REASONS: &[&str] = &[
    "checkup",
    "follow-up",
    "vaccination",
    "referral",
    "bloodwork",
];

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let mut r = Rng(seed.wrapping_mul(7919) + 29);
    let s = scale.max(1) as i64;

    for id in 1..=5i64 {
        sqlx::query("INSERT INTO providers (id, name, specialty, active) VALUES (?,?,?,?)")
            .bind(id)
            .bind(format!("Dr. Provider {id}"))
            .bind(SPECIALTY[(id - 1) as usize])
            .bind(id != 5)
            .execute(&mut *tx)
            .await?;
    }
    let n_pat = 30 * s;
    for id in 1..=n_pat {
        let email = if id % 5 == 0 {
            None
        } else {
            Some(format!("patient{id}@example.org"))
        };
        let born = d(1950, 1, 1) + Duration::days(id * 613 % 20000);
        sqlx::query("INSERT INTO patients (id, mrn, name, email, born_on, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(format!("M{id:04}")).bind(format!("Patient {id}")).bind(email)
            .bind(born.to_string()).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }
    // recurring availability: Monday, Wednesday and Friday 09:00-12:00 for providers 1-4,
    // plus Tuesday 13:00-16:00 for providers 2 and 4; provider 5 (inactive) has Monday only
    let mut sid = 0i64;
    for p in 1..=5i64 {
        let mut add = |wd: i64, a: i64, b: i64| {
            sid += 1;
            (sid, p, wd, a, b)
        };
        let mut rows = vec![];
        if p <= 4 {
            for wd in [1, 3, 5] {
                rows.push(add(wd, 540, 720));
            }
        } else {
            rows.push(add(1, 540, 720));
        }
        if p == 2 || p == 4 {
            rows.push(add(2, 780, 960));
        }
        for (id, p, wd, a, b) in rows {
            sqlx::query("INSERT INTO slots (id, provider_id, weekday, start_min, end_min) VALUES (?,?,?,?,?)")
                .bind(id).bind(p).bind(wd).bind(a).bind(b).execute(&mut *tx).await?;
        }
    }
    // appointments: 30-minute visits in the templates, 2026-02-02 .. 2026-03-20, about half the slots taken
    let mut aid = 0i64;
    let mut day = d(2026, 2, 2);
    while day <= d(2026, 3, 20) {
        let wd = day.weekday().num_days_from_sunday() as i64;
        for p in 1..=4i64 {
            let tpl: Vec<(i64, i64)> = match (wd, p) {
                (1, _) | (3, _) | (5, _) => vec![(540, 720)],
                (2, 2) | (2, 4) => vec![(780, 960)],
                _ => vec![],
            };
            for (a, b) in tpl {
                let mut m = a;
                while m + 30 <= b {
                    if r.next(2) == 0 {
                        aid += 1;
                        let start = format!("{} {:02}:{:02}:00.000000", day, m / 60, m % 60);
                        let end = format!(
                            "{} {:02}:{:02}:00.000000",
                            day,
                            (m + 30) / 60,
                            (m + 30) % 60
                        );
                        let past = day < d(2026, 3, 1);
                        let roll = r.next(10);
                        let status = if past {
                            match roll {
                                0 => "cancelled",
                                1 => "no_show",
                                2 => "booked",
                                _ => "completed",
                            }
                        } else if roll < 2 {
                            "cancelled"
                        } else {
                            "booked"
                        };
                        let patient = (r.next(n_pat as u64) as i64) + 1;
                        let (cat, cr) = if status == "cancelled" {
                            (
                                Some(format!("{} 08:00:00.000000", day - Duration::days(2))),
                                Some("patient request"),
                            )
                        } else {
                            (None, None)
                        };
                        let reason = REASONS[r.next(REASONS.len() as u64) as usize];
                        sqlx::query("INSERT INTO appointments (id, provider_id, patient_id, starts_at, ends_at, status, reason, cancelled_at, cancel_reason, created_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
                            .bind(aid).bind(p).bind(patient).bind(start).bind(end).bind(status)
                            .bind(reason).bind(cat).bind(cr).bind(NOW)
                            .execute(&mut *tx).await?;
                    }
                    m += 30;
                }
            }
        }
        day += Duration::days(1);
    }
    tx.commit().await?;
    Ok(())
}
