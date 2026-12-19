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

#![allow(dead_code)]

use sqlx::{Connection, Row, SqliteConnection};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// One `PRAGMA table_xinfo` row: (name, type, notnull, default, pk, hidden).
type XInfoRow = (String, String, i64, Option<String>, i64, i64);

static TEXT_PK: AtomicBool = AtomicBool::new(false);

/// `vary_synth`, and a table whose single primary key is text (uuid) is cloned too, the new key
/// being the donor key plus a suffix.
pub async fn vary_synth_text_pk(url: &str) -> Result<(), sqlx::Error> {
    TEXT_PK.store(true, Ordering::Relaxed);
    vary_synth(url).await
}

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

#[derive(Clone)]
enum Value {
    I(i64),
    S(String),
}

fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub async fn vary(url: &str) -> Result<(), sqlx::Error> {
    vary_tables(url, &[]).await
}

/// `vary`, plus 1-3 synthesised rows in every empty table (for apps whose seed is empty and whose
/// steps build their own data). Only NOT NULL columns without a default are filled, by declared
/// type; a table with a NOT NULL foreign key is left empty.
pub async fn vary_synth(url: &str) -> Result<(), sqlx::Error> {
    vary_tables(url, &[]).await?;
    let seed = seed_from_env();
    if seed == 1 {
        return Ok(());
    }
    let mut c = SqliteConnection::connect(url).await?;
    let tables: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY rowid",
    )
    .fetch_all(&mut c)
    .await?
    .iter()
    .map(|r| r.get::<String, _>(0))
    .collect();
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9) ^ 0xFACE);
    for t in tables {
        if t.contains("migration") {
            continue;
        }
        let _ = synth_table(&mut c, &t, seed, &mut rng).await;
    }
    Ok(())
}

async fn synth_table(
    c: &mut SqliteConnection,
    t: &str,
    seed: u64,
    rng: &mut Rng,
) -> Result<(), sqlx::Error> {
    let n: i64 = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {}",
        q(t)
    )))
    .fetch_one(&mut *c)
    .await?
    .get(0);
    if n != 0 {
        return Ok(());
    }
    // (name, type, notnull, default, pk, hidden)
    let cols: Vec<XInfoRow> =
        sqlx::query(sqlx::AssertSqlSafe(format!("PRAGMA table_xinfo({})", q(t))))
            .fetch_all(&mut *c)
            .await?
            .iter()
            .map(|r| {
                (
                    r.get(1),
                    r.get::<String, _>(2),
                    r.get(3),
                    r.get(4),
                    r.get(5),
                    r.get(6),
                )
            })
            .collect();
    let fks: HashSet<String> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA foreign_key_list({})",
        q(t)
    )))
    .fetch_all(&mut *c)
    .await?
    .iter()
    .map(|r| r.get::<String, _>(3))
    .collect();
    let need: Vec<&XInfoRow> = cols
        .iter()
        .filter(|c| {
            c.5 == 0
                && c.2 != 0
                && c.3.is_none()
                && !(c.4 > 0 && c.1.to_ascii_lowercase().contains("int"))
        })
        .collect();
    if need
        .iter()
        .any(|c| fks.contains(&c.0) || c.0.ends_with("_type"))
    {
        return Ok(());
    }
    let want = 1 + rng.below(3);
    for k in 0..want {
        let names: Vec<String> = need.iter().map(|c| q(&c.0)).collect();
        let marks: Vec<&str> = need.iter().map(|_| "?").collect();
        let sql = if need.is_empty() {
            format!("INSERT INTO {} DEFAULT VALUES", q(t))
        } else {
            format!(
                "INSERT INTO {} ({}) VALUES ({})",
                q(t),
                names.join(", "),
                marks.join(", ")
            )
        };
        let mut qy = sqlx::query(sqlx::AssertSqlSafe(sql));
        for (_, ty, _, _, _, _) in &need {
            let ty = ty.to_ascii_lowercase();
            qy = if ty.contains("int") || ty.contains("bool") {
                qy.bind(((seed % 1000) as i64) * 10 + k as i64 + 1)
            } else if ty.contains("real")
                || ty.contains("floa")
                || ty.contains("doub")
                || ty.contains("num")
                || ty.contains("dec")
            {
                qy.bind((seed % 100) as f64 + k as f64 + 0.5)
            } else if ty.contains("date") || ty.contains("time") {
                qy.bind(format!(
                    "2026-02-{:02} 10:00:00.000000",
                    1 + (seed + k as u64) % 27
                ))
            } else {
                // Short: the column may be a `varchar(20)` that PostgreSQL enforces.
                let v = format!("s{:x}r{k}", seed & 0xF_FFFF);
                qy.bind(match declared_len(&ty) {
                    Some(m) => v.chars().take(m).collect::<String>(),
                    None => v,
                })
            };
        }
        let _ = qy.execute(&mut *c).await;
    }
    Ok(())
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

