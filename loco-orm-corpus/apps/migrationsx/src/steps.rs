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
    "M01" => m01, "M02" => m02, "M03" => m03, "M04" => m04, "M05" => m05, "M06" => m06,
    "M07" => m07, "M08" => m08, "M09" => m09, "M10" => m10, "M11" => m11, "M12" => m12,
    "M13" => m13, "M14" => m14, "M15" => m15, "M16" => m16,
}

/// A migration that is a function of the schema.
struct Op(fn(&mut Schema));

impl Change for Op {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

static APPLIED: std::sync::Mutex<Vec<(i64, fn(&mut Schema))>> = std::sync::Mutex::new(Vec::new());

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

type Rows = Vec<Vec<String>>;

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
        json!({"table": table, "cols": arr(cols), "idx": arr(idx), "cons": arr(cons)})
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

/// M01 `change_column :people, :name, :string, limit: 80`.
async fn m01(db: &Db) -> Value {
    apply(db, |s| {
        s.change_column("people", "name", |c| {
            c.string().limit(80);
        });
    })
    .await;
    dump(db, "people").await
}

/// M02 `change_column :people, :age, :bigint`.
async fn m02(db: &Db) -> Value {
    apply(db, |s| {
        s.change_column("people", "age", |c| {
            c.big_integer().null();
        });
    })
    .await;
    dump(db, "people").await
}

/// M03 `change_column_null :people, :age, false, 0` (existing NULLs become 0).
async fn m03(db: &Db) -> Value {
    apply(db, |s| {
        s.change_null("people", "age", false).backfill(0);
    })
    .await;
    dump(db, "people").await
}

/// M04 `change_column_default :people, :age, from: nil, to: 18`.
async fn m04(db: &Db) -> Value {
    apply(db, |s| {
        s.change_default_to("people", "age", 18);
    })
    .await;
    dump(db, "people").await
}

/// M05 `rename_column :people, :email, :mail`: the index named after the column follows.
async fn m05(db: &Db) -> Value {
    apply(db, |s| {
        s.rename_column("people", "email", "mail");
    })
    .await;
    dump(db, "people").await
}

/// M06 `add_reference :posts, :author, foreign_key: { to_table: :people }`.
async fn m06(db: &Db) -> Value {
    apply(db, |s| {
        s.add_reference("posts", "author_id", "people")
            .null()
            .foreign_key(true)
            .key(|c| {
                c.integer();
            });
    })
    .await;
    dump(db, "posts").await
}

/// M07 `add_reference :posts, :commentable, polymorphic: true`.
async fn m07(db: &Db) -> Value {
    apply(db, |s| {
        s.change_table("posts", |t| {
            t.morph("commentable").null().key(|c| {
                c.integer();
            });
        });
    })
    .await;
    dump(db, "posts").await
}

/// M08 `remove_reference :posts, :person` (a plain column without index or key).
async fn m08(db: &Db) -> Value {
    apply(db, |s| {
        s.remove_column("posts", "person_id");
    })
    .await;
    dump(db, "posts").await
}

/// M09 `add_check_constraint :people, "age >= 0", name: "age_nonneg"`.
async fn m09(db: &Db) -> Value {
    apply(db, |s| {
        s.add_check("people", "age_nonneg", "age >= 0");
    })
    .await;
    dump(db, "people").await
}

/// M10 `create_join_table :people, :tags`.
async fn m10(db: &Db) -> Value {
    apply(db, |s| {
        s.create_join_table("people", "tags", |_| {});
    })
    .await;
    dump(db, "people_tags").await
}

/// M11 `revert { add_column :people, :nick, :string, limit: 20 }` removes the column a step added.
async fn m11(db: &Db) -> Value {
    apply(db, |s| {
        s.add_column("people", "nick", |c| {
            c.string().limit(20).null();
        });
    })
    .await;
    let added = dump(db, "people").await;
    apply(db, |s| {
        s.revert(|s| {
            s.add_column("people", "nick", |c| {
                c.string().limit(20).null();
            });
        });
    })
    .await;
    json!({"added": added, "reverted": dump(db, "people").await})
}

/// M12 a partial unique index, then `remove_index :people, :mail`.
async fn m12(db: &Db) -> Value {
    apply(db, |s| {
        s.add_index("people", ["name", "age"])
            .unique()
            .name("uniq_name_age")
            .where_("age > 0");
        s.remove_index("people", "mail");
    })
    .await;
    dump(db, "people").await
}

/// M13 `add_column :people, :score, :integer, default: 5, null: false`; `remove_column :people, :bio`.
async fn m13(db: &Db) -> Value {
    apply(db, |s| {
        s.add_column("people", "score", |c| {
            c.integer().default(5);
        });
        s.remove_column("people", "bio");
    })
    .await;
    dump(db, "people").await
}

/// M14 `add_timestamps :posts, null: true`.
async fn m14(db: &Db) -> Value {
    apply(db, |s| {
        s.change_table("posts", |t| {
            t.timestamps().null();
        });
    })
    .await;
    dump(db, "posts").await
}

/// M15 `create_table :notes, if_not_exists: true` twice, `drop_table :ghosts, if_exists: true`.
async fn m15(db: &Db) -> Value {
    apply(db, |s| {
        s.create_table_if_not_exists("notes", |t| {
            t.string("body").limit(30).null();
        });
        s.drop_table_if_exists("ghosts");
    })
    .await;
    apply(db, |s| {
        s.create_table_if_not_exists("notes", |t| {
            t.string("body").limit(30).null();
        });
    })
    .await;
    dump(db, "notes").await
}

/// M16 `rename_table :posts, :articles`: indexes named after the table follow.
async fn m16(db: &Db) -> Value {
    apply(db, |s| {
        s.rename_table("posts", "articles");
    })
    .await;
    dump(db, "articles").await
}
