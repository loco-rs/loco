//! Medrecords seed over raw sqlx: twelve patients, three physicians, forty visits, ten notes, six
//! conditions and their diagnoses. Counter caches are consistent with the rows. The `ssn` column
//! stays NULL: a step writes it through the model so both ORMs produce their own ciphertext.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

const PATIENTS: [&str; 12] = [
    "Ada Moore",
    "Ben Ortiz",
    "Cleo Park",
    "Dev Rao",
    "Eli Stone",
    "Fay Chen",
    "Gus Held",
    "Hana Lind",
    "Ivo Marsh",
    "Jun Sato",
    "Kit Boyle",
    "Lea Quinn",
];
const PHYSICIANS: [(&str, &str); 3] = [
    ("Dr Alder", "cardiology"),
    ("Dr Birch", "pediatrics"),
    ("Dr Cedar", "general"),
];
/// (code, name, chronic)
const CONDITIONS: [(&str, &str, bool); 6] = [
    ("C01", "Asthma", true),
    ("C02", "Flu", false),
    ("C03", "Diabetes", true),
    ("C04", "Sprain", false),
    ("C05", "Hypertension", true),
    ("C06", "Migraine", false),
];
const STATUSES: [&str; 3] = ["scheduled", "completed", "cancelled"];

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

    // Visits per patient, notes per patient and per visit, so the counters are right from the start.
    let visits: Vec<(i64, i64, i64, &str, i64)> = (1..=40i64)
        .map(|i| {
            (
                i,
                (i - 1) % 12 + 1,
                13 + i % 3,
                STATUSES[(i % 3) as usize],
                5000 + i * 250,
            )
        })
        .collect();
    let patient_notes: Vec<i64> = (1..=10i64).map(|i| i % 4 + 1).collect();
    let visit_notes: Vec<i64> = (1..=6i64).map(|i| i * 3).collect();

    for (i, name) in PATIENTS.iter().enumerate() {
        let id = i as i64 + 1;
        let vc = visits.iter().filter(|v| v.1 == id).count() as i64;
        let nc = patient_notes.iter().filter(|p| **p == id).count() as i64;
        sqlx::query("INSERT INTO people (id, kind, name, ssn, specialty, visits_count, notes_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind("Patient").bind(name).bind(None::<String>).bind(None::<String>).bind(vc).bind(nc).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (name, spec)) in PHYSICIANS.iter().enumerate() {
        let id = 13 + i as i64;
        sqlx::query("INSERT INTO people (id, kind, name, ssn, specialty, visits_count, notes_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind("Physician").bind(name).bind(None::<String>).bind(spec).bind(0i64).bind(0i64).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (id, patient, physician, status, fee) in &visits {
        let nc = visit_notes.iter().filter(|v| *v == id).count() as i64;
        sqlx::query("INSERT INTO visits (id, patient_id, physician_id, status, fee_cents, notes_count, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(patient).bind(physician).bind(status).bind(fee).bind(nc).bind(0i64).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    let mut note_id = 0i64;
    for p in &patient_notes {
        note_id += 1;
        sqlx::query("INSERT INTO notes (id, noteable_type, noteable_id, body, created_at) VALUES (?,?,?,?,?)")
            .bind(note_id).bind("Person").bind(p).bind(format!("patient note {note_id}")).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for v in &visit_notes {
        note_id += 1;
        sqlx::query("INSERT INTO notes (id, noteable_type, noteable_id, body, created_at) VALUES (?,?,?,?,?)")
            .bind(note_id).bind("Visit").bind(v).bind(format!("visit note {note_id}")).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (code, name, chronic)) in CONDITIONS.iter().enumerate() {
        sqlx::query("INSERT INTO conditions (id, code, name, chronic) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(code)
            .bind(name)
            .bind(chronic)
            .execute(&mut *tx)
            .await?;
    }
    // Patient p (1..=6): condition p%6+1 active, (p+2)%6+1 inactive; patient 1 also has a third.
    let mut diag_id = 0i64;
    for p in 1..=6i64 {
        let mut pairs = vec![(p % 6 + 1, true), ((p + 2) % 6 + 1, false)];
        if p == 1 {
            pairs.push(((p + 4) % 6 + 1, true));
        }
        for (cond, active) in pairs {
            diag_id += 1;
            sqlx::query(
                "INSERT INTO diagnoses (id, patient_id, condition_id, active) VALUES (?,?,?,?)",
            )
            .bind(diag_id)
            .bind(p)
            .bind(cond)
            .bind(active)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
