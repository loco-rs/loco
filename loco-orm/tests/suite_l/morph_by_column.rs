//! A `#[polymorphic(.., primary_key = column)]` reference followed by a `through` with a
//! `source_type`: the link compares the column the reference holds, as in Rails.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "mbc_posts")]
#[has_many(credits: Credit)]
#[has_many(authors: Author, through = credits, source = holder, source_type = Author)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "mbc_authors")]
#[has_many(credits: Credit, as = holder, primary_key = name)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "mbc_credits")]
#[belongs_to(post: Post)]
pub struct Credit {
    pub id: Id<Credit>,
    #[polymorphic(Author, primary_key = name)]
    pub holder: CreditHolder,
}

#[tokio::test]
async fn a_through_compares_the_column_the_reference_holds() {
    let mut all = vec![sqlite().await];
    all.extend(pg("morph_by_column").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE mbc_posts (id {pk})"),
            format!("CREATE TABLE mbc_authors (id {pk}, name text NOT NULL)"),
            format!("CREATE TABLE mbc_credits (id {pk}, post_id bigint NOT NULL, holder_type text NOT NULL, holder_id text NOT NULL)"),
            "INSERT INTO mbc_posts (id) VALUES (1)".to_owned(),
            "INSERT INTO mbc_authors (id, name) VALUES (1, 'ann'), (2, 'bob')".to_owned(),
            "INSERT INTO mbc_credits (post_id, holder_type, holder_id) VALUES (1, 'Author', 'bob')".to_owned(),
        ] {
            raw::execute(&sql).run().on(db).await.unwrap();
        }
        let post = Post::find(1).on(db).await.unwrap();
        let read = post.related(Post::authors).all().on(db).await.unwrap();
        assert_eq!(read[0].name, "bob");
        let posts = Post::query()
            .includes(Post::authors)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(posts[0].authors()[0].name, "bob");
        let n = Post::query()
            .joins(Post::authors)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        let bob = Author::find(2).on(db).await.unwrap();
        assert_eq!(
            bob.related(Author::credits).count().on(db).await.unwrap(),
            1
        );
    }
}
