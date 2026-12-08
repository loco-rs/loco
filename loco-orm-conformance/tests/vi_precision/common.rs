//! Helpers shared by the precision tests.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

/// `Foo.columns_hash[name]` of the `foos` table as the database has it.
pub async fn column(m: &Mig, name: &str) -> loco_orm::migrate::reflect::DbColumn {
    m.db()
        .schema()
        .column("foos", name)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `dump_table_schema("foos")`.
pub async fn dump_foos(m: &Mig) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["foos"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}
