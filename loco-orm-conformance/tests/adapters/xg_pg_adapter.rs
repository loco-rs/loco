//! `adapters/postgresql/postgresql_adapter_test.rb`, the type map rows (D2631): a type defined after the connection was
//! made, and an unrecognized type seen twice.
use loco_orm::raw;
use loco_orm_conformance::oracle::{
    check_held, known_gap, rails_skipped, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reload_type_map_for_newly_defined_types() {
    if rails_skipped() {
        return;
    }
    // L610: `result.column_types["feeling"]` is the enum's type, and `ResultSet` has no type for an enum column.
    if known_gap(OracleDialect::Postgres, "result-enum-column-type") {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    raw::execute("CREATE TYPE feeling AS ENUM ('good', 'bad')")
        .run()
        .on(db)
        .await
        .unwrap();
    // A select of the new type runs only the select: no type map reloading.
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        raw::select_all("SELECT 'good'::feeling")
            .run()
            .on(db)
            .await
            .unwrap();
    })
    .await;
    check("L608", &sql.statements.len());
    // Dropping the type reloads the type map.
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        raw::execute("DROP TYPE IF EXISTS feeling")
            .run()
            .on(db)
            .await
            .unwrap();
    })
    .await;
    check_held(
        "L615",
        &["assert_queries_match"],
        sql.statements
            .iter()
            .any(|s| s.to_lowercase().contains("from pg_type")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_only_reload_type_map_once_for_every_unrecognized_type(
) {
    if rails_skipped() {
        return;
    }
    loco_orm::warnings::forget_unknown_oids();
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let count = |sql: &'static str| async move {
        let ((), seen) = loco_orm_conformance::sql::capture(async {
            raw::select_all(sql).run().on(db).await.unwrap();
        })
        .await;
        seen.statements.len()
    };
    check(
        "L627",
        &count("select 'pg_catalog.pg_class'::regclass").await,
    );
    check(
        "L630",
        &count("select 'pg_catalog.pg_class'::regclass").await,
    );
    check("L633", &count("SELECT NULL::anyarray").await);
}
