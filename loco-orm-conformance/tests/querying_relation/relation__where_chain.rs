//! The `where.associated(..)` / `where.missing(..)` rows of `relation/where_chain_test.rb`
//! that merge a scope of the association (D118).
//!
//! `where.associated(:author)` is `filter(Post::author.exists())` and `where.missing(:author)` is
//! `filter(Post::author.missing())`: a join and an `IS [NOT] NULL` test, as in Rails. `merge_joined`
//! needs the joined table in the query's type, so the join is named again; the statement holds it once.
//! `merge_joined(Author::filter(Author::id.eq(1)))` then replaces the `IS [NOT] NULL` test
//! on `authors.id` (the later condition on a column wins).

use loco_orm::Clause;
use loco_orm_conformance::ar::assoc::{Author, Post};
use loco_orm_conformance::oracle::{check_relation_sql, check_sql_tail};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :author_addresses, :comments` (`where_chain_test.rb:9`).
const FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "comments"];

/// `Author.find(1).posts.count`, the side every merge row compares with.
async fn posts_of_author(tx: &impl Executor) -> i64 {
    let author = Author::find(Id::new(1)).on(tx).await.unwrap();
    author.related(Author::posts).count().on(tx).await.unwrap()
}

macro_rules! associated {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let merged = $post
                .filter(Post::author.exists())
                .joins(Post::author)
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count().on(&tx).await.unwrap();
            let key = concat!($line, "#0");
            check(key, &posts_of_author(&tx).await);
            check(key, &n);
        }
    };
}

macro_rules! missing {
    ($name:ident, $line:literal, $post:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let merged = $post
                .filter(Post::author.missing())
                .left_joins(Post::author)
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count().on(&tx).await.unwrap();
            let key = concat!($line, "#0");
            check(key, &posts_of_author(&tx).await);
            check(key, &n);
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
                .filter(Post::author.exists())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count().on(&tx).await.unwrap();
            let key = concat!($line, "#0");
            check(key, &posts_of_author(&tx).await);
            check(key, &n);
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
                .filter(Post::author.missing())
                .merge_joined(Author::filter(Author::id.eq(Id::new(1))));
            let n = merged.count().on(&tx).await.unwrap();
            let key = concat!($line, "#0");
            check(key, &posts_of_author(&tx).await);
            check(key, &n);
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
    Post::query().joins(Post::author).unscope(Clause::Where)
);
// `order(created_at: :desc)`: `posts` has no `created_at`; the order does not reach a count.
associated!(
    relation__where_chain__test_associated_ordered_merged_with_scope_on_association,
    "L69",
    Post::query().order(Post::id.desc())
);
associated_after_join!(
    relation__where_chain__test_associated_ordered_merged_joined_with_scope_on_association,
    "L73",
    Post::query().joins(Post::author).order(Post::id.desc())
);

missing!(
    relation__where_chain__test_missing_merged_with_scope_on_association,
    "L152",
    Post::query()
);
missing_after_join!(
    relation__where_chain__test_missing_unscoped_merged_with_scope_on_association,
    "L156",
    Post::query().joins(Post::author).unscope(Clause::Where)
);
missing!(
    relation__where_chain__test_missing_unscoped_merged_joined_with_scope_on_association,
    "L160",
    Post::query().unscope(Clause::Where)
);
missing!(
    relation__where_chain__test_missing_ordered_merged_with_scope_on_association,
    "L164",
    Post::query().order(Post::id.desc())
);
missing_after_join!(
    relation__where_chain__test_missing_ordered_merged_joined_with_scope_on_association,
    "L168",
    Post::query().joins(Post::author).order(Post::id.desc())
);

// ---- `extending(NamedExtension)` (D217): the extension is a trait in scope on `Query<Post>`
// (`ar::ds::NamedExtension`); `extended()` is `extending(..)`, written first ("early") or last
// ("late") in the chain.
mod extended {
    use loco_orm::Clause;
    use loco_orm_conformance::ar::assoc::{Author, Post};
    use loco_orm_conformance::ar::ds::NamedExtension;
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "comments"];

    #[tokio::test]
    async fn relation__where_chain__test_associated_unscoped_merged_joined_extended_early_with_scope_on_association(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = Post::query()
            .extended()
            .joins(Post::author)
            .unscope(Clause::Where)
            .filter(Post::author.exists())
            .merge_joined(Author::filter(Author::id.eq(Id::new(1))))
            .count()
            .on(&tx)
            .await
            .unwrap();
        check("L61#0", &super::posts_of_author(&tx).await);
        check("L61#0", &n);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_unscoped_merged_joined_extended_late_with_scope_on_association(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = Post::query()
            .joins(Post::author)
            .unscope(Clause::Where)
            .filter(Post::author.exists())
            .merge_joined(Author::filter(Author::id.eq(Id::new(1))))
            .extended()
            .count()
            .on(&tx)
            .await
            .unwrap();
        check("L65#0", &super::posts_of_author(&tx).await);
        check("L65#0", &n);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_unscoped_merged_joined_extended_early_with_scope_on_association(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = Post::query()
            .extended()
            .joins(Post::author)
            .unscope(Clause::Where)
            .filter(Post::author.missing())
            .merge_joined(Author::filter(Author::id.eq(Id::new(1))))
            .count()
            .on(&tx)
            .await
            .unwrap();
        check("L172#0", &super::posts_of_author(&tx).await);
        check("L172#0", &n);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_unscoped_merged_joined_extended_late_with_scope_on_association(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = Post::query()
            .joins(Post::author)
            .unscope(Clause::Where)
            .filter(Post::author.missing())
            .merge_joined(Author::filter(Author::id.eq(Id::new(1))))
            .extended()
            .count()
            .on(&tx)
            .await
            .unwrap();
        check("L176#0", &super::posts_of_author(&tx).await);
        check("L176#0", &n);
    }
}

// ---- the relation-valued and enum rows (unit R3, D173) -----------------------------------------
mod r3 {
    use loco_orm_conformance::ar::assoc::r3::{Children, RAuthor, RBook, RComment};
    use loco_orm_conformance::ar::cr::{CrAuthor, CrBook};

    loco_orm::alias!(
        /// Rails' `books`: the join table name `where.associated(:books)` aliases the join to.
        CpkBooks = CrBook as "books"
    );
    loco_orm::alias!(
        /// Rails' `author`: `where.missing(:author)` aliases the join to the association name.
        CpkAuthor = CrAuthor as "author"
    );
    use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
    use loco_orm_conformance::ar::ds::NamedExtension;
    use loco_orm_conformance::ar::ij::UnreadListing;
    use loco_orm_conformance::oracle::{check_held, check_member, check_not_member};
    use loco_orm_conformance::ser::record;

    use loco_orm_conformance::prelude::*;

    /// `fixtures :posts, :authors, :author_addresses, :comments` (`where_chain_test.rb:9`),
    /// plus the `books` an enum-keyed listing reads.
    const FIXTURES: &[&str] = &["posts", "authors", "author_addresses", "comments", "books"];

    /// `Post.where.associated(:author)`.
    macro_rules! authored {
        () => {
            Post::query().filter(Post::author.exists())
        };
    }

    /// `assert_includes relation, record` / `assert_not_includes` (`relation.include?(record)`): the record Rails recorded
    /// is one of the rows, or none of them, and `contains` says the same.
    macro_rules! member {
        ($key:expr, $relation:expr, $id:expr, $tx:expr) => {
            let found = $relation.contains(Id::new($id)).on($tx).await.unwrap();
            let rows = $relation.all().on($tx).await.unwrap();
            let rows: Vec<_> = rows.iter().filter(|_| found).map(record).collect();
            check_member($key, &rows);
        };
        ($key:expr, not $relation:expr, $id:expr, $tx:expr) => {
            let found = $relation.contains(Id::new($id)).on($tx).await.unwrap();
            let mut rows = Vec::new();
            for row in &$relation.all().on($tx).await.unwrap() {
                rows.push(record(row));
            }
            if found {
                panic!("the relation contains the record");
            }
            check_not_member($key, &rows);
        };
    }
    use loco_orm_conformance::fixtures::{comments, posts};

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        member!("L19", authored!(), posts::WELCOME, &tx);
        member!("L20", authored!(), posts::STI_HABTM, &tx);
        member!("L21", not authored!(), posts::AUTHORLESS, &tx);
        let (_, sql) = capture(authored!().all().on(&tx)).await;
        check_relation_sql("L19", &sql);
        check_relation_sql("L20", &sql);
        check_relation_sql("L21", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_multiple_associations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let relation = || authored!().filter(Post::comments.exists());
        member!("L34", relation(), posts::WELCOME, &tx);
        member!("L35", not relation(), posts::STI_HABTM, &tx);
        member!("L36", not relation(), posts::AUTHORLESS, &tx);
        // The trace holds the relation as Rails writes it, with the test on the joined key.
        let (_, sql) = capture(
            authored!()
                .joins(Post::comments)
                .filter(Comment::id.is_not_null())
                .all()
                .on(&tx),
        )
        .await;
        check_relation_sql("L34", &sql);
        check_relation_sql("L35", &sql);
        check_relation_sql("L36", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_child_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let relation = || RComment::query().filter(RComment::children.exists());
        member!("L27", relation(), comments::GREETINGS, &tx);
        member!("L28", not relation(), comments::MORE_GREETINGS, &tx);
        // The trace holds the relation as Rails writes it, with the test on the joined key.
        let (_, sql) = capture(
            RComment::query()
                .join_alias::<Children, _, _>(RComment::children)
                .filter(Children::col(RComment::id).is_not_null())
                .all()
                .on(&tx),
        )
        .await;
        check_relation_sql("L27", &sql);
        check_relation_sql("L28", &sql);
    }

    /// `Comment.joins(:children).where.associated(:children)`: the join `joins` made is reused.
    async fn child_join_before(key_in: &str, key_out: &str, left: bool) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        if left {
            let relation = || {
                RComment::query()
                    .left_join_alias::<Children, _, _>(RComment::children)
                    .filter(RComment::children.exists())
            };
            member!(key_in, relation(), comments::GREETINGS, &tx);
            member!(key_out, not relation(), comments::MORE_GREETINGS, &tx);
            let (_, sql) = capture(
                RComment::query()
                    .left_join_alias::<Children, _, _>(RComment::children)
                    .filter(Children::col(RComment::id).is_not_null())
                    .all()
                    .on(&tx),
            )
            .await;
            check_relation_sql(key_in, &sql);
            check_relation_sql(key_out, &sql);
        } else {
            let relation = || {
                RComment::query()
                    .join_alias::<Children, _, _>(RComment::children)
                    .filter(RComment::children.exists())
            };
            member!(key_in, relation(), comments::GREETINGS, &tx);
            member!(key_out, not relation(), comments::MORE_GREETINGS, &tx);
            let (_, sql) = capture(
                RComment::query()
                    .join_alias::<Children, _, _>(RComment::children)
                    .filter(Children::col(RComment::id).is_not_null())
                    .all()
                    .on(&tx),
            )
            .await;
            check_relation_sql(key_in, &sql);
            check_relation_sql(key_out, &sql);
        }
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
        let relation = || RComment::query().filter(RComment::children.missing());
        member!("L131", relation(), comments::MORE_GREETINGS, &tx);
        member!("L132", not relation(), comments::GREETINGS, &tx);
        // The trace holds the relation as Rails writes it, with the test on the joined key.
        let (_, sql) = capture(
            RComment::query()
                .left_join_alias::<Children, _, _>(RComment::children)
                .filter(Children::col(RComment::id).is_null())
                .all()
                .on(&tx),
        )
        .await;
        check_relation_sql("L131", &sql);
        check_relation_sql("L132", &sql);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authorless = Post::query().find(3).on(&tx).await.unwrap();
        let author = authorless
            .related(Post::author)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L125", &author.is_none());
        let rows = Post::query()
            .filter(Post::author.missing())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L126", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_multiple_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authorless = Post::query().find(3).on(&tx).await.unwrap();
        let comments = authorless
            .related(Post::comments)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L145", &comments.is_empty());
        let rows = Post::query()
            .filter(Post::author.missing())
            .filter(Post::comments.missing())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L146", &rows);
    }

    /// `Author.joins(:reading_listing).where.associated(:reading_listing).first`.
    async fn enum_associated(key: &str, query: Query<RAuthor>) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = query
            .joins(RAuthor::reading_listing)
            .filter(RAuthor::reading_listing.exists())
            .first()
            .on(&tx)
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
        enum_associated("L81", RAuthor::query().order(RAuthor::id.desc())).await;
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
            .joins(RAuthor::reading_listing)
            .filter(RAuthor::unread_listing.missing())
            .first()
            .on(&tx)
            .await
            .unwrap();
        check(key, &first);
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_enum_extended_early() {
        // `Author.extending(NamedExtension).order(id: :desc).joins(..)`: the extension first.
        enum_associated("L89", RAuthor::query().extended().order(RAuthor::id.desc())).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_associated_with_enum_extended_late() {
        // `.. .where.associated(:reading_listing).extending(NamedExtension).first`: the extension last.
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = RAuthor::query()
            .order(RAuthor::id.desc())
            .joins(RAuthor::reading_listing)
            .filter(RAuthor::reading_listing.exists())
            .extended()
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L93", &first);
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum() {
        enum_missing("L180", RAuthor::query()).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_ordered() {
        enum_missing("L184", RAuthor::query().order(RAuthor::id.desc())).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_unscoped() {
        enum_missing("L188", RAuthor::query().unscope(loco_orm::Clause::Where)).await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_extended_early() {
        enum_missing(
            "L192",
            RAuthor::query().extended().order(RAuthor::id.desc()),
        )
        .await;
    }

    #[tokio::test]
    async fn relation__where_chain__test_missing_with_enum_extended_late() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = RAuthor::query()
            .order(RAuthor::id.desc())
            .joins(RAuthor::reading_listing)
            .filter(RAuthor::unread_listing.missing())
            .extended()
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L196", &first);
    }

    /// `Cpk::Author.where.associated(:books)`: an inner join and "not every key column NULL".
    #[tokio::test]
    async fn relation__where_chain__test_associated_with_composite_primary_key() {
        let cx = Cx::new(&[]).await;
        let tx = cx.tx().await;
        // `Cpk::Author.create!(..)`, `Cpk::Book.create!(id: [author.id, 2])`, then the read; Rails
        // records all three statements.
        let author = CrAuthor::new().create().on(&tx).await.unwrap();
        CrBook::new()
            .set(CrBook::author_id, author.id)
            .set(CrBook::id, 2)
            .create()
            .on(&tx)
            .await
            .unwrap();
        // `exists()` tests the link column of the joined book where Rails tests its whole key: after the inner join both
        // are there. Rails' own text is the join written out below.
        let associated = CrAuthor::query().filter(CrAuthor::books.exists());
        check("L121#0", &associated.exists().on(&tx).await);
        let (any, sql) = capture(
            CrAuthor::query()
                .join_alias::<CpkBooks, _, _>(CrAuthor::books)
                .filter(!loco_orm::Cond::all_of([
                    CpkBooks::col(CrBook::author_id).is_null(),
                    CpkBooks::col(CrBook::id).is_null(),
                ]))
                .exists()
                .on(&tx),
        )
        .await;
        check("L121#0", &any);
        check_sql_tail("L121", &sql);
    }

    /// `Cpk::Book.where.missing(:author)`: a left join and the author key `IS NULL`.
    #[tokio::test]
    async fn relation__where_chain__test_missing_with_composite_primary_key() {
        let cx = Cx::new(&[]).await;
        let tx = cx.tx().await;
        // `Cpk::Book.create!(id: [1, 2])`: author 1 does not exist; Rails records both statements.
        CrBook::new()
            .set(CrBook::author_id, Id::new(1))
            .set(CrBook::id, 2)
            .create()
            .on(&tx)
            .await
            .unwrap();
        // `missing()` joins the table under its own name, where Rails names the join `author`: its text is the join
        // written out below.
        let missing = CrBook::query().filter(CrBook::author.missing());
        check("L202#0", &missing.exists().on(&tx).await);
        let (any, sql) = capture(
            CrBook::query()
                .left_join_alias::<CpkAuthor, _, _>(CrBook::author)
                .filter(CpkAuthor::col(CrAuthor::id).is_null())
                .exists()
                .on(&tx),
        )
        .await;
        check("L202#0", &any);
        check_sql_tail("L202", &sql);
    }
}

// ---- `rewhere` (unit DS, D217) -------------------------------------------------------------------
//
// Rails `rewhere(conds)` is `unscope(where: conds.keys).where(conds)`: every earlier condition on
// a column the new one tests goes, whatever its form (`=`, `BETWEEN`, `>=`). `Query::rewhere`
// does that on typed columns. The rows assert `relation.to_a == expected.to_a`; the oracle keeps
// the relation's rows, which are read in key order.
mod rewhere {
    use loco_orm::Clause;
    use loco_orm_conformance::ar::assoc::{Comment, Post};
    use loco_orm_conformance::ar::ds::{DsEssay, DsPost};
    use loco_orm_conformance::prelude::*;

    /// `fixtures :posts, :comments, :authors, :humans, :essays, :author_addresses, :books`
    /// (`where_chain_test.rb:12`).
    const FIXTURES: &[&str] = &[
        "posts",
        "comments",
        "authors",
        "humans",
        "essays",
        "author_addresses",
        "books",
    ];

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_one_condition() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = DsPost::filter(DsPost::body.eq("hello"))
            .filter(DsPost::body.eq("world"))
            .rewhere(DsPost::body.eq("hullo"))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L255", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_multiple_overwriting_conditions() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = DsPost::filter(DsPost::body.eq("hello"))
            .filter(DsPost::type_.eq("StiPost"))
            .rewhere(DsPost::body.eq("hullo") & DsPost::type_.eq("Post"))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L262", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_one_overwriting_condition_and_one_unrelated()
    {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = DsPost::filter(DsPost::body.eq("hello"))
            .filter(DsPost::type_.eq("Post"))
            .rewhere(DsPost::body.eq("hullo"))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L269", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_alias_condition() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `alias_attribute :text, :body`: the alias is the same column, so it is replaced too.
        let rows = DsPost::filter(DsPost::text.eq("hello"))
            .filter(DsPost::text.eq("world"))
            .rewhere(DsPost::text.eq("hullo"))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L276", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_nested_condition() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `where.missing(:comments)` is a left join and `comments.id IS NULL`; the rewhere
        // replaces that test with `comments.id = <does_it_hurt>`.
        let rows = Post::query()
            .left_joins(Post::comments)
            .filter(Comment::id.is_null())
            .rewhere(Comment::id.eq(Id::new(3)))
            .order(Post::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L283", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_polymorphic_association() {
        use loco_orm_conformance::ar::assoc::ag::{AgAuthor, AgEssay, AgHuman};
        let cx = Cx::new(&["authors", "author_addresses", "essays", "humans"]).await;
        let tx = cx.tx().await;
        let david = AgAuthor::find(Id::new(loco_orm_conformance::fixtures::authors::DAVID))
            .on(&tx)
            .await
            .unwrap();
        let steve = AgHuman::find(Id::new(loco_orm_conformance::fixtures::humans::STEVE))
            .on(&tx)
            .await
            .unwrap();
        // The writer is kept by name (`primary_key: :name`): both columns of the reference are replaced.
        let rows = AgEssay::filter(AgEssay::writer.eq(&david))
            .rewhere(AgEssay::writer.eq(&steve))
            .all()
            .on(&tx)
            .await;
        let expected = AgEssay::filter(AgEssay::writer.eq(&steve))
            .all()
            .on(&tx)
            .await;
        check("L290#0", &expected);
        check("L290#0", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_range() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = DsPost::filter(DsPost::comments_count.between(1, 3))
            .rewhere(DsPost::comments_count.between(3, 5))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L297", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_infinite_upper_bound_range() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `1..Float::INFINITY` is `>= 1`.
        let rows = DsPost::filter(DsPost::comments_count.ge(1))
            .rewhere(DsPost::comments_count.between(3, 5))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L304", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_infinite_lower_bound_range() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `-Float::INFINITY..1` is `<= 1`.
        let rows = DsPost::filter(DsPost::comments_count.le(1))
            .rewhere(DsPost::comments_count.between(3, 5))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L311", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_infinite_range() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `-Float::INFINITY..Float::INFINITY` bounds nothing: every non-null count.
        let rows = DsPost::filter(DsPost::comments_count.is_not_null())
            .rewhere(DsPost::comments_count.between(3, 5))
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L318", &rows);
    }

    #[tokio::test]
    async fn relation__where_chain__test_rewhere_with_nil() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = DsPost::filter(DsPost::comments_count.eq(16))
            .rewhere(None::<loco_orm::Cond<DsPost>>)
            .order(DsPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L325", &rows);
    }
}

/// `comments` with the `title` column the Rails test names (the table is only rendered, never read).
#[model(table_name = "comments")]
pub struct TitledComment {
    pub id: Id<TitledComment>,
    pub post_id: Id<TitledPost>,
    pub title: String,
}

#[model(table_name = "posts")]
#[has_many(comments: TitledComment, foreign_key = post_id)]
pub struct TitledPost {
    pub id: Id<TitledPost>,
}

#[tokio::test]
async fn relation__where_chain__test_association_not_eq() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Post.joins(:comments).where.not(comments: { title: "hello" })`: the condition on `comments`, as Rails
    // prints `where_clause.ast` (a placeholder for the value).
    // Rails turns the negation of one equality into `!=`; `!` writes `NOT (..)` here, and `ne` is that `!=`.
    let q = TitledPost::query()
        .joins(TitledPost::comments)
        .filter(TitledComment::title.ne("hello"));
    let (sql, _) = q.to_sql_with_binds(cx.db().dialect()).unwrap();
    let condition = sql.split(" WHERE ").nth(1).unwrap().replace("<>", "!=");
    check("L221", &condition);
}
