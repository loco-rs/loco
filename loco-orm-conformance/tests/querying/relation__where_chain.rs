//! The `where.associated(..)` / `where.missing(..)` rows of `relation/where_chain_test.rb`
//! that merge a scope of the association (D118).
//!
//! `where.associated(:author)` is `join(Post::author)` and `Author::id.is_not_null()`;
//! `where.missing(:author)` is `left_join(Post::author)` and `Author::id.is_null()`. Rails
//! dedups `joins(:author)` with the join `associated` adds; the typed query has one join.
//! `merge_joined(Author::filter(Author::id.eq(1)))` then replaces the `IS [NOT] NULL` test
//! on `authors.id` (the later condition on a column wins).

use loco_orm::Clause;
use loco_orm_conformance::ar::assoc::{Author, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :author_addresses, :comments` (`where_chain_test.rb:9`).
const FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "comments"];

/// `Author.find(1).posts.count`.
async fn authors_posts(tx: &impl Executor) -> i64 {
    let david = Author::query().find(1, tx).await.unwrap();
    Post::filter(Post::author_id.eq(david.id)).count(tx).await.unwrap()
}

macro_rules! associated {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let expected = authors_posts(&tx).await;
            let merged = $post
                .join(Post::author)
                .filter(Author::id.is_not_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
            assert_eq!(expected, n);
            check($line, &n);
        }
    };
}

macro_rules! missing {
    ($name:ident, $line:literal, $post:expr, $join:ident) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let expected = authors_posts(&tx).await;
            let merged = $post
                .$join(Post::author)
                .filter(Author::id.is_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
            assert_eq!(expected, n);
            check($line, &n);
        }
    };
}

associated!(
    relation__where_chain__test_associated_merged_with_scope_on_association,
    "L49",
    Post::query()
);
associated!(
    relation__where_chain__test_associated_unscoped_merged_with_scope_on_association,
    "L53",
    Post::query().unscope(Clause::Where)
);
associated!(
    relation__where_chain__test_associated_unscoped_merged_joined_with_scope_on_association,
    "L57",
    Post::query().unscope(Clause::Where)
);
// `order(created_at: :desc)`: `posts` has no `created_at`; the order does not reach a count.
associated!(
    relation__where_chain__test_associated_ordered_merged_with_scope_on_association,
    "L69",
    Post::query().order_by(Post::id.desc())
);
associated!(
    relation__where_chain__test_associated_ordered_merged_joined_with_scope_on_association,
    "L73",
    Post::query().order_by(Post::id.desc())
);

missing!(
    relation__where_chain__test_missing_merged_with_scope_on_association,
    "L152",
    Post::query(),
    left_join
);
missing!(
    relation__where_chain__test_missing_unscoped_merged_with_scope_on_association,
    "L156",
    Post::query().unscope(Clause::Where),
    left_join
);
missing!(
    relation__where_chain__test_missing_unscoped_merged_joined_with_scope_on_association,
    "L160",
    Post::query().unscope(Clause::Where),
    left_join
);
missing!(
    relation__where_chain__test_missing_ordered_merged_with_scope_on_association,
    "L164",
    Post::query().order_by(Post::id.desc()),
    left_join
);
missing!(
    relation__where_chain__test_missing_ordered_merged_joined_with_scope_on_association,
    "L168",
    Post::query().order_by(Post::id.desc()),
    left_join
);
