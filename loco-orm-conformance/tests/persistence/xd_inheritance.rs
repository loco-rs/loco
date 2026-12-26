//! `inheritance_test.rb`, rows that were `na` (SPRINT, XD): a discriminator column with a custom
//! type (`omg_<path>`) is the stored name of each kind.
use loco_orm_conformance::ar::assoc::xd::{
    XdEmpire, XdOmgCompany, XdOmgKind, XdOmgSponsor, XdOmgSponsorable, XdOmgSponsorableRecord,
    XdStartup,
};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// The class name Rails shows for a kind (`InheritanceAttributeMappingTest::Startup`).
#[allow(
    clippy::single_option_map,
    reason = "mirrors Rails' nil-able kind argument"
)]
fn class_name(kind: Option<XdOmgKind>) -> Option<&'static str> {
    kind.map(|kind| match kind {
        XdOmgKind::Startup => "InheritanceAttributeMappingTest::Startup",
        XdOmgKind::Empire => "InheritanceAttributeMappingTest::Empire",
    })
}

async fn stored_rows(tx: &Transaction<'_>) -> Vec<(String, String)> {
    let mut rows = loco_orm::raw::query::<(String, String)>("SELECT name, type FROM companies")
        .all()
        .on(tx)
        .await
        .unwrap();
    rows.sort();
    rows
}

async fn class_rows(tx: &Transaction<'_>) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = XdOmgCompany::query()
        .all()
        .on(tx)
        .await
        .unwrap()
        .into_iter()
        .map(|company| {
            (
                company.name.unwrap_or_default(),
                class_name(company.type_).unwrap_or_default().to_owned(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[tokio::test]
async fn inheritance__test_sti_with_custom_type() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    XdStartup::new()
        .set(XdStartup::name, "a Startup")
        .set(XdStartup::type_, XdOmgKind::Startup)
        .create()
        .on(&tx)
        .await
        .unwrap();
    XdEmpire::new()
        .set(XdEmpire::name, "an Empire")
        .set(XdEmpire::type_, XdOmgKind::Empire)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L648", &stored_rows(&tx).await);
    check("L650", &class_rows(&tx).await);
    // `startup.becomes! Empire; startup.save!`
    let startup = XdStartup::query().first().on(&tx).await.unwrap().unwrap();
    startup
        .becomes_as_changes::<XdEmpire>()
        .unwrap()
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L657", &stored_rows(&tx).await);
    check("L660", &class_rows(&tx).await);
}

#[tokio::test]
async fn inheritance__test_polymorphic_associations_custom_type() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let startup = XdStartup::new()
        .set(XdStartup::name, "a Startup")
        .set(XdStartup::type_, XdOmgKind::Startup)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let sponsor = XdOmgSponsor::new()
        .set(
            XdOmgSponsor::sponsorable,
            XdOmgSponsorable::XdStartup(startup.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let types = loco_orm::raw::query::<(String,)>("SELECT sponsorable_type FROM sponsors")
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L668", &types.into_iter().map(|(t,)| t).collect::<Vec<_>>());
    let loaded = XdOmgSponsor::query()
        .includes(XdOmgSponsor::sponsorable)
        .filter(XdOmgSponsor::id.eq(sponsor.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The record is the startup itself: its class, id and attributes.
    let same = match loaded.sponsorable() {
        Some(XdOmgSponsorableRecord::XdStartup(found)) => {
            found.id == startup.id && found.type_ == startup.type_ && found.name == startup.name
        }
        None => false,
    };
    check_held("L671", &["assert_equal"], same);
}
