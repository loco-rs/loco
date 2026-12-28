//! `set_index_nested_attribute_errors` holds for the whole process, so it has a binary of its own.
#![allow(clippy::unwrap_used, reason = "test code")]

use loco_orm::prelude::*;

#[model]
#[has_many(tracks: Track, foreign_key = album_id, autosave)]
pub struct Album {
    pub id: Id<Album>,
    pub title: String,
}

#[model]
pub struct Track {
    pub id: Id<Track>,
    #[validate(presence)]
    pub name: String,
    pub album_id: Option<Id<Album>>,
}

#[test]
fn every_graph_indexes_its_errors() {
    let errors = || {
        Graph::create(Album::new().set(Album::title, "a"))
            .has_many(Album::tracks, Track::new().set(Track::name, "x"))
            .has_many(Album::tracks, Track::new().set(Track::name, ""))
            .validate()
            .unwrap_err()
    };
    assert!(!loco_orm::index_nested_attribute_errors());
    assert_eq!(errors().on_assoc(Album::tracks, Track::name).count(), 1);
    loco_orm::set_index_nested_attribute_errors(true);
    assert_eq!(errors().on_assoc(Album::tracks, Track::name).count(), 0);
    assert_eq!(
        errors().on_assoc_at(Album::tracks, 1, Track::name).count(),
        1
    );
    loco_orm::set_index_nested_attribute_errors(false);
}
