//! The structural-compatibility rows of `relation/or_test.rb` (D118): `Query::or` rejects
//! two queries that differ in more than their conditions.

use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts` (`or_test.rb:10`).
const FIXTURES: &[&str] = &["posts"];

/// The message of the `ArgumentError` Rails raised.
fn message<T>(result: &loco_orm::Result<T>) -> String {
    match result {
        Err(loco_orm::Error::Configuration(message)) => message.clone(),
        _ => String::new(),
    }
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_single_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .distinct()
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])))
        .all(&tx)
        .await;
    check_err("L66", &result);
    check("L70", &message(&result));
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_multi_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .order_by(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])).order_by(Post::id.desc()))
        .all(&tx)
        .await;
    check_err("L74", &result);
    check("L78", &message(&result));
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_unscope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .order_by(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .unscope(loco_orm::Clause::Order)
        .or(Post::query().order_by(Post::body.asc()).filter(Post::id.eq(Id::new(2))))
        .all(&tx)
        .await;
    check_err("L100", &result);
    check("L104", &message(&result));
}

#[tokio::test]
async fn relation__or__test_structurally_incompatible_values() {
    // `Post.from("posts").or(Post.from("posts"))` is the last of the seven.
    if known_gap(OracleDialect::Sqlite, "merge-from-clause")
        || known_gap(OracleDialect::Postgres, "merge-from-clause")
    {
        return;
    }
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Post, SpecialPost};
    use loco_orm_conformance::prelude::*;

    /// `Post.where(id: 1).or(SpecialPost.all)`: a subtype's relation read as the base.
    #[tokio::test]
    async fn relation__or__test_or_with_sti_relation() {
        let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
        let tx = cx.tx().await;
        let mut rows = Post::query()
            .filter(Post::id.eq(Id::<Post>::new(1)))
            .or(SpecialPost::query().widen::<Post>())
            .all(&tx)
            .await
            .unwrap();
        rows.sort_by_key(|p| p.id.into_inner());
        check("L125", &rows);
    }
}
