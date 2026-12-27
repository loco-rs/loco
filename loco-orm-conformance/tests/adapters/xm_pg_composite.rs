//! `adapters/postgresql/composite_test.rb` (D3212): a composite column read without a registered
//! type is its record text (and the schema read warns that it is treated as a string); with a
//! registered type (`Composite<FullAddressType>`) it is the typed value.
use super::xm_pg_support::captured_warnings;
use loco_orm::migrate::reflect::{DbColumn, DbColumnType};
use loco_orm::pg::{composite_text, Composite, CompositeType};
use loco_orm::raw;
use loco_orm_conformance::mig::{is_binary, Sym};
use loco_orm_conformance::oracle::{check_match, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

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
/// The registered case (`FullAddressType`).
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

/// `PostgresqlCompositeBehavior#setup`.
async fn setup(cx: &Cx) {
    raw::execute("CREATE TYPE full_address AS (city VARCHAR(90), street VARCHAR(90))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE postgresql_composites (id bigserial PRIMARY KEY, address full_address)",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

async fn column(cx: &Cx) -> DbColumn {
    let cols = cx
        .db()
        .schema()
        .columns("postgresql_composites")
        .await
        .unwrap();
    cols.into_iter().find(|c| c.name == "address").unwrap()
}

/// `ensure_warning_is_issued`: reading the columns warns about the unknown type.
async fn warned(cx: &Cx) -> (DbColumn, String) {
    let (c, text) = captured_warnings(column(cx)).await;
    (c, text)
}

const WARNING: &str =
    r"unknown OID \d+: failed to recognize type of 'address'\. It will be treated as String\.";

#[tokio::test]
async fn adapters__postgresql__composite__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let (c, warning) = warned(&cx).await;
    check_match("L78", &warning, WARNING);
    // An unregistered composite has no cast type: `column.type` is nil.
    let ty = (c.ty != DbColumnType::Other || c.pg_kind().is_some()).then(|| Sym::new(&c.sql_type));
    check("L52", &ty);
    check("L53", &c.sql_type);
    check("L54", &!c.array);
    check("L57", &!is_binary::<PlainAddress>("address"));
}

#[tokio::test]
async fn adapters__postgresql__composite__test_composite_mapping() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let (_, warning) = warned(&cx).await;
    check_match("L78", &warning, WARNING);
    raw::execute("INSERT INTO postgresql_composites VALUES (1, ROW('Paris', 'Champs-Élysées'))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let composite = PlainAddress::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L65", &composite.address.as_ref().map(|a| a.0.clone()));
    let composite = composite
        .change()
        .set(
            PlainAddress::address,
            Composite(String::from("(Paris,Rue Basse)")),
        )
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let composite = composite.reload().on(cx.db()).await.unwrap();
    check("L70", &composite.address.as_ref().map(|a| a.0.clone()));
}

#[tokio::test]
async fn adapters__postgresql__composite__test_column_2() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let c = column(&cx).await;
    // `register_type "full_address", FullAddressType.new`: Rails' column then has the registered type.
    unchecked(
        "L114",
        &["assert_equal"],
        "a composite type is given by the model's field, so a column read from the catalog has only its SQL type",
    );
    check("L115", &c.sql_type);
    check("L116", &!c.array);
    check("L119", &!is_binary::<TypedAddress>("address"));
}

#[tokio::test]
async fn adapters__postgresql__composite__test_composite_mapping_2() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("INSERT INTO postgresql_composites VALUES (1, ROW('Paris', 'Champs-Élysées'))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let composite = TypedAddress::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    let address = composite.address.as_ref().map(|a| a.0.clone()).unwrap();
    check("L125", &address.city);
    check("L126", &address.street);
    let composite = composite
        .change()
        .set(
            TypedAddress::address,
            Composite(FullAddress {
                city: "Paris".into(),
                street: "Rue Basse".into(),
            }),
        )
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let composite = composite.reload().on(cx.db()).await.unwrap();
    let address = composite.address.as_ref().map(|a| a.0.clone()).unwrap();
    check("L131", &address.city);
    check("L132", &address.street);
}
