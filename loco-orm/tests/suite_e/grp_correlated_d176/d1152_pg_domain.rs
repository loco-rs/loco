//! PostgreSQL domains: `create_domain` / `drop_domain`, and a column of the domain
//! type reading and writing the base type's Rust value (Rails `domain_test.rb` shape).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{ColType, Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

#[model(table_name = "d1152_postgresql_domains")]
pub struct Domain {
    pub id: Id<Domain>,
    pub price: Option<Decimal>,
}

fn migrations() -> Migrations {
    Migrations::new().add(
        1,
        "m",
        common::F(|s: &mut loco_orm::migrate::Schema| {
            s.create_domain("custom_money", ColType::Decimal(Some((8, 2))));
            s.create_table("d1152_postgresql_domains", |t| {
                t.id();
                t.composite("price", "custom_money").null();
            });
        }),
    )
}

#[tokio::test]
async fn domain_column_acts_like_its_base_type_and_reverses() {
    let Some(db) = common::pg("d1152_domain").await else {
        return;
    };
    Migrator::new(&db, migrations()).up().await.unwrap();

    // test_column: the column is reported as the domain, reading as the base type.
    let (ty,): (String,) = raw::query::<(String,)>(
        "SELECT domain_name FROM information_schema.columns WHERE table_name = \
         'd1152_postgresql_domains' AND column_name = 'price' AND table_schema = current_schema()",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(ty, "custom_money");

    // test_domain_acts_like_basetype: a null reads as None, a decimal round-trips.
    let empty = Domain::new().create().on(&db).await.unwrap();
    assert_eq!(Domain::find(empty.id).on(&db).await.unwrap().price, None);
    let priced = Domain::new()
        .set(Domain::price, "34.15".parse::<Decimal>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Domain::find(priced.id).on(&db).await.unwrap().price,
        "34.15".parse::<Decimal>().ok()
    );

    // The domain keeps the base type's scale.
    let rounded = Domain::new()
        .set(Domain::price, "1.239".parse::<Decimal>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Domain::find(rounded.id).on(&db).await.unwrap().price,
        "1.24".parse::<Decimal>().ok()
    );

    // The inverse drops the domain (after its table).
    Migrator::new(&db, migrations()).down(1).await.unwrap();
    let (n,): (i64,) = raw::query::<(i64,)>(
        "SELECT count(*) FROM pg_type WHERE typname = 'custom_money' AND typnamespace = \
             current_schema()::regnamespace",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn create_domain_is_pg_only() {
    let lite = common::sqlite().await;
    let r = Migrator::new(
        &lite,
        Migrations::new().add(1, "m", UpOnly(|s| s.create_domain("d", ColType::Integer))),
    )
    .up()
    .await;
    assert!(r.is_err());
}
