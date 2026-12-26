//! `extended_deterministic_queries_test.rb`. A query over a deterministic column spells the stored forms of the
//! value (`Encrypted::candidates`): the encrypted form, the previous schemes, and clear text where the scheme
//! supports it.
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

use super::models::*;

/// `Model.find_by(name: "Dune")` (core) and `Model.where("id > 0").find_by(name: "Dune")` (relation).
macro_rules! finds {
    ($model:ident, $scheme:ty, $tx:expr, $name:expr) => {{
        let cands = || $model::name.in_list(Encrypted::<$scheme>::candidates($name));
        let core = $model::find_by(cands()).on($tx).await.unwrap();
        let relation = $model::filter($model::id.gt(Id::new(0)))
            .find_by(cands())
            .on($tx)
            .await
            .unwrap();
        (core.map(|b| b.id), relation.map(|b| b.id))
    }};
}

async fn unencrypted_book(tx: &Transaction<'_>, name: &str) {
    BookDisk::new()
        .set(BookDisk::name, Some(name.to_owned()))
        .create()
        .on(tx)
        .await
        .unwrap();
}

async fn encrypted_book(tx: &Transaction<'_>, name: &str) {
    EncBook::new()
        .set(EncBook::name, Some(Encrypted::new(name)))
        .create()
        .on(tx)
        .await
        .unwrap();
}

fn assert_found(
    core_key: &str,
    relation_key: &str,
    (core, relation): (Option<impl Sized>, Option<impl Sized>),
) {
    check_held(core_key, &["assert"], core.is_some());
    check_held(relation_key, &["assert"], relation.is_some());
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_finds_records_when_data_is_unencrypted() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    unencrypted_book(&tx, "Dune").await;
    assert_found("L14", "L15", finds!(EncBook, Det, &tx, "Dune"));
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_finds_records_when_data_is_encrypted() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    encrypted_book(&tx, "Dune").await;
    assert_found("L20", "L21", finds!(EncBook, Det, &tx, "Dune"));
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_works_well_with_downcased_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    DowncaseBook::new()
        .set(DowncaseBook::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (core, _) = finds!(DowncaseBook, DetDown, &tx, "DUNE");
    check_held("L26", &["assert"], core.is_some());
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_works_well_with_string_attribute_names() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    unencrypted_book(&tx, "Dune").await;
    let (core, _) = finds!(EncBook, Det, &tx, "Dune");
    check_held("L31", &["assert"], core.is_some());
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_find_or_create_by_works() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for line in ["L36", "L39"] {
        let cond = EncBook::name.in_list(Encrypted::<Det>::candidates("Dune"));
        EncBook::query()
            .find_or_create_by(
                cond,
                EncBook::new().set(EncBook::name, Some(Encrypted::new("Dune"))),
            )
            .on(&tx)
            .await
            .unwrap();
        let (core, _) = finds!(EncBook, Det, &tx, "Dune");
        check_held(line, &["assert"], core.is_some());
    }
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_does_not_mutate_arguments() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let cands = Encrypted::<Det>::candidates("Dune");
    let built = EncBook::query()
        .find_or_initialize_by(
            EncBook::name.in_list(cands),
            EncBook::new().set(EncBook::name, Some(Encrypted::new("Dune"))),
        )
        .on(&tx)
        .await
        .unwrap();
    check("L45", &built.get(EncBook::name).map(|n| n.0));
    unchecked(
        "L46",
        &["assert_equal"],
        "the arguments are typed values the call takes ownership of: it cannot reach the caller's",
    );
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_where_first_or_create_works() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    EncBook::filter(EncBook::name.eq(Encrypted::new("Dune")))
        .first_or_create(EncBook::new())
        .on(&tx)
        .await
        .unwrap();
    let exists = EncBook::filter(EncBook::name.in_list(Encrypted::<Det>::candidates("Dune")))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L51", &exists);
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_exists_works() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    encrypted_book(&tx, "Dune").await;
    let exists = EncBook::filter(EncBook::name.in_list(Encrypted::<Det>::candidates("Dune")))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L56", &exists);
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_out_at_the_attribute_level_cannot_find_unencrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    unencrypted_book(&tx, "Dune").await;
    let (core, relation) = finds!(OptOutBook, OptOut, &tx, "Dune");
    check("L61", &core.map(|id| *id.get()));
    check("L62", &relation.map(|id| *id.get()));
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_out_at_the_attribute_level_can_find_encrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    encrypted_book(&tx, "Dune").await;
    assert_found("L67", "L68", finds!(OptOutBook, OptOut, &tx, "Dune"));
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_in_at_the_attribute_level_can_find_unencrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    unencrypted_book(&tx, "Dune").await;
    assert_found(
        "L73",
        "L74",
        finds!(OptInLenientBook, OptInLenient, &tx, "Dune"),
    );
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_is_opted_in_at_the_attribute_level_can_find_encrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    encrypted_book(&tx, "Dune").await;
    assert_found(
        "L79",
        "L80",
        finds!(OptInLenientBook, OptInLenient, &tx, "Dune"),
    );
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_config_is_disabled_but_support_unencrypted_data_is_opted_in_at_an_attribute_level_can_find_unencrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    unencrypted_book(&tx, "Dune").await;
    assert_found("L86", "L87", finds!(OptInBook, OptIn, &tx, "Dune"));
}

#[tokio::test]
async fn encryption__extended_deterministic_queries__test_if_support_unencrypted_data_config_is_disabled_but_support_unencrypted_data_is_opted_in_at_an_attribute_level_can_find_encrypted_data(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    encrypted_book(&tx, "Dune").await;
    assert_found("L94", "L95", finds!(OptInBook, OptIn, &tx, "Dune"));
}
