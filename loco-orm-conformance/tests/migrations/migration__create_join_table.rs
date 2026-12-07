//! `migration/create_join_table_test.rb`.
//!
//! `connection.create_join_table :artists, :musics` is `Schema::create_join_table`
//! on a scratch database (`mig::Mig`); `connection.columns` / `indexes` /
//! `table_exists?` are the raw catalog reads in `catalog.rs`. loco-orm's join table
//! has two `bigint NOT NULL` columns, as Rails'. `table_name:` and
//! `column_options:` are `Schema::join_table(a, b).table_name(..).columns(|c| ..)`,
//! then `.create(..)` / `.drop(..)`; `drop_join_table` is `Schema::drop_join_table`.
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::Dialect;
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

async fn drop(m: &mut Mig, a: &'static str, b: &'static str) {
    m.apply(move |s| s.drop_join_table(a, b, |_| {}))
        .await
        .unwrap_or_else(|e| panic!("drop_join_table: {e}"));
}

/// `create_join_table :artists, :musics, table_name: :catalog`.
async fn create_catalog(m: &mut Mig) {
    m.apply(|s| {
        s.join_table("artists", "musics")
            .table_name("catalog")
            .create(|_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
}

/// `column_options: { null: true }`.
async fn create_nullable(m: &mut Mig) {
    m.apply(|s| {
        s.join_table("artists", "musics")
            .columns(|c| {
                c.null();
            })
            .create(|_| {});
    })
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
    drop(&mut m, "artists", "musics").await;
    check("L98", &m.catalog().table_exists("artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_strings() {
    let mut m = Mig::new().await;
    create(&mut m, "artists", "musics").await;
    drop(&mut m, "artists", "musics").await;
    check("L105", &m.catalog().table_exists("artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_the_proper_order() {
    let mut m = Mig::new().await;
    create(&mut m, "videos", "musics").await;
    drop(&mut m, "videos", "musics").await;
    check("L112", &m.catalog().table_exists("musics_videos").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_the_table_name() {
    let mut m = Mig::new().await;
    create_catalog(&mut m).await;
    check("L54", &sorted_names(&mut m, "catalog").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_the_table_name_as_string() {
    let mut m = Mig::new().await;
    // Rails' `table_name: "catalog"` and `table_name: :catalog` are the same call.
    create_catalog(&mut m).await;
    check("L60", &sorted_names(&mut m, "catalog").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_column_options() {
    let mut m = Mig::new().await;
    create_nullable(&mut m).await;
    let nulls: Vec<bool> = m
        .catalog()
        .columns("artists_musics")
        .await
        .iter()
        .map(|c| c.null)
        .collect();
    check("L66", &nulls);
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_respects_reference_key_type() {
    // On SQLite loco-orm declares a `bigint` key `bigint`; Rails declares `integer`
    // (both are SQLite's 64-bit INTEGER). The three columns do share one type.
    if known_gap(Dialect::Sqlite, "sqlite-bigint-declared-type") {
        return;
    }
    let mut m = Mig::new().await;
    // `t.references :video` adds no foreign key in Rails.
    m.apply(|s| {
        s.create_join_table("artists", "musics", |t| {
            t.references("video_id", "videos").foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
    let mut columns = m.catalog().columns("artists_musics").await;
    columns.sort_by(|a, b| a.name.cmp(&b.name));
    let sql_type = |at: usize| columns.get(at).map(|c| c.sql_type.clone());
    // `assert_equal video_id.sql_type, artist_id.sql_type` (and `music_id`).
    check("L90", &sql_type(0));
    check("L91", &sql_type(1));
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_the_table_name() {
    let mut m = Mig::new().await;
    create_catalog(&mut m).await;
    m.apply(|s| {
        s.join_table("artists", "musics")
            .table_name("catalog")
            .drop(|_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("drop_join_table: {e}"));
    check("L119", &m.catalog().table_exists("catalog").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_the_table_name_as_string() {
    let mut m = Mig::new().await;
    create_catalog(&mut m).await;
    m.apply(|s| {
        s.join_table("artists", "musics")
            .table_name("catalog")
            .drop(|_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("drop_join_table: {e}"));
    check("L126", &m.catalog().table_exists("catalog").await);
}

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_column_options() {
    let mut m = Mig::new().await;
    create_nullable(&mut m).await;
    m.apply(|s| {
        s.join_table("artists", "musics")
            .columns(|c| {
                c.null();
            })
            .drop(|_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("drop_join_table: {e}"));
    check("L140", &m.catalog().table_exists("artists_musics").await);
}

#[tokio::test]
async fn migration__create_join_table__test_create_and_drop_join_table_with_common_prefix() {
    let mut m = Mig::new().await;
    create(&mut m, "audio_artists", "audio_musics").await;
    check(
        "L146",
        &m.catalog().table_exists("audio_artists_musics").await,
    );
    drop(&mut m, "audio_artists", "audio_musics").await;
    check(
        "L149",
        &m.catalog().table_exists("audio_artists_musics").await,
    );
}

#[tokio::test]
async fn migration__create_join_table__test_create_join_table_with_uuid() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.join_table("artists", "musics")
            .columns(|c| {
                c.uuid();
            })
            .create(|_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
    // `columns.map(&:type)`: the PostgreSQL type `uuid` is Rails' `:uuid`.
    let types: Vec<Sym> = m
        .catalog()
        .columns("artists_musics")
        .await
        .iter()
        .map(|c| Sym::new(&c.sql_type))
        .collect();
    check("L156", &types);
}

// ---- `drop_join_table(.., if_exists: true)` (D229) ---------------------------------------

#[tokio::test]
async fn migration__create_join_table__test_drop_join_table_with_drop_table_options() {
    let mut m = Mig::new().await;
    check("L130", &m.catalog().table_exists("artists_musics").await);
    m.apply(|s| s.join_table("artists", "musics").if_exists().drop(|_| {}))
        .await
        .unwrap_or_else(|e| panic!("drop_join_table if_exists: {e}"));
    // `assert_nothing_raised` records PostgreSQL's opaque `PG::Result`, and on SQLite the
    // table name `drop_table` was given.
    let gone = !m.catalog().table_exists("artists_musics").await;
    let returned = if gone {
        serde_json::json!([Sym::new("artists_musics").ser()])
    } else {
        serde_json::json!({ "__effect_missing": true })
    };
    check("L131", &returned);
}
