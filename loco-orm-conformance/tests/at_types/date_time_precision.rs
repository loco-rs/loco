//! `date_time_precision_test.rb`.
use loco_orm::migrate::DumpOptions;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn date_time_precision__test_schema_dump_with_default_precision_is_not_dumped() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(6);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let out = m.db().dump_schema(&DumpOptions::new().only(&["foos"])).await.unwrap().render();
    eprintln!("{out}");
    check_match("L235", &out, "x");
}
