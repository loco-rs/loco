//! Workload steps: each applies a schema change and prints what the database holds afterwards.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL.
pub static PG: AtomicBool = AtomicBool::new(false);
static VERSION: AtomicI64 = AtomicI64::new(20260302000000);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "N01" => n01, "N02" => n02, "N03" => n03, "N04" => n04, "N05" => n05, "N06" => n06,
    "N07" => n07, "N08" => n08,
}

/// A migration that is a function of the schema.
struct Op(fn(&mut Schema));

impl Change for Op {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

type AppliedMigration = (i64, fn(&mut Schema));
static APPLIED: std::sync::Mutex<Vec<AppliedMigration>> = std::sync::Mutex::new(Vec::new());

/// Run `f` as the next migration. The list is every migration so far, baseline first, as an app's is: the
/// ones already applied are skipped, and the catalog the Migrator replays knows the tables they made.
async fn apply(db: &Db, f: fn(&mut Schema)) {
    let version = VERSION.fetch_add(1, Ordering::Relaxed);
    APPLIED.lock().unwrap().push((version, f));
    let mut migrations = Migrations::new().add(20260301000001, "baseline", crate::schema::Baseline);
    for (v, op) in APPLIED.lock().unwrap().iter() {
        migrations = migrations.add(*v, "op", Op(*op));
    }
    Migrator::new(db, migrations).up().await.expect("migration");
}

/// Run `f` as the next migration and report the error instead of panicking; a failed migration is forgotten.
async fn try_apply(db: &Db, f: fn(&mut Schema)) -> Result<(), String> {
    let version = VERSION.fetch_add(1, Ordering::Relaxed);
    APPLIED.lock().unwrap().push((version, f));
    let mut migrations = Migrations::new().add(20260301000001, "baseline", crate::schema::Baseline);
    for (v, op) in APPLIED.lock().unwrap().iter() {
        migrations = migrations.add(*v, "op", Op(*op));
    }
    let out = Migrator::new(db, migrations).up().await;
    if out.is_err() {
        APPLIED.lock().unwrap().pop();
    }
    out.map(|_| ()).map_err(|e| e.to_string())
}

/// Roll the last migration back (`migrate(:down)`) and forget it.
async fn rollback(db: &Db) {
    let mut migrations = Migrations::new().add(20260301000001, "baseline", crate::schema::Baseline);
    for (v, op) in APPLIED.lock().unwrap().iter() {
        migrations = migrations.add(*v, "op", Op(*op));
    }
    Migrator::new(db, migrations)
        .down(1)
        .await
        .expect("rollback");
    APPLIED.lock().unwrap().pop();
}

macro_rules! q {
    ($db:expr, $sql:expr, $($t:ty),+) => {{
        let rows: Vec<($($t,)+)> = raw::query($sql).all($db).await.unwrap();
        rows
    }};
}

fn arr<T: serde::Serialize>(t: T) -> Value {
    serde_json::to_value(t).unwrap()
}

/// The columns, indexes, foreign keys and check constraints of a table, read from the catalog.
async fn dump(db: &Db, table: &str) -> Value {
    if PG.load(Ordering::Relaxed) {
        let cols = q!(db, &format!("SELECT column_name, data_type, COALESCE(character_maximum_length::text, '~'), is_nullable, COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = 'public' AND table_name = '{table}' ORDER BY ordinal_position"), String, String, String, String, String);
        let idx = q!(db, &format!("SELECT indexname, indexdef FROM pg_indexes WHERE schemaname = 'public' AND tablename = '{table}' AND indexname NOT LIKE '%_pkey' ORDER BY indexname"), String, String);
        let cons = q!(db, &format!("SELECT conname, contype::text, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'public.{table}'::regclass AND contype IN ('f', 'c') ORDER BY conname"), String, String, String);
        let comments = q!(db, &format!("SELECT COALESCE(a.attname, '~'), COALESCE(col_description(c.oid, a.attnum), '~') FROM pg_class c LEFT JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped WHERE c.oid = 'public.{table}'::regclass UNION ALL SELECT '(table)', COALESCE(obj_description('public.{table}'::regclass, 'pg_class'), '~') UNION ALL SELECT i.indexname, COALESCE(obj_description(('public.' || i.indexname)::regclass, 'pg_class'), '~') FROM pg_indexes i WHERE i.schemaname = 'public' AND i.tablename = '{table}' AND i.indexname NOT LIKE '%_pkey' ORDER BY 1"), String, String);
        json!({"table": table, "cols": arr(cols), "idx": arr(idx), "cons": arr(cons), "comments": arr(comments)})
    } else {
        let cols = q!(db, &format!("SELECT name, lower(type), CAST(\"notnull\" AS TEXT), COALESCE(dflt_value, '~'), CAST(pk AS TEXT) FROM pragma_table_info('{table}') ORDER BY cid"), String, String, String, String, String);
        let idx = q!(db, &format!("SELECT il.name, CAST(il.\"unique\" AS TEXT), CAST(il.partial AS TEXT), COALESCE((SELECT group_concat(name, ',') FROM (SELECT name FROM pragma_index_info(il.name) ORDER BY seqno)), '') FROM pragma_index_list('{table}') il WHERE il.origin = 'c' ORDER BY il.name"), String, String, String, String);
        let fks = q!(db, &format!("SELECT \"from\", \"table\", COALESCE(\"to\", '~'), on_delete, on_update FROM pragma_foreign_key_list('{table}') ORDER BY \"from\""), String, String, String, String, String);
        let sql = q!(
            db,
            &format!("SELECT sql FROM sqlite_master WHERE name = '{table}'"),
            String
        );
        let checks: Vec<String> = sql.iter().flat_map(|(s,)| check_clauses(s)).collect();
        json!({"table": table, "cols": arr(cols), "idx": arr(idx), "fks": arr(fks), "checks": checks})
    }
}

/// The named `CONSTRAINT x CHECK (..)` clauses of a `CREATE TABLE` text, whitespace collapsed (the columns' own
/// limit checks are Loco's, not a constraint someone named).
fn check_clauses(sql: &str) -> Vec<String> {
    let flat: String = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    let mut rest = flat.as_str();
    while let Some(at) = rest.find("CHECK (") {
        let mut words = rest[..at].trim_end().rsplit(' ');
        let name = words.next().unwrap_or("").trim_matches('"').to_owned();
        let named = words.next().is_some_and(|w| w == "CONSTRAINT") && !name.starts_with("loco_");
        let start = at + "CHECK ".len();
        let mut depth = 0;
        let mut end = start;
        for (i, ch) in rest[start..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        if named {
            out.push(rest[start..end].to_owned());
        }
        rest = &rest[end..];
    }
    out
}

/// N01 `change_table :people, bulk: true` (one ALTER on PG).
async fn n01(db: &Db) -> Value {
    apply(db, |s| {
        s.change_table_bulk("people", |t| {
            t.string("nick").limit(20).null();
            t.integer("rank").default(0);
            t.remove("bio");
            t.change_default("active", DefaultValue::none(), true);
        });
    })
    .await;
    dump(db, "people").await
}

/// N02 `rename_index :people, "index_people_on_email", "idx_email"`.
async fn n02(db: &Db) -> Value {
    apply(db, |s| {
        s.rename_index("people", "index_people_on_email", "idx_email");
    })
    .await;
    dump(db, "people").await
}

/// N03 `add_index :people, :name, algorithm: :concurrently` (PG only: SQLite has no algorithms).
async fn n03(db: &Db) -> Value {
    if !PG.load(Ordering::Relaxed) {
        return json!("pg only");
    }
    apply(db, |s| {
        s.add_index("people", "name").concurrently();
    })
    .await;
    dump(db, "people").await
}

/// N04 `if_not_exists` / `if_exists` everywhere, each run twice.
async fn n04(db: &Db) -> Value {
    fn once(s: &mut Schema) {
        s.add_index("people", "age").if_not_exists();
        s.add_column_if_not_exists("people", "city", |c| {
            c.string().limit(30).null();
        });
        s.add_check_constraint_if_not_exists("people", "age_cap", "age < 200");
        s.create_table_if_not_exists("tags", |t| {
            t.string("label").limit(10).null();
        });
    }
    apply(db, once).await;
    apply(db, once).await;
    apply(db, |s| {
        s.remove_index("people", "age").if_exists();
        s.remove_index("people", "age").if_exists();
        s.remove_column_if_exists("people", "city");
        s.remove_column_if_exists("people", "city");
        s.remove_check_constraint_if_exists("people", "age_cap", "age < 200");
        s.drop_table_if_exists("tags");
        s.drop_table_if_exists("tags");
    })
    .await;
    let sql = if PG.load(Ordering::Relaxed) {
        "SELECT CAST(count(*) AS BIGINT) FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'tags'"
    } else {
        "SELECT CAST(count(*) AS BIGINT) FROM sqlite_master WHERE name = 'tags'"
    };
    let tags = q!(db, sql, i64);
    json!({"people": dump(db, "people").await, "tags_tables": arr(tags)})
}

/// N05 `add_column .., comment:`, `change_column_comment`, `change_table_comment`, an index `comment:`.
async fn n05(db: &Db) -> Value {
    apply(db, |s| {
        s.add_column("people", "zip", |c| {
            c.string().limit(10).null().comment("postal code");
        });
        s.add_index("people", "zip")
            .name("idx_zip")
            .comment("by zip");
    })
    .await;
    dump(db, "people").await
}

/// N06 `reversible { |dir| dir.up { add_column + backfill }; dir.down { .. } }`, up then down.
async fn n06(db: &Db) -> Value {
    apply(db, |s| {
        s.reversible(|dir| {
            dir.up(|s| {
                s.add_column("people", "tier", |c| {
                    c.integer().default(1);
                });
                s.execute("UPDATE people SET tier = 2 WHERE age > 40");
            });
            dir.down(|s| {
                s.remove_column("people", "tier");
            });
        });
    })
    .await;
    let up = dump(db, "people").await;
    let tiers = q!(db, "SELECT name, tier FROM people ORDER BY id", String, i64);
    rollback(db).await;
    json!({"up": up, "tiers": arr(tiers), "down": dump(db, "people").await})
}

/// A migration applied earlier, that N07 reverts.
struct Earlier;

impl Change for Earlier {
    fn change(&self, s: &mut Schema) {
        s.add_column("people", "badge", |c| {
            c.string().limit(8).null();
        });
        s.add_index("people", "badge");
    }
}

/// N07 `revert EarlierMigration`.
async fn n07(db: &Db) -> Value {
    apply(db, |s| Earlier.change(s)).await;
    let added = dump(db, "people").await;
    apply(db, |s| s.revert_migration(&Earlier)).await;
    json!({"added": added, "reverted": dump(db, "people").await})
}

/// N08 `change_column_comment` and `change_table_comment`: PG sets them; SQLite has no comments and Rails raises
/// `NotImplementedError`, so the step reports that the migration failed.
async fn n08(db: &Db) -> Value {
    let out = try_apply(db, |s| {
        s.change_column_comment("people", "name", None, Some("full name"));
        s.change_table_comment("people", None, Some("who"));
    })
    .await;
    if PG.load(Ordering::Relaxed) {
        out.expect("migration");
        dump(db, "people").await
    } else {
        json!({"raised": out.is_err(), "people": dump(db, "people").await})
    }
}
