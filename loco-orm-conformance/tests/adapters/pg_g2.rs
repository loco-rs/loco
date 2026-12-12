//! Group G2 (REMAINING.md): the PostgreSQL `xml`, `create_unlogged_tables`, `rename_table` and `timestamp` rows, checked
//! against the recorded Rails values.
use loco_orm::migrate::set_create_unlogged_tables;
use loco_orm::pg::Xml;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::json;

// ---- xml_test.rb ----------------------------------------------------------------------------------------------------------

#[model(table = "xml_data_type")]
pub struct XmlDataType {
    pub id: Id<XmlDataType>,
    pub payload: Option<Xml>,
}

async fn xml_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("xml_data_type", |t| {
            t.id();
            t.xml("payload").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__xml__test_column() {
    if rails_skipped() {
        return;
    }
    let m = xml_table().await;
    let c = m
        .db()
        .schema()
        .column("xml_data_type", "payload")
        .await
        .unwrap()
        .unwrap();
    check("L25", &json!({"__sym": c.sql_type}));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_null_xml() {
    if rails_skipped() {
        return;
    }
    let m = xml_table().await;
    raw::execute("insert into xml_data_type (payload) VALUES(null)")
        .run(m.db())
        .await
        .unwrap();
    let first = XmlDataType::query().first(m.db()).await.unwrap().unwrap();
    check("L30", &first.payload.map(|x| x.to_string()));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_round_trip() {
    if rails_skipped() {
        return;
    }
    let m = xml_table().await;
    let data = XmlDataType::new()
        .payload(Xml::new("<foo>bar</foo>"))
        .create(m.db())
        .await
        .unwrap();
    check("L35", &data.payload.as_ref().map(ToString::to_string));
    let again = XmlDataType::find(data.id, m.db()).await.unwrap();
    check("L37", &again.payload.as_ref().map(ToString::to_string));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_update_all() {
    if rails_skipped() {
        return;
    }
    let m = xml_table().await;
    let data = XmlDataType::new().create(m.db()).await.unwrap();
    XmlDataType::query()
        .all_rows()
        .change()
        .payload(Xml::new("<bar>baz</bar>"))
        .update_all(m.db())
        .await
        .unwrap();
    let again = XmlDataType::find(data.id, m.db()).await.unwrap();
    check("L43", &again.payload.as_ref().map(ToString::to_string));
}

// ---- create_unlogged_tables_test.rb ----------------------------------------------------------------------------------------

/// `LOGGED_QUERY`: `relpersistence` of the table (`p` logged, `u` unlogged, `t` temporary).
async fn persistence(db: &Db, table: &str) -> String {
    raw::query::<(String,)>(
        "SELECT relpersistence::text FROM pg_class WHERE relname = $1 AND (pg_table_is_visible(oid) OR relpersistence = 't')",
    )
    .bind(table.to_owned())
    .one(db)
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
    .all(db)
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
    check_held(
        "L50",
        &["assert_changes"],
        before == (1, 0) && after == (0, 1),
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
    let (seq,): (String,) =
        raw::query::<(String,)>("SELECT pg_get_serial_sequence('after_rename', 'id')")
            .one(m.db())
            .await
            .unwrap();
    // `seq.identifier`: the sequence's own name, without its schema.
    check(
        "L21",
        &seq.rsplit('.').next().unwrap_or_default().trim_matches('"'),
    );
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

// ---- timestamp_test.rb -------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__timestamp__test_group_by_date() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let keys = raw::query::<(chrono::NaiveDateTime, i64)>(
        "SELECT date_trunc('month', created_at), COUNT(*) FROM topics GROUP BY date_trunc('month', created_at)",
    )
    .all(&tx)
    .await
    .unwrap();
    check("L125", &keys.len());
    for (key, _) in &keys {
        check("L126", &Some(key).map(|_| json!({ "__class": "Time" })));
    }
}