/// The `N` of a declared `varchar(N)` / `character varying(N)` / `char(N)` column type.
fn declared_len(ty: &str) -> Option<usize> {
    let open = ty.find('(')?;
    let close = ty[open..].find(')')? + open;
    if !(ty.contains("char") || ty.contains("text")) {
        return None;
    }
    ty[open + 1..close].split(',').next()?.trim().parse().ok()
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
    let int_pk = pks.len() == 1 && pks[0].1.to_ascii_lowercase().contains("int");
    if pks.len() != 1 || !(int_pk || TEXT_PK.load(Ordering::Relaxed)) {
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
    let ids: Vec<Value> = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM {} ORDER BY {}",
        q(&pk),
        q(t),
        q(&pk)
    )))
    .fetch_all(&mut *c)
    .await?
    .iter()
    .map(|r| {
        if int_pk {
            Value::I(r.get(0))
        } else {
            Value::S(r.get(0))
        }
    })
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
        let donor = ids[rng.below(ids.len())].clone();
        let owner = ids[rng.below(ids.len())].clone();
        let tbl = t;
        let names: Vec<String> = cols.iter().map(|c| q(&c.0)).collect();
        let exprs: Vec<String> = cols
            .iter()
            .map(|(n, ty, _, _)| {
                let qn = q(n);
                if *n == pk && !int_pk {
                    format!(
                        "substr(b.{qn}, 1, length(b.{qn}) - 8) || printf('%08x', {})",
                        seed.wrapping_mul(131).wrapping_add(k as u64 + 1) & 0x0FFF_FFFF
                            | 0xF000_0000
                    )
                } else if *n == pk {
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
                    } else if t.contains("date") || t.contains("time") {
                        // A text suffix is not a date on PostgreSQL: shift it instead.
                        let days = 1 + (seed % 5) as usize + k;
                        if t.contains("datetime") || t.contains("timestamp") || t.contains("time") {
                            format!("datetime(b.{qn}, '+{days} days')")
                        } else {
                            format!("date(b.{qn}, '+{days} days')")
                        }
                    } else {
                        // `varchar(N)` is enforced on PostgreSQL, but the SQLite type may not say N (a migration's
                        // `limit`), so stay within the longest value already stored (or the declared N): a short
                        // suffix, the original value cut to fit. A column too narrow for a suffix keeps its value
                        // (the INSERT OR IGNORE then adds nothing unless another unique column differs).
                        let suffix = format!("~{:x}{k}", seed & 0xF_FFFF);
                        let n = suffix.len();
                        let cap = match declared_len(&t) {
                            Some(m) => format!("{m}"),
                            None => format!("(SELECT MAX(length({qn})) FROM {})", q(tbl)),
                        };
                        format!(
                            "CASE WHEN {cap} > {n} THEN substr(b.{qn}, 1, {cap} - {n}) || '{suffix}' ELSE b.{qn} END"
                        )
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
        let res = match (donor, owner) {
            (Value::I(d), Value::I(o)) => {
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(d)
                    .bind(o)
                    .execute(&mut *c)
                    .await
            }
            (Value::S(d), Value::S(o)) => {
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(d)
                    .bind(o)
                    .execute(&mut *c)
                    .await
            }
            _ => continue,
        };
        if let Ok(r) = res {
            added += r.rows_affected() as usize;
        }
    }
    Ok(())
}
