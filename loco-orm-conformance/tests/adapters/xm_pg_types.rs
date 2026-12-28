//! `adapters/postgresql/{domain,ltree,full_text}_test.rb` (D3206): a domain column acts like its
//! base type; `ltree` and `tsvector` columns report their type and read and write their text.
use loco_orm::migrate::reflect::{DbColumn, DbColumnType};
use loco_orm::pg::{Ltree as LtreeValue, Tsvector as TsvectorValue};
use loco_orm::raw;
use loco_orm::types::cast::decimal;
use loco_orm::Decimal;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{is_binary, Sym};
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn column(cx: &Cx, table: &str, name: &str) -> DbColumn {
    let cols = cx.db().schema().columns(table).await.unwrap();
    cols.into_iter().find(|c| c.name == name).unwrap()
}

// ---- domain_test.rb -----------------------------------------------------------------------

#[model(table_name = "postgresql_domains")]
pub struct PostgresqlDomain {
    pub id: Id<PostgresqlDomain>,
    pub price: Option<Decimal>,
}

async fn domain_setup(cx: &Cx) {
    raw::execute("CREATE DOMAIN custom_money AS numeric(8,2)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute("CREATE TABLE postgresql_domains (id bigserial PRIMARY KEY, price custom_money)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__domain__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    domain_setup(&cx).await;
    let c = column(&cx, "postgresql_domains", "price").await;
    check("L31", &Sym::new(rails_type(c.ty)));
    check("L32", &c.sql_type);
    check("L33", &!c.array);
    check("L36", &!is_binary::<PostgresqlDomain>("price"));
}

#[tokio::test]
async fn adapters__postgresql__domain__test_domain_acts_like_basetype() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    domain_setup(&cx).await;
    // `create price: ""`: the text is cast as the column casts it.
    PostgresqlDomain::new()
        .set(PostgresqlDomain::price, decimal(""))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = PostgresqlDomain::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L42", &record.price);
    let record = record
        .change()
        .set(PostgresqlDomain::price, decimal("34.15"))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let record = record.reload().on(cx.db()).await.unwrap();
    check("L47", &record.price);
}

// ---- ltree_test.rb ------------------------------------------------------------------------

#[model(table_name = "ltrees")]
pub struct Ltree {
    pub id: Id<Ltree>,
    pub path: Option<LtreeValue>,
}

async fn ltree_setup(cx: &Cx) {
    raw::execute("CREATE EXTENSION IF NOT EXISTS ltree")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute("CREATE TABLE ltrees (id bigserial PRIMARY KEY, path ltree)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__ltree__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    ltree_setup(&cx).await;
    let c = column(&cx, "ltrees", "path").await;
    check("L28", &Sym::new(&c.rails_type()));
    check("L29", &c.sql_type);
    check("L30", &!c.array);
    check("L33", &!is_binary::<Ltree>("path"));
}

#[tokio::test]
async fn adapters__postgresql__ltree__test_write() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    ltree_setup(&cx).await;
    let saved = Ltree::new()
        .set(Ltree::path, LtreeValue::parse("1.2.3.4").unwrap())
        .create()
        .on(cx.db())
        .await;
    // `assert ltree.save!`
    check("L38", &saved.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__ltree__test_select() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    ltree_setup(&cx).await;
    raw::execute("INSERT INTO ltrees (path) VALUES ('1.2.3')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let ltree = Ltree::query().first().on(cx.db()).await.unwrap().unwrap();
    check("L44", &ltree.path.map(|p| p.as_str().to_owned()));
}

// ---- full_text_test.rb --------------------------------------------------------------------

#[model(table_name = "tsvectors")]
pub struct Tsvector {
    pub id: Id<Tsvector>,
    pub text_vector: Option<TsvectorValue>,
}

async fn tsvector_setup(cx: &Cx) {
    raw::execute("CREATE TABLE tsvectors (id bigserial PRIMARY KEY, text_vector tsvector)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__full_text__test_tsvector_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    tsvector_setup(&cx).await;
    let c = column(&cx, "tsvectors", "text_vector").await;
    check("L23", &Sym::new(&c.rails_type()));
    check("L24", &c.sql_type);
    check("L25", &!c.array);
    check("L28", &!is_binary::<Tsvector>("text_vector"));
}

#[tokio::test]
async fn adapters__postgresql__full_text__test_update_tsvector() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    tsvector_setup(&cx).await;
    let made = Tsvector::new()
        .set(Tsvector::text_vector, TsvectorValue::new("'text' 'vector'"))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let first = Tsvector::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L34", &first.text_vector.as_ref().map(|t| t.0.clone()));
    let _ = made;
    let first = first
        .change()
        .set(
            Tsvector::text_vector,
            TsvectorValue::new("'new' 'text' 'vector'"),
        )
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let reloaded = first.reload().on(cx.db()).await;
    check_held("L38", &["assert"], reloaded.is_ok());
    check(
        "L39",
        &reloaded.unwrap().text_vector.as_ref().map(|t| t.0.clone()),
    );
}
