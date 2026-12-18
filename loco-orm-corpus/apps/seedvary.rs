//! Data-seed variation shared by every gen.rs (CORPUS_SEED).
//!
//! `vary(url)` runs after an app's base seed. With CORPUS_SEED unset or 1 it does nothing, so
//! seed 1 stays byte-identical to the hand-written data (the anchor rows the SPEC and the steps
//! name). With any other seed it adds a few rows to each table, chosen and shaped by the seed:
//! a new row takes its non-key columns, as one bundle, from a random existing row of the same
//! table (so enums, dates, json and polymorphic type/id pairs stay in their domain), its foreign
//! keys from another random row (so they stay valid), and a perturbed value in every column
//! covered by a unique index. Anchor rows are never touched. A row a constraint refuses is
//! skipped; a table the helper cannot copy (no rowid, composite key) is left as it was.

use sqlx::{Connection, Row, SqliteConnection};
use std::collections::HashSet;

fn seed_from_env() -> u64 {
    std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED"))
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub async fn vary(url: &str) -> Result<(), sqlx::Error> {
    vary_tables(url, &[]).await
}

/// `vary`, limited to `only` (empty = every table). `CORPUS_VARY_ONLY=a,b` overrides it, for
/// finding which tables of an app can take varied rows without breaking the app's invariants.
pub async fn vary_tables(url: &str, only: &[&str]) -> Result<(), sqlx::Error> {
    let env_only = std::env::var("CORPUS_VARY_ONLY").ok();
    let only: Vec<String> = match env_only {
        Some(v) => v
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
        None => only.iter().map(|s| (*s).to_string()).collect(),
    };
    let seed = seed_from_env();
    if seed == 1 {
        return Ok(());
    }
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let tables: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         AND sql NOT LIKE '%WITHOUT ROWID%' AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY rowid",
    )
    .fetch_all(&mut c)
    .await?
    .iter()
    .map(|r| r.get::<String, _>(0))
    .collect();
    let mut rng = Rng(seed.wrapping_mul(0xA24B_AED4_963E_E407) ^ 0x5EED);
    for t in tables {
        if (!only.is_empty() && !only.contains(&t)) || t.contains("migration") {
            continue;
        }
        let _ = vary_table(&mut c, &t, seed, &mut rng).await;
    }
    Ok(())
}

async fn vary_table(
    c: &mut SqliteConnection,
    t: &str,
    seed: u64,
    rng: &mut Rng,
) -> Result<(), sqlx::Error> {
    // (name, declared type, pk position, hidden)
    let cols: Vec<(String, String, i64, i64)> =
        sqlx::query(sqlx::AssertSqlSafe(format!("PRAGMA table_xinfo({})", q(t))))
            .fetch_all(&mut *c)
            .await?
            .iter()
            .map(|r| (r.get(1), r.get::<String, _>(2), r.get(5), r.get(6)))
            .collect();
    if cols.iter().any(|(_, _, _, h)| *h != 0) || cols.is_empty() {
        return Ok(());
    }
    let pks: Vec<&(String, String, i64, i64)> = cols.iter().filter(|c| c.2 > 0).collect();
    // Only a single integer primary key can be given a new value (max + 1).
    if pks.len() != 1 || !pks[0].1.to_ascii_lowercase().contains("int") {
        return Ok(());
    }
    let pk = pks[0].0.clone();
    let fks: HashSet<String> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA foreign_key_list({})",
        q(t)
    )))
    .fetch_all(&mut *c)
    .await?
    .iter()
    .map(|r| r.get::<String, _>(3))
    .collect();
    let mut uniq: HashSet<String> = HashSet::new();
    for ix in sqlx::query(sqlx::AssertSqlSafe(format!("PRAGMA index_list({})", q(t))))
        .fetch_all(&mut *c)
        .await?
    {
        if ix.get::<i64, _>(2) == 1 {
            let name: String = ix.get(1);
            for col in sqlx::query(sqlx::AssertSqlSafe(format!(
                "PRAGMA index_info({})",
                q(&name)
            )))
            .fetch_all(&mut *c)
            .await?
            {
                if let Ok(n) = col.try_get::<String, _>(2) {
                    uniq.insert(n);
                }
            }
        }
    }
    let ids: Vec<i64> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM {} ORDER BY {}",
        q(&pk),
        q(t),
        q(&pk)
    )))
    .fetch_all(&mut *c)
    .await?
    .iter()
    .map(|r| r.get(0))
    .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let want = 1 + rng.below(3);
    let mut added = 0;
    for k in 0..want * 3 {
        if added == want {
            break;
        }
        let donor = ids[rng.below(ids.len())];
        let owner = ids[rng.below(ids.len())];
        let names: Vec<String> = cols.iter().map(|c| q(&c.0)).collect();
        let exprs: Vec<String> = cols
            .iter()
            .map(|(n, ty, _, _)| {
                let qn = q(n);
                if *n == pk {
                    format!("(SELECT MAX({qn}) + 1 FROM {})", q(t))
                } else if fks.contains(n) {
                    format!("a.{qn}")
                } else if uniq.contains(n) {
                    let t = ty.to_ascii_lowercase();
                    if t.contains("int")
                        || t.contains("real")
                        || t.contains("num")
                        || t.contains("floa")
                    {
                        format!("b.{qn} + {}", 1000 * (k as i64 + 1) + (seed % 997) as i64)
                    } else {
                        format!("b.{qn} || '~s{seed}n{k}'")
                    }
                } else {
                    format!("b.{qn}")
                }
            })
            .collect();
        let sql = format!(
            "INSERT OR IGNORE INTO {t} ({cols}) SELECT {exprs} FROM {t} AS b, {t} AS a WHERE b.{pk} = ? AND a.{pk} = ?",
            t = q(t),
            cols = names.join(", "),
            exprs = exprs.join(", "),
            pk = q(&pk),
        );
        if let Ok(r) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(donor)
            .bind(owner)
            .execute(&mut *c)
            .await
        {
            added += r.rows_affected() as usize;
        }
    }
    Ok(())
}
