//! Rows triaged to a known gap (D254); see `research/orm-eval/state/GAPS-PP.md`.
use loco_orm_conformance::prelude::*;

mod privatized {
    use loco_orm_conformance::prelude::*;

    /// `privatize("title=(value)")`: the field is private to this module.
    #[model(table_name = "topics")]
    pub struct PrivateTopic {
        pub id: Id<PrivateTopic>,
        title: Option<String>,
    }
}

/// `new(title: ..)` and `attributes = { title: .. }` refuse the private writer. The column constant of a private
/// field is public, so `.set` writes it from anywhere.
#[tokio::test]
async fn attribute_methods__test_bulk_updates_respect_access_control() {
    use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
    use privatized::PrivateTopic;

    if known_gap(OracleDialect::Sqlite, "private-column-setter")
        || known_gap(OracleDialect::Postgres, "private-column-setter")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let created = PrivateTopic::new()
        .set(PrivateTopic::title, "Rants about pants")
        .create()
        .on(&tx)
        .await;
    check_err("L1066", &created);
    let assigned = PrivateTopic::new()
        .create()
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(PrivateTopic::title, "Ants in pants")
        .update()
        .on(&tx)
        .await;
    check_err("L1067", &assigned);
}
