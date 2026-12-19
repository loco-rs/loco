//! `has_and_belongs_to_many` over a join table in a non-public schema
//! (`test_habtm_table_name_with_schema`): `music.albums_songs`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ea_music.songs")]
#[has_and_belongs_to_many(
    albums: Album,
    join_table = "ea_music.albums_songs",
    foreign_key = "song_id",
    association_foreign_key = "album_id"
)]
pub struct Song {
    pub id: Id<Song>,
}

#[model(table_name = "ea_music.albums")]
#[has_and_belongs_to_many(
    songs: Song,
    join_table = "ea_music.albums_songs",
    foreign_key = "album_id",
    association_foreign_key = "song_id"
)]
pub struct Album {
    pub id: Id<Album>,
    pub deleted: Option<bool>,
}

#[tokio::test]
async fn habtm_join_table_in_a_schema() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_habtm_schema: ORM_PG_URL is not set; skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP SCHEMA IF EXISTS ea_music CASCADE")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE SCHEMA ea_music").run().on(&db).await?;
    for ddl in [
        "CREATE TABLE ea_music.albums (id serial primary key, deleted boolean default false)",
        "CREATE TABLE ea_music.songs (id serial primary key)",
        "CREATE TABLE ea_music.albums_songs (album_id integer, song_id integer)",
    ] {
        raw::execute(ddl).run().on(&db).await?;
    }

    let song = Song::new().create().on(&db).await?;
    let album = song
        .assoc(Song::albums)
        .create(Album::new())
        .on(&db)
        .await?;
    assert!(song.assoc(Song::albums).contains(&album).on(&db).await?);
    assert_eq!(
        song.assoc(Song::albums).ids().on(&db).await?,
        vec![album.id]
    );
    // The other side reads the same join row.
    let other = Album::query()
        .filter(Album::id.eq(album.id))
        .sole()
        .on(&db)
        .await?;
    assert!(other.assoc(Album::songs).contains(&song).on(&db).await?);
    assert_eq!(other.related(Album::songs).count().on(&db).await?, 1);
    // The join row landed in the schema's table.
    let n: (i64,) = raw::query("SELECT count(*) FROM ea_music.albums_songs")
        .one()
        .on(&db)
        .await?;
    assert_eq!(n.0, 1);

    assert_eq!(song.assoc(Song::albums).delete(&album).on(&db).await?, 1);
    assert_eq!(song.related(Song::albums).count().on(&db).await?, 0);

    raw::execute("DROP SCHEMA ea_music CASCADE")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
