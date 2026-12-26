//! `join_model_test.rb` `test_has_many_through_with_custom_primary_key_on_has_many_source`: a
//! `has_many :through` whose source is a `has_many` keyed on the join model's `category_id`
//! (`foreign_key: :id, primary_key: :category_id`), so the targets are the authors whose id is the
//! join row's `category_id`.
#![allow(dead_code, clippy::unwrap_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

use super::common;

#[model(table_name = "cp_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "cp_categorizations")]
#[has_many(authors_using_custom_pk: Author, foreign_key = id, primary_key = category_id)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub post_id: i64,
    pub category_id: i64,
}

#[model(table_name = "cp_posts")]
#[has_many(standard_categorizations: Categorization, foreign_key = post_id)]
#[has_many(authors_using_custom_pk: Author, through = standard_categorizations, source = authors_using_custom_pk)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Postgres => vec![
            "CREATE TABLE cp_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE cp_categorizations (id bigserial PRIMARY KEY, post_id bigint NOT NULL, category_id bigint NOT NULL)",
            "CREATE TABLE cp_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
        ],
        _ => vec![
            "CREATE TABLE cp_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE cp_categorizations (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, category_id INTEGER NOT NULL)",
            "CREATE TABLE cp_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        ],
    }
}

#[tokio::test]
async fn has_many_through_with_custom_primary_key_on_has_many_source() {
    for db in common::dbs("cp_hm_source").await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
        }
        let david = Author::new()
            .set(Author::name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let bob = Author::new()
            .set(Author::name, "Bob")
            .create()
            .on(&db)
            .await
            .unwrap();
        let post = Post::new()
            .set(Post::title, "thinking")
            .create()
            .on(&db)
            .await
            .unwrap();
        for author in [&david, &bob] {
            Categorization::new()
                .set(Categorization::post_id, *post.id.get())
                .set(Categorization::category_id, *author.id.get())
                .create()
                .on(&db)
                .await
                .unwrap();
        }

        let names: Vec<String> = post
            .related(Post::authors_using_custom_pk)
            .order(Author::id)
            .all()
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, ["David", "Bob"]);
    }
}
