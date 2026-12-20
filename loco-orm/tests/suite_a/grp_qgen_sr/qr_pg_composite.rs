//! Rails `adapters/postgresql/composite_test.rb` (bucket pg-composite, D1057).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{ColType, Migrations, Migrator};
use loco_orm::pg::{composite_text, Composite, CompositeType};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{LogicalType, SqlType};

use super::common;
use common::UpOnly;

/// The unregistered case: the type is read as its record text.
pub struct AsText;
impl CompositeType for AsText {
    const NAME: &'static str = "full_address";
    type Value = String;
    fn dump(v: &String) -> String {
        v.clone()
    }
    fn load(f: &[Option<String>]) -> Result<String, String> {
        Ok(composite_text(f))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullAddress {
    pub city: String,
    pub street: String,
}
/// The registered case (Rails `FullAddressType`).
pub struct FullAddressType;
impl CompositeType for FullAddressType {
    const NAME: &'static str = "full_address";
    type Value = FullAddress;
    fn dump(v: &FullAddress) -> String {
        composite_text(&[Some(v.city.clone()), Some(v.street.clone())])
    }
    fn load(f: &[Option<String>]) -> Result<FullAddress, String> {
        match f {
            [Some(city), Some(street)] => Ok(FullAddress {
                city: city.clone(),
                street: street.clone(),
            }),
            _ => Err("not a full_address".into()),
        }
    }
}

#[model(table_name = "postgresql_composites")]
pub struct PlainAddress {
    pub id: Id<PlainAddress>,
    pub address: Option<Composite<AsText>>,
}
#[model(table_name = "postgresql_composites")]
pub struct TypedAddress {
    pub id: Id<TypedAddress>,
    pub address: Option<Composite<FullAddressType>>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_type(
                    "full_address",
                    [
                        ("city", ColType::String(Some(90))),
                        ("street", ColType::String(Some(90))),
                    ],
                );
                s.create_table("postgresql_composites", |t| {
                    t.id();
                    t.composite("address", "full_address").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

async fn sql_type(db: &Db) -> String {
    let (ty,): (String,) = raw::query::<(String,)>(
        "SELECT udt_name FROM information_schema.columns WHERE table_name = \
         'postgresql_composites' AND column_name = 'address' AND table_schema = current_schema()",
    )
    .one()
    .on(db)
    .await
    .unwrap();
    ty
}

#[tokio::test]
async fn adapters__postgresql__composite__test_column() {
    let Some(db) = setup("qr_comp_a").await else {
        return;
    };
    assert_eq!(sql_type(&db).await, "full_address");
}

#[tokio::test]
async fn adapters__postgresql__composite__test_composite_mapping() {
    let Some(db) = setup("qr_comp_b").await else {
        return;
    };
    raw::execute(
        "INSERT INTO postgresql_composites (address) VALUES (ROW('Paris', 'Champs-Élysées'))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let r = PlainAddress::query()
        .all_rows()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.address.as_ref().unwrap().0, "(Paris,Champs-Élysées)");
    PlainAddress::query()
        .all_rows()
        .change()
        .set(
            PlainAddress::address,
            Composite(String::from("(Paris,Rue Basse)")),
        )
        .update_all()
        .on(&db)
        .await
        .unwrap();
    let r = PlainAddress::find(Id::new(1)).on(&db).await.unwrap();
    assert_eq!(r.address.unwrap().0, "(Paris,\"Rue Basse\")");
}

#[tokio::test]
async fn adapters__postgresql__composite__test_column_2() {
    let Some(db) = setup("qr_comp_c").await else {
        return;
    };
    assert_eq!(sql_type(&db).await, "full_address");
    assert_eq!(
        <Composite<FullAddressType> as SqlType>::LOGICAL,
        LogicalType::Pg(loco_orm::pg::PgKind::Composite("full_address"))
    );
}

#[tokio::test]
async fn adapters__postgresql__composite__test_composite_mapping_2() {
    let Some(db) = setup("qr_comp_d").await else {
        return;
    };
    raw::execute(
        "INSERT INTO postgresql_composites (address) VALUES (ROW('Paris', 'Champs-Élysées'))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let r = TypedAddress::query()
        .all_rows()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    let a = r.address.clone().unwrap().0;
    assert_eq!(
        (a.city.as_str(), a.street.as_str()),
        ("Paris", "Champs-Élysées")
    );
    TypedAddress::query()
        .all_rows()
        .change()
        .set(
            TypedAddress::address,
            Composite(FullAddress {
                city: "Paris".into(),
                street: "Rue Basse".into(),
            }),
        )
        .update_all()
        .on(&db)
        .await
        .unwrap();
    let r = TypedAddress::find(Id::new(1)).on(&db).await.unwrap();
    let a = r.address.unwrap().0;
    assert_eq!((a.city.as_str(), a.street.as_str()), ("Paris", "Rue Basse"));
}

#[tokio::test]
async fn create_type_is_reversible_and_pg_only() {
    if let Some(db) = common::pg("qr_ct_down").await {
        let m = || {
            Migrations::new().add(
                1,
                "m",
                common::F(|s: &mut loco_orm::migrate::Schema| {
                    s.create_type("pair_t", [("a", ColType::Integer)]);
                }),
            )
        };
        Migrator::new(&db, m()).up().await.unwrap();
        let q = "SELECT count(*) FROM pg_type WHERE typname = 'pair_t'";
        let n: (i64,) = raw::query::<(i64,)>(q).one().on(&db).await.unwrap();
        assert_eq!(n.0, 1);
        Migrator::new(&db, m()).down(1).await.unwrap();
        let n: (i64,) = raw::query::<(i64,)>(q).one().on(&db).await.unwrap();
        assert_eq!(n.0, 0);
    }
    let lite = common::sqlite().await;
    let r = Migrator::new(
        &lite,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| s.create_type("pair_t", [("a", ColType::Integer)])),
        ),
    )
    .up()
    .await;
    assert!(r.is_err());
}
