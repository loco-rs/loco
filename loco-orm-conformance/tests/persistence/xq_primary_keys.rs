//! `primary_keys_test.rb` rows (D3610): `Unsaved::primary_key_values_present` (Rails
//! `primary_key_values_present?`), and an `id` column that is not the key in `inspect`.
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::xq::NonPrimaryKey;
use loco_orm_conformance::models::{CpkBook, Topic};
use loco_orm_conformance::oracle::{check_held, check_match};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn primary_keys__test_primary_key_values_present() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let with_id = Topic::new()
        .set(Topic::id, Id::new(1))
        .new_record(&tx)
        .await
        .unwrap();
    check_held(
        "L275",
        &["assert_predicate"],
        with_id.primary_key_values_present(),
    );
    let bare = Topic::new().new_record(&tx).await.unwrap();
    check_held(
        "L277",
        &["refute_predicate"],
        !bare.primary_key_values_present(),
    );
    let titled = Topic::new()
        .set(Topic::title, Some("Topic A".to_owned()))
        .new_record(&tx)
        .await
        .unwrap();
    check_held(
        "L278",
        &["refute_predicate"],
        !titled.primary_key_values_present(),
    );
}

#[tokio::test]
async fn primary_keys__test_primary_key_values_present_for_a_composite_pk_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let present = |b: loco_orm::write::Unsaved<CpkBook>| b.primary_key_values_present();
    // `Cpk::Book.new(id: [1, 1])`
    let b = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 1)
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L505", &["assert_predicate"], present(b));
    // `Cpk::Book.new`
    let b = CpkBook::new().new_record(&tx).await.unwrap();
    check_held("L507", &["refute_predicate"], !present(b));
    // `Cpk::Book.new(author_id: 1)`
    let b = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L508", &["refute_predicate"], !present(b));
    // `Cpk::Book.new(id: [nil, 1])`
    let b = CpkBook::new()
        .set(CpkBook::id, 1)
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L509", &["refute_predicate"], !present(b));
    // `Cpk::Book.new(title: "Book A")`
    let b = CpkBook::new()
        .set(CpkBook::title, Some("Book A".to_owned()))
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L510", &["refute_predicate"], !present(b));
    // `Cpk::Book.new(author_id: 1, title: "Book A")`
    let b = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::title, Some("Book A".to_owned()))
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L511", &["refute_predicate"], !present(b));
}

#[tokio::test]
async fn primary_keys__test_id_column_that_is_not_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    NonPrimaryKey::new()
        .set(NonPrimaryKey::id, Some(100))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let actual = NonPrimaryKey::filter(NonPrimaryKey::id.eq(100))
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_match(
        "L157",
        &actual.inspect(),
        "<NonPrimaryKey id: 100, created_at: \"",
    );
}
