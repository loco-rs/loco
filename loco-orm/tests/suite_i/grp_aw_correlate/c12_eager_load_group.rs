//! `eager_load` of a `has_many` under a limit: the joined rows are grouped by the parent's key cell,
//! each parent is built once with exactly its own children, on SQLite and (with `ORM_PG_URL`)
//! Postgres. Expected values come from the unjoined queries the same database answers.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "c12_posts")]
#[has_many(notes: Note)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "c12_notes")]
#[belongs_to(post: Post)]
pub struct Note {
    pub id: Id<Note>,
    pub post_id: Id<Post>,
    pub body: String,
}

async fn schema(db: &Db) -> Result<()> {
    let (pk, fk) = if db.dialect() == Dialect::Postgres {
        ("bigserial PRIMARY KEY", "bigint")
    } else {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER")
    };
    for sql in [
        "DROP TABLE IF EXISTS c12_notes".to_owned(),
        "DROP TABLE IF EXISTS c12_posts".to_owned(),
        format!("CREATE TABLE c12_posts (id {pk}, title text NOT NULL)"),
        format!(
            "CREATE TABLE c12_notes (id {pk}, post_id {fk} NOT NULL REFERENCES c12_posts(id), \
             body text NOT NULL)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await?;
    }
    Ok(())
}

#[tokio::test]
async fn joined_has_many_under_a_limit_groups_by_parent() -> Result<()> {
    for db in crate::common::dbs("c12_eager_load_group").await {
        schema(&db).await?;
        // Six posts; post `i` has `i % 4` notes (so some have none), created out of key order.
        let mut posts = Vec::new();
        for i in 0..6_usize {
            posts.push(
                Post::new()
                    .set(Post::title, format!("post {i}"))
                    .create()
                    .on(&db)
                    .await?,
            );
        }
        for round in 0..3_usize {
            for (i, post) in posts.iter().enumerate().rev() {
                if round < i % 4 {
                    Note::new()
                        .set(Note::post_id, post.id)
                        .set(Note::body, format!("{i}.{round}"))
                        .create()
                        .on(&db)
                        .await?;
                }
            }
        }

        let loaded = Post::query()
            .eager_load(Post::notes)
            .order(Post::id)
            .limit(4)
            .all()
            .on(&db)
            .await?;
        // The limit counts parents, not joined rows, and a parent appears once.
        let ids: Vec<_> = loaded.iter().map(|p| p.id).collect();
        let expected: Vec<_> = posts.iter().take(4).map(|p| p.id).collect();
        assert_eq!(ids, expected);
        let all_notes = Note::query().order(Note::id).all().on(&db).await?;
        for (post, plain) in loaded.iter().zip(&posts) {
            let want: Vec<&str> = all_notes
                .iter()
                .filter(|n| n.post_id == plain.id)
                .map(|n| n.body.as_str())
                .collect();
            // The joined statement does not order the children: compare as a set.
            let mut got: Vec<&str> = post.notes().iter().map(|n| n.body.as_str()).collect();
            got.sort_unstable();
            let mut want = want;
            want.sort_unstable();
            assert_eq!(got, want, "notes of {}", post.title);
            assert_eq!(post.title, plain.title);
        }
        // A parent without children is kept, with an empty list.
        assert!(loaded.iter().any(|p| p.notes().is_empty()));
    }
    Ok(())
}
