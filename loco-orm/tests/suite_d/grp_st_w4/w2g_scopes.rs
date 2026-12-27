//! `#[scopes]` / `#[scope]` (Rails `scope :published, -> { .. }`): each scope is a model
//! static and a method of the `<Model>Scopes` query trait, so scopes chain in any order and
//! mix with the query builder; `.scope(f)` still applies a plain function.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "w2s_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub is_published: bool,
    pub votes: i32,
}

#[scopes]
impl Post {
    /// Only published posts.
    #[scope]
    pub fn published(q: Query<Self>) -> Query<Self> {
        q.filter(Self::is_published.eq(true))
    }

    /// Newest first.
    #[scope]
    pub fn recent(q: Query<Self>) -> Query<Self> {
        q.order(Self::id.desc())
    }

    /// A scope with an argument.
    #[scope]
    pub fn min_votes(q: Query<Self>, at_least: i32) -> Query<Self> {
        q.filter(Self::votes.ge(at_least))
    }

    /// An ordinary function in the same block is left alone.
    pub fn headline(&self) -> String {
        self.title.to_uppercase()
    }
}

fn top(q: Query<Post>) -> Query<Post> {
    q.order(Post::votes.desc())
}

fn titles(posts: &[Post]) -> Vec<&str> {
    posts.iter().map(|p| p.title.as_str()).collect()
}

#[tokio::test]
async fn scopes_chain_from_the_model_and_from_a_query() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE w2s_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
         is_published BOOLEAN NOT NULL, votes INTEGER NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    for (title, published, votes) in [
        ("a", true, 1),
        ("b", false, 9),
        ("c", true, 5),
        ("d", true, 3),
    ] {
        Post::new()
            .set(Post::title, title)
            .set(Post::is_published, published)
            .set(Post::votes, votes)
            .create()
            .on(&db)
            .await
            .unwrap();
    }

    let posts = Post::published()
        .recent()
        .limit(2)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&posts), ["d", "c"]);

    // The other order, and a scope with an argument.
    let posts = Post::recent()
        .published()
        .min_votes(3)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&posts), ["d", "c"]);

    // From an ordinary query.
    let posts = Post::query()
        .min_votes(5)
        .recent()
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&posts), ["c", "b"]);

    // `.scope(f)` still applies a plain function between scopes.
    let posts = Post::published().scope(top).all().on(&db).await.unwrap();
    assert_eq!(titles(&posts), ["c", "d", "a"]);
    let posts = Post::query()
        .scope(top)
        .published()
        .limit(1)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&posts), ["c"]);

    assert_eq!(Post::published().count().on(&db).await.unwrap(), 3);
    assert_eq!(posts[0].headline(), "C");
}

#[model(table_name = "w2s_plain")]
pub struct Unscoped {
    pub id: Id<Unscoped>,
}

/// What tools read from a model without naming its type: its scopes and relations.
#[test]
fn a_model_names_its_scopes_and_relations() {
    use loco_orm::Model;
    assert_eq!(
        <Post as Model>::__scope_names(),
        ["published", "recent", "min_votes"]
    );
    assert!(<Unscoped as Model>::__scope_names().is_empty());
    assert!(<Unscoped as Model>::__relation_infos().is_empty());
}
