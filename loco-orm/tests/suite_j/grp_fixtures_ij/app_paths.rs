//! What an app's model files write: a model holding a polymorphic reference derives serde,
//! and a relation names its target by a path relative to the model's own module.

#![allow(clippy::unwrap_used)]

mod models {
    pub mod authors {
        use loco_orm::prelude::*;

        #[model(table_name = "apx_authors")]
        #[has_many(posts: super::posts::ApxPost, foreign_key = author_id)]
        pub struct ApxAuthor {
            pub id: Id<ApxAuthor>,
            pub name: String,
        }
    }

    pub mod posts {
        use loco_orm::prelude::*;

        #[model(table_name = "apx_posts")]
        #[belongs_to(author: super::authors::ApxAuthor, foreign_key = author_id)]
        pub struct ApxPost {
            pub id: Id<ApxPost>,
            pub author_id: Id<super::authors::ApxAuthor>,
            pub title: String,
        }
    }

    pub mod pictures {
        use super::authors::ApxAuthor;
        use super::posts::ApxPost;
        use loco_orm::prelude::*;

        #[model(table_name = "apx_pictures")]
        #[derive(serde::Serialize, serde::Deserialize)]
        pub struct ApxPicture {
            pub id: Id<ApxPicture>,
            #[polymorphic(ApxAuthor, ApxPost)]
            pub imageable: Imageable,
            pub name: String,
        }
    }

    pub mod uuid_keys {
        use loco_orm::prelude::*;

        #[model(table_name = "apx_uuid_docs")]
        pub struct ApxUuidDoc {
            #[primary_key]
            pub id: Uuid,
            pub title: String,
        }

        #[model(table_name = "apx_uuid_notes")]
        pub struct ApxUuidNote {
            #[primary_key]
            pub id: Uuid,
            #[polymorphic(ApxUuidDoc)]
            pub subject: UuidSubject,
        }
    }
}

use loco_orm::prelude::*;
use loco_orm::Dialect;
use models::authors::ApxAuthor;
use models::pictures::{ApxPicture, Imageable};
use models::posts::ApxPost;

#[test]
fn polymorphic_reference_round_trips_through_serde() {
    let key = Imageable::ApxPost(Id::from(7));
    let text = serde_json::to_string(&key).unwrap();
    assert_eq!(text, r#"{"type":"ApxPost","id":7}"#);
    assert_eq!(serde_json::from_str::<Imageable>(&text).unwrap(), key);

    let picture: ApxPicture = serde_json::from_str(
        r#"{"id":1,"imageable":{"type":"ApxAuthor","id":3},"name":"portrait.jpg"}"#,
    )
    .unwrap();
    assert_eq!(picture.imageable, Imageable::ApxAuthor(Id::from(3)));
    let back: serde_json::Value = serde_json::to_value(&picture).unwrap();
    assert_eq!(back["imageable"]["type"], "ApxAuthor");
}

#[test]
fn relation_targets_resolve_through_super_paths() {
    let sql = ApxPost::joins(ApxPost::author)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert!(sql.contains("apx_authors"), "{sql}");
    let sql = ApxAuthor::joins(ApxAuthor::posts)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert!(sql.contains("apx_posts"), "{sql}");
}

#[test]
fn polymorphic_reference_with_uuid_keys_round_trips_through_serde() {
    use models::uuid_keys::UuidSubject;
    let id = Uuid::nil();
    let key = UuidSubject::ApxUuidDoc(id);
    let text = serde_json::to_string(&key).unwrap();
    assert_eq!(
        text,
        r#"{"type":"ApxUuidDoc","id":"00000000-0000-0000-0000-000000000000"}"#
    );
    assert_eq!(serde_json::from_str::<UuidSubject>(&text).unwrap(), key);
}
