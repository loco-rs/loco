//! Writing a record that was changed in place (Rails `post.body << "!"; post.save`), a parent assigned to a
//! changeset, and a new record's defaults as the schema has them.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::prelude::*;
use loco_orm::write::tracked::Tracked;
use loco_orm::{raw, Dialect, NewRow};

use crate::common;

/// Shows how often it ran.
fn exclaim(value: String) -> String {
    value + "!"
}

#[model(table_name = "tc_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "tc_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    #[column(normalize = exclaim)]
    pub title: String,
    pub body: Option<String>,
    pub author_id: Option<Id<Author>>,
    #[column(default)]
    pub price: Decimal,
    #[transient]
    #[validate(length(maximum = 3))]
    pub note: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<Timestamp>,
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            ("tc_authors", "name TEXT NOT NULL"),
            (
                "tc_posts",
                "title TEXT NOT NULL, body TEXT, author_id BIGINT, price NUMERIC(10,2) NOT NULL DEFAULT 2.78, \
                 updated_at TIMESTAMP",
            ),
        ] {
            raw::execute(&format!("CREATE TABLE {table} (id {id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    out
}

fn post() -> loco_orm::Build<Post> {
    Post::new().set(Post::title, "a").set(Post::body, "text")
}

#[tokio::test]
async fn a_change_in_place_is_written() {
    for db in dbs("tc_in_place").await {
        let made = post().create().on(&db).await.unwrap();
        assert_eq!(made.title, "a!");
        let mut post = Tracked::new(made);
        assert!(!post.change().has_changes_to_save());

        post.body.as_mut().unwrap().push_str(" and more");
        post.set(Post::title, "b");
        assert_eq!(post.title, "b!");
        let saved = post.change().update_saved().on(&db).await.unwrap();
        // Normalized once, not again by the write.
        assert_eq!(saved.title, "b!");
        assert!(saved.saved_change_from(Post::title, "a!"));
        assert!(saved.saved_change_into(Post::title, "b!"));
        assert!(!saved.saved_change_from(Post::title, None));
        assert!(!saved.saved_change_into(Post::price, "1".parse::<Decimal>().unwrap()));
        let found = Post::find(saved.id).on(&db).await.unwrap();
        assert_eq!(found.body.as_deref(), Some("text and more"));

        // Changed in place after it was assigned: the write normalizes what is there.
        let mut post = Tracked::new(found);
        post.set(Post::title, "c");
        post.title.push('?');
        let post = post.change().update().on(&db).await.unwrap();
        assert_eq!(post.title, "c!?!");
    }
}

#[tokio::test]
async fn what_was_taken_back_is_not_written() {
    for db in dbs("tc_back").await {
        let made = post().create().on(&db).await.unwrap();
        let mut post = Tracked::new(made.clone());
        post.set(Post::title, "b");
        post.body = None;
        post.restore(Post::title);
        let change = post.change();
        assert_eq!(change.changed().len(), 1);
        assert!(change.will_save_change_to(Post::body));
        post.restore_all();
        assert!(!post.change().has_changes_to_save());

        post.will_change(Post::body);
        assert!(post.change().will_save_change_to(Post::body));
        post.restore_all();

        // The rules see a transient attribute.
        post.note = Some("too long".to_owned());
        let refused = post.change().update().on(&db).await.unwrap_err();
        assert!(matches!(refused, Error::Validation(_)), "{refused}");
    }
}

#[tokio::test]
async fn a_changeset_takes_the_record_a_belongs_to_points_at() {
    for db in dbs("tc_parent").await {
        let ann = Author::new().set(Author::name, "Ann");
        let ann = ann.create().on(&db).await.unwrap();
        let made = post().create().on(&db).await.unwrap();
        let change = made.change().set(Post::author, &ann);
        assert!(change.will_save_change_to(Post::author_id));
        let post = change.update().on(&db).await.unwrap();
        assert_eq!(post.author_id, Some(ann.id));
    }
}

#[tokio::test]
async fn a_new_record_shows_the_default_as_the_schema_has_it() {
    for db in dbs("tc_default").await {
        let new = post().unsaved(&db).await.unwrap();
        assert_eq!(new.get(Post::price), "2.78".parse().ok());
        assert_eq!(new.default_before_type_cast(Post::price), Some("2.78"));
        assert_eq!(new.default_before_type_cast(Post::body), None);
        let price: Decimal = "3".parse().unwrap();
        let priced = post().set(Post::price, price).unsaved(&db).await.unwrap();
        assert_eq!(priced.default_before_type_cast(Post::price), None);
    }
}

#[test]
fn a_filed_failure_is_answered() {
    let mut errors = ValidationErrors::new();
    errors.add_kind(Post::body, ErrorKind::Blank);
    let added = errors.add_kind(Post::title, ErrorKind::TooShort { count: 3 });
    assert_eq!(added.attribute(), "title");
    assert_eq!(added.options()["count"], 3);
    assert_eq!(errors.len(), 2);

    let confirmed = ErrorKind::Confirmation {
        attribute: "Title".to_owned(),
    };
    assert_eq!(
        errors.add_kind(Post::title, confirmed).details()["attribute"],
        "Title"
    );
    let name = serde_json::to_value(Post::model_name()).unwrap();
    assert_eq!(name, "Post");
}
