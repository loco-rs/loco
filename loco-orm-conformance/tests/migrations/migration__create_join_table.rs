//! `migration/create_join_table_test.rb`.
//!
//! `connection.create_join_table :artists, :musics` is `Schema::create_join_table`
//! on a scratch database (`mig::Mig`); `connection.columns` / `indexes` /
//! `table_exists?` are the raw catalog reads in `catalog.rs`. loco-orm's join table
//! has two `bigint NOT NULL` columns, as Rails'. It has no `table_name:` or
//! `column_options:` option and no `drop_join_table`, so the rows that need them are
//! gaps (`research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

/// `connection.columns(table).map(&:name).sort`.
async fn sorted_names(m: &mut Mig, table: &str) -> Vec<String> {
    let mut names = m.catalog().column_names(table).await;
    names.sort();
    names
}

async fn create(m: &mut Mig, a: &'static str, b: &'static str) {
    m.apply(move |s| s.create_join_table(a, b, |_| {}))
        .await
        .unwrap_or_else(|e| panic!("create_join_table: {e}"));
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    check("L24", &sorted_names(&mut m, "artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_set_not_null_by_default() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    let nulls: Vec<bool> = m
        .catalog()
        .columns("artists_musics")
        .await
        .iter()
        .map(|c| c.null)
        .collect();
    check("L30", &nulls);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_strings() {
    let mut m = Mig::new().await;
    // Names are strings in loco-orm; Rails' symbol and string are the same call.
    create(&mut m, "artists", "musics").await;
    check("L36", &sorted_names(&mut m, "artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_symbol_and_string() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    check("L42", &sorted_names(&mut m, "artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_the_proper_order() {
    let mut m = Mig::new().await;
    create(&mut m, "videos", "musics").await;
    check("L48", &sorted_names(&mut m, "musics_videos").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_without_indexes() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    // `assert_predicate indexes, :blank?`
    check(
        "L72",
        &m.catalog().indexes("artists_musics").await.is_empty(),
    );
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_index() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_join_table("artists", "musics", |t| {
            t.index(["artist_id", "music_id"]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
    let columns: Vec<Vec<String>> = m
        .catalog()
        .indexes("artists_musics")
        .await
        .into_iter()
        .map(|i| i.columns)
        .collect();
    check("L80", &columns);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    // No `drop_join_table`: the join table is dropped by its name.
    m.apply(|s| s.drop_table("artists_musics"))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check("L98", &m.catalog().table_exists("artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_strings() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    m.apply(|s| s.drop_table("artists_musics"))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check("L105", &m.catalog().table_exists("artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_the_proper_order() {
    let mut m = Mig::new().await;
    create(&mut m, "videos", "musics").await;
    m.apply(|s| s.drop_table("musics_videos"))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check("L112", &m.catalog().table_exists("musics_videos").await);
}
