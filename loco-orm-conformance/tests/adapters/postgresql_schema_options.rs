//! `adapters/postgresql/schema_test.rb` (D2728): `SchemaIndexIncludeColumnsTest`, `SchemaIndexNullsNotDistinctTest` and
//! `SchemaCreateTableOptionsTest`: the schema dump of an `INCLUDE` index, `NULLS [NOT] DISTINCT` and the `options:` of
//! a partitioned or inheriting table.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn dump(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

async fn run(m: &Mig, sql: &str) {
    m.execute(sql)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn drop_all(m: &Mig, tables: &[&str]) {
    for t in tables {
        run(m, &format!("DROP TABLE IF EXISTS {t} CASCADE")).await;
    }
}

fn list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("{i:?}")).collect();
    format!("[{}]", quoted.join(", "))
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_dumps_index_included_columns() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["companies"]).await;
    let dump = cx
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["companies"]))
        .await
        .unwrap()
        .render();
    // The dump's own statement for the index, as one line.
    let start = dump
        .match_indices("t.index(")
        .map(|(at, _)| &dump[at..])
        .find(|rest| rest[..rest.find(';').unwrap()].contains("company_include_index"))
        .expect("company_include_index");
    let line: String = start[..start.find(';').unwrap()]
        .lines()
        .map(str::trim)
        .collect();
    // `t.index([..]).name("..").include([..])` is Rails' `t.index [..], name: "..", include: [..]`.
    let rails = line
        .replace("t.index([", "t.index [")
        .replace("]).name(", "], name: ")
        .replace(").include([", ", include: [")
        .replace("])", "]");
    check("L876", &rails);
}

async fn trains_with_name() -> Mig {
    let mut m = Mig::new().await;
    drop_all(&m, &["trains"]).await;
    m.apply(|s| {
        s.create_table("trains", |t| {
            t.id();
            t.string("name");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__schema__test_nulls_not_distinct_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains_with_name().await;
    run(
        &m,
        "CREATE INDEX trains_name ON trains USING btree(name) NULLS NOT DISTINCT",
    )
    .await;
    check_match("L904", &dump(&m, "trains").await, r"nulls_not_distinct");
    drop_all(&m, &["trains"]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_nulls_distinct_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains_with_name().await;
    run(
        &m,
        "CREATE INDEX trains_name ON trains USING btree(name) NULLS DISTINCT",
    )
    .await;
    check_match("L914", &dump(&m, "trains").await, r"nulls_not_distinct");
    drop_all(&m, &["trains"]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_nulls_not_set_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains_with_name().await;
    run(&m, "CREATE INDEX trains_name ON trains USING btree(name)").await;
    check_match("L922", &dump(&m, "trains").await, r"nulls_not_distinct");
    drop_all(&m, &["trains"]).await;
}

const TABLES: [&str; 3] = ["trains", "transportation_modes", "vehicles"];

#[tokio::test]
async fn adapters__postgresql__schema__test_list_partition_options_is_dumped() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &TABLES).await;
    m.apply(|s| {
        s.create_table("trains", |t| {
            t.options("PARTITION BY LIST (kind)");
            t.string("name");
            t.string("kind");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    check_match(
        "L954",
        &dump(&m, "trains").await,
        r#"options\("PARTITION BY LIST \(kind\)"\)"#,
    );
    drop_all(&m, &TABLES).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_range_partition_options_is_dumped() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &TABLES).await;
    m.apply(|s| {
        s.create_table("trains", |t| {
            t.options("PARTITION BY RANGE (created_at)");
            t.string("name");
            t.datetime("created_at");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    check_match(
        "L969",
        &dump(&m, "trains").await,
        r#"options\("PARTITION BY RANGE \(created_at\)"\)"#,
    );
    drop_all(&m, &TABLES).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_inherited_table_options_is_dumped() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &TABLES).await;
    m.apply(|s| {
        s.create_table("transportation_modes", |t| {
            t.id();
            t.string("name");
            t.string("kind");
        });
        s.create_table("trains", |t| {
            t.id();
            t.options("INHERITS (transportation_modes)");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    check_match(
        "L984",
        &dump(&m, "trains").await,
        r#"options\("INHERITS \(transportation_modes\)"\)"#,
    );
    drop_all(&m, &TABLES).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_multiple_inherited_table_options_is_dumped() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &TABLES).await;
    m.apply(|s| {
        s.create_table("vehicles", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("transportation_modes", |t| {
            t.id();
            t.string("kind");
        });
        s.create_table("trains", |t| {
            t.id();
            t.options("INHERITS (vehicles, transportation_modes)");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    check_match(
        "L1002",
        &dump(&m, "trains").await,
        r#"options\("INHERITS \(vehicles, transportation_modes\)"\)"#,
    );
    drop_all(&m, &TABLES).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_no_partition_options_are_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains_with_name().await;
    check_match("L1012", &dump(&m, "trains").await, r"options");
    drop_all(&m, &["trains"]).await;
}
