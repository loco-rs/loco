//! `adapters/postgresql/postgresql_adapter_test.rb`, the type map rows (D2631): a type defined after the connection was
//! made, and an unrecognized type seen twice.
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reload_type_map_for_newly_defined_types() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.db().on_statement(loco_orm_conformance::sql::record);
    m.apply(|s| s.create_enum("feeling", ["good", "bad"]))
        .await
        .unwrap();
    // A select of the new type runs only the select: no type map reloading.
    let (result, sql) = capture(async {
        raw::select_all("SELECT 'good'::feeling")
            .run()
            .on(m.db())
            .await
            .unwrap()
    })
    .await;
    // `assert_instance_of OID::Enum, result.column_types["feeling"]` (L610) is not recorded.
    let named = result.declared_type("feeling") == Some(raw::CastType::Enum);
    check("L608#0", &named.then_some(sql.statements.len()));
    // Rails' `drop_enum` reads `pg_type` again into its type map. loco-orm has no such map: the driver looks a type up
    // when a statement meets it. A type made again is known to a new statement; one prepared with the old type fails.
    unchecked(
        "L615",
        &["assert_queries_match"],
        "there is no type map to reload, and a migration sends no statement for one",
    );
    m.apply(|s| s.drop_enum_if_exists("feeling", ["good", "bad"]))
        .await
        .unwrap();
    m.apply(|s| s.create_enum("feeling", ["good", "bad"]))
        .await
        .unwrap();
    let again = raw::select_all("SELECT 'bad'::feeling AS feeling")
        .run()
        .on(m.db());
    let again = again.await.unwrap().declared_type("feeling");
    check("L608#0", &usize::from(again == Some(raw::CastType::Enum)));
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
