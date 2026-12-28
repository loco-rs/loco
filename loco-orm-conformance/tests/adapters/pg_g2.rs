//! Group G2 (REMAINING.md): the PostgreSQL `create_unlogged_tables` and `rename_table` rows, checked against the recorded Rails
//! values. (The `xml` and `group_by_date` rows are XN's, `pg_xn.rs`; `geometric` is `pg_geometric.rs`.)
use loco_orm::migrate::set_create_unlogged_tables;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::json;

// ---- create_unlogged_tables_test.rb ----------------------------------------------------------------------------------------

/// `LOGGED_QUERY`: `relpersistence` of the table (`p` logged, `u` unlogged, `t` temporary).
async fn persistence(db: &Db, table: &str) -> String {
    raw::query::<(String,)>(
        "SELECT relpersistence::text FROM pg_class WHERE relname = $1 AND (pg_table_is_visible(oid) OR relpersistence = 't')",
    )
    .bind(table.to_owned())
    .one().on(db)
    .await
    .unwrap()
    .0
}

static UNLOGGED: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_logged_by_default() {
    if rails_skipped() {
        return;
    }
    let _g = UNLOGGED.lock().await;
    set_create_unlogged_tables(false);
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("things", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    check("L34", &persistence(m.db(), "things").await);
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_unlogged_in_test_environment_when_unlogged_setting_enabled(
) {
    if rails_skipped() {
        return;
    }
    let _g = UNLOGGED.lock().await;
    set_create_unlogged_tables(true);
    let mut m = Mig::new().await;
    let made = m
        .apply(|s| {
            s.create_table("things", |t| {
                t.id();
            });
        })
        .await;
    set_create_unlogged_tables(false);
    made.unwrap();
    check("L42", &persistence(m.db(), "things").await);
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_not_changed_in_change_table() {
    if rails_skipped() {
        return;
    }
    let _g = UNLOGGED.lock().await;
    set_create_unlogged_tables(false);
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("things", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    set_create_unlogged_tables(true);
    let changed = m
        .apply(|s| {
            s.change_table("things", |t| {
                t.string("name");
            });
        })
        .await;
    set_create_unlogged_tables(false);
    changed.unwrap();
    check("L62", &persistence(m.db(), "things").await);
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_gracefully_handles_temporary_tables() {
    if rails_skipped() {
        return;
    }
    let _g = UNLOGGED.lock().await;
    // `temporary` wins over the setting: `CREATE TEMPORARY UNLOGGED TABLE` is a PostgreSQL error.
    set_create_unlogged_tables(true);
    let mut m = Mig::new().await;
    let made = m
        .apply(|s| {
            s.create_table("things", |t| {
                t.id();
                t.temporary();
            });
        })
        .await;
    set_create_unlogged_tables(false);
    made.unwrap();
    check("L73", &persistence(m.db(), "things").await);
}

// ---- rename_table_test.rb ----------------------------------------------------------------------------------------------------

/// `num_indices_named(name)`: indexes of that name in the current schema.
async fn num_indices_named(db: &Db, name: &str) -> usize {
    raw::query::<(i32,)>(
        "SELECT 1 FROM pg_index JOIN pg_class ON pg_index.indexrelid = pg_class.oid \
         WHERE pg_class.relname = $1 AND pg_class.relnamespace = current_schema()::regnamespace",
    )
    .bind(name.to_owned())
    .all()
    .on(db)
    .await
    .unwrap()
    .len()
}

/// `assert_renames_index("before_rename_pkey", "after_rename_pkey") { rename_table }`: the old index goes from one to none and the
/// new one from none to one.
async fn renames_index(
    mut m: Mig,
    create: impl Fn(&mut loco_orm::migrate::Schema) + Send + Sync + 'static,
) {
    m.apply(create).await.unwrap();
    let before = (
        num_indices_named(m.db(), "before_rename_pkey").await,
        num_indices_named(m.db(), "after_rename_pkey").await,
    );
    m.apply(|s| s.rename_table("before_rename", "after_rename"))
        .await
        .unwrap();
    let after = (
        num_indices_named(m.db(), "before_rename_pkey").await,
        num_indices_named(m.db(), "after_rename_pkey").await,
    );
    let new_name = (before.1, after.1) == (0, 1);
    check(
        "L50",
        &new_name.then(|| json!({ "from": before.0, "to": after.0 })),
    );
    // The uuid-ossp extension, when a row installed it in `public`, would shadow other tests' own per-schema install.
    m.execute("DROP EXTENSION IF EXISTS \"uuid-ossp\" CASCADE")
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__rename_table__test_renaming_a_table_also_renames_the_primary_key_sequence(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("before_rename", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    m.apply(|s| s.rename_table("before_rename", "after_rename"))
        .await
        .unwrap();
    // `pk, seq = pk_and_sequence_for("after_rename")`; `assert_equal "after_rename_#{pk}_seq", seq.identifier`.
    let pk = m.db().schema().pk_and_sequence_for("after_rename").await;
    let pk = pk.unwrap().unwrap();
    let named = format!("after_rename_{}_seq", pk.column);
    let sequence = pk.sequence.map(|s| s.name().to_owned());
    check("L21", &sequence.filter(|name| *name == named));
}

#[tokio::test]
async fn adapters__postgresql__rename_table__test_renaming_a_table_also_renames_the_primary_key_index(
) {
    if rails_skipped() {
        return;
    }
    renames_index(Mig::new().await, |s| {
        s.create_table("before_rename", |t| {
            t.id();
        });
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__rename_table__test_renaming_a_table_with_uuid_primary_key_and_uuid_generate_v4_default_also_renames_the_primary_key_index(
) {
    if rails_skipped() {
        return;
    }
    // `uuid_generate_v4()` is the uuid-ossp extension; install it in `public` (the test schema's search_path does not see it).
    let m = Mig::new().await;
    m.execute("DROP EXTENSION IF EXISTS \"uuid-ossp\" CASCADE")
        .await
        .unwrap();
    m.execute("CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\" SCHEMA public")
        .await
        .unwrap();
    renames_index(m, |s| {
        s.create_table("before_rename", |t| {
            t.uuid_id().default_sql("public.uuid_generate_v4()");
        });
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__rename_table__test_renaming_a_table_with_uuid_primary_key_and_gen_random_uuid_default_also_renames_the_primary_key_index(
) {
    if rails_skipped() {
        return;
    }
    renames_index(Mig::new().await, |s| {
        s.create_table("before_rename", |t| {
            t.uuid_id().default_sql("gen_random_uuid()");
        });
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_not_included_in_schema_dump() {
    if rails_skipped() {
        return;
    }
    let _g = UNLOGGED.lock().await;
    set_create_unlogged_tables(true);
    let mut m = Mig::new().await;
    let made = m
        .apply(|s| {
            s.create_table("things", |t| {
                t.id();
            });
        })
        .await;
    set_create_unlogged_tables(false);
    made.unwrap();
    let dump = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["things"]))
        .await
        .unwrap();
    check_match("L50", &dump.render(), "(?i)unlogged");
}
