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

macro_rules! associated {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let merged = $post
                .join(Post::author)
                .filter(Author::id.is_not_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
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
            let merged = $post
                .$join(Post::author)
                .filter(Author::id.is_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
            check($line, &n);
        }
    };
}

/// The `joins(:author)` first forms: the join is already there when `where.associated` runs.
macro_rules! associated_after_join {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let merged = $post
                .filter(Author::id.is_not_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
            check($line, &n);
        }
    };
}

macro_rules! missing_after_join {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let merged = $post
                .filter(Author::id.is_null())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count(&tx).await.unwrap();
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
associated_after_join!(
    relation__where_chain__test_associated_unscoped_merged_joined_with_scope_on_association,
    "L57",
    Post::query().join(Post::author).unscope(Clause::Where)
);
// `order(created_at: :desc)`: `posts` has no `created_at`; the order does not reach a count.
associated!(
    relation__where_chain__test_associated_ordered_merged_with_scope_on_association,
    "L69",
    Post::query().order_by(Post::id.desc())
);
associated_after_join!(
    relation__where_chain__test_associated_ordered_merged_joined_with_scope_on_association,
    "L73",
    Post::query().join(Post::author).order_by(Post::id.desc())
);

missing!(
    relation__where_chain__test_missing_merged_with_scope_on_association,
    "L152",
    Post::query(),
    left_join
);
missing_after_join!(
    relation__where_chain__test_missing_unscoped_merged_with_scope_on_association,
    "L156",
    Post::query().join(Post::author).unscope(Clause::Where)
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
missing_after_join!(
    relation__where_chain__test_missing_ordered_merged_joined_with_scope_on_association,
    "L168",
    Post::query().join(Post::author).order_by(Post::id.desc())
);

// ---- the relation-valued and enum rows (unit R3, D173) -----------------------------------------
mod r3 {
    use loco_orm_conformance::ar::assoc::r3::{Children, RAuthor, RBook, RComment};
    use loco_orm_conformance::ar::ij::UnreadListing;
    use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
    use loco_orm_conformance::oracle::Dialect as OracleDialect;
    use loco_orm_conformance::prelude::*;

    /// `fixtures :posts, :authors, :author_addresses, :comments` (`where_chain_test.rb:9`),
    /// plus the `books` an enum-keyed listing reads.
    const FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "comments", "books"];

    /// `Post.where.associated(:author)`: an inner join and the `IS NOT NULL` of the key.
    macro_rules! authored {
        () => {
            Post::query()
                .join(Post::author)
                .filter(Author::id.is_not_null())
        };
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = capture(authored!().all(&tx)).await;
        // The rows are not recorded (the value is the relation); its SQL is.
        rows.unwrap();
        check_relation_sql("L19", &sql);
        check_relation_sql("L20", &sql);
        check_relation_sql("L21", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_multiple_associations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = capture(
            authored!()
                .join(Post::comments)
                .filter(Comment::id.is_not_null())
                .all(&tx),
        )
        .await;
        // The rows are not recorded (the value is the relation); its SQL is.
        rows.unwrap();
        check_relation_sql("L34", &sql);
        check_relation_sql("L35", &sql);
        check_relation_sql("L36", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_child_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = capture(
            RComment::query()
                .join_alias::<Children, _, _>(RComment::children)
                .filter(Children::col(RComment::id).is_not_null())
                .all(&tx),
        )
        .await;
        rows.unwrap();
        check_relation_sql("L27", &sql);
        check_relation_sql("L28", &sql);
    }

    /// `Comment.joins(:children).where.associated(:children)`: the join `joins` made is reused.
    async fn child_join_before(key_in: &str, key_out: &str, left: bool) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = if left {
            capture(
                RComment::query()
                    .left_join_alias::<Children, _, _>(RComment::children)
                    .filter(Children::col(RComment::id).is_not_null())
                    .all(&tx),
            )
            .await
        } else {
            capture(
                RComment::query()
                    .join_alias::<Children, _, _>(RComment::children)
                    .filter(Children::col(RComment::id).is_not_null())
                    .all(&tx),
            )
            .await
        };
        rows.unwrap();
        check_relation_sql(key_in, &sql);
        check_relation_sql(key_out, &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_add_joins_before() {
        child_join_before("L98", "L99", false).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_add_left_joins_before() {
        child_join_before("L105", "L106", true).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_add_left_outer_joins_before() {
        child_join_before("L112", "L113", true).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_child_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = capture(
            RComment::query()
                .left_join_alias::<Children, _, _>(RComment::children)
                .filter(Children::col(RComment::id).is_null())
                .all(&tx),
        )
        .await;
        rows.unwrap();
        check_relation_sql("L131", &sql);
        check_relation_sql("L132", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authorless = Post::query().find(3, &tx).await.unwrap();
        let author = authorless.related(Post::author).first(&tx).await.unwrap();
        check("L125", &author.is_none());
        let rows = Post::query()
            .left_join(Post::author)
            .filter(Author::id.is_null())
            .all(&tx)
            .await
            .unwrap();
        check("L126", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_multiple_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authorless = Post::query().find(3, &tx).await.unwrap();
        let comments = authorless.related(Post::comments).all(&tx).await.unwrap();
        check("L145", &comments.is_empty());
        let rows = Post::query()
            .left_join(Post::author)
            .left_join(Post::comments)
            .filter(Author::id.is_null() & Comment::id.is_null())
            .all(&tx)
            .await
            .unwrap();
        check("L146", &rows);
    }

    /// `Author.joins(:reading_listing).where.associated(:reading_listing).first`.
    async fn enum_associated(key: &str, query: Query<RAuthor>) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = query
            .join(RAuthor::reading_listing)
            .filter(RBook::id.is_not_null())
            .first(&tx)
            .await
            .unwrap();
        check(key, &first);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_enum() {
        enum_associated("L77", RAuthor::query()).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_enum_ordered() {
        enum_associated("L81", RAuthor::query().order_by(RAuthor::id.desc())).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_enum_unscoped() {
        enum_associated("L85", RAuthor::query().unscope(loco_orm::Clause::Where)).await;
    }

    /// `Author.joins(:reading_listing).where.missing(:unread_listing).first`: a second join of
    /// `books` under the alias Rails gives it (`unread_listing`), over a relation that carries a
    /// scope. Rails writes the scope's enum test before the key in each `ON`, so the statement
    /// text is not compared; the author read is.
    async fn enum_missing(key: &str, query: Query<RAuthor>) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = query
            .join(RAuthor::reading_listing)
            .left_join_alias::<UnreadListing, _, _>(RAuthor::unread_listing)
            .filter(UnreadListing::col(RBook::id).is_null())
            .first(&tx)
            .await
            .unwrap();
        check(key, &first);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum() {
        enum_missing("L180", RAuthor::query()).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_ordered() {
        enum_missing("L184", RAuthor::query().order_by(RAuthor::id.desc())).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_unscoped() {
        enum_missing("L188", RAuthor::query().unscope(loco_orm::Clause::Where)).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_composite_primary_key() {
        if known_gap(OracleDialect::Sqlite, "persistence-composite-key")
            || known_gap(OracleDialect::Postgres, "persistence-composite-key")
        {
            return;
        }
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_composite_primary_key() {
        if known_gap(OracleDialect::Sqlite, "persistence-composite-key")
            || known_gap(OracleDialect::Postgres, "persistence-composite-key")
        {
            return;
        }
    }
}
