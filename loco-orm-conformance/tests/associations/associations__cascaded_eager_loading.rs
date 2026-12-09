//! `associations/cascaded_eager_loading_test.rb`.
//!
//! `includes(posts: :comments)` is `.with(Author::posts.with(Post::comments))`: one statement per
//! level (D61), and the loaded accessors (`posts()`, `comments()`) read memory only. The rows of
//! unit IJ (D195) use the models of `ar::ij`; the rows that still gap name their slug.
use crate::common::gap;
use loco_orm_conformance::ar::assoc::f1::{
    Author as F1Author, Category, Comment as F1Comment, Post as F1Post, Vertex,
};
use loco_orm_conformance::ar::assoc::j1 as ij_cat;
use loco_orm_conformance::ar::assoc::{Author, Post};
use loco_orm_conformance::ar::ij;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :author_address_extras, :posts, :categories,
/// :categories_posts, :categorizations, :comments, :companies, :accounts, :tags, :taggings,
/// :ratings, :people, :readers, :vertices, :edges` (`cascaded_eager_loading_test.rb:17`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "categories",
    "categorizations",
    "comments",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "people",
    "readers",
    "vertices",
    "edges",
];

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L22", &authors.len());
    check("L23", &authors[0].posts().len());
    check("L24", &authors[1].posts().len());
    check(
        "L25",
        &authors[0]
            .posts()
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>(),
    );
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_and_self_table_reference(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments).with(Post::author))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L101", &authors.len());
    check("L102", &authors[0].posts().len());
    check("L103", &authors[0].name);
    let mut names: Vec<String> = authors[0]
        .posts()
        .iter()
        .map(|p| p.author().map(|a| a.name.clone()).unwrap_or_default())
        .collect();
    names.dedup();
    check("L104", &names);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_with_condition(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments))
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L109", &authors.len());
    check("L110", &authors[0].posts().len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_and_one_level(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(F1Author::posts.with(F1Post::comments))
        .with(F1Author::categorizations)
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L30", &authors.len());
    check("L31", &authors[0].posts().len());
    check("L32", &authors[1].posts().len());
    check(
        "L33",
        &authors[0]
            .posts()
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>(),
    );
    check("L34", &authors[0].categorizations().len());
    check("L35", &authors[1].categorizations().len());
}

/// `Author.joins(:posts).eager_load(:comments).where(posts: { tags_count: 1 })`: the `posts` the query joins and the `posts` the `comments` go through are two reads of one table; the eager load reads its through table under an alias.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_hmt_does_not_table_name_collide_when_joining_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = ij::Author::query()
        .join(ij::Author::posts)
        .eager_load(ij::Author::comments)
        .filter(ij::Post::tags_count.eq(1))
        .order_by(ij::Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L40#1", &authors.len());
    check("L41#1", &authors[0].comments().len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_join_for_count(
) {
    // `includes([{ posts: :comments }, :authors])` does not change a count; the `posts` side
    // is a habtm (GAPS-PP `relation-habtm`), so only the join and the `authors` preload run.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let categories = || Category::query().join(Category::categorizations);
    check("L51", &categories().count(&tx).await.unwrap());
    let loaded = categories().with(Category::authors).all(&tx).await.unwrap();
    check("L52", &loaded.len());
    check("L53", &categories().distinct().count(&tx).await.unwrap());
    let mut ids: Vec<i64> = loaded.iter().map(|c| c.id.into_inner()).collect();
    ids.sort();
    ids.dedup();
    check("L54", &ids.len());
}

/// `Author.joins(:special_posts).includes([:posts, :categorizations])`: the count ignores the includes, and the load is the authors plus one statement per include.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_join_for_count()
{
    use loco_orm_conformance::ar::assoc::t3::Author as T3Author;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = || {
        T3Author::query()
            .join(T3Author::special_posts)
            .with(T3Author::posts)
            .with(T3Author::categorizations)
    };
    check("L76", &authors().count(&tx).await.unwrap());
    let (rows, sql) = capture(authors().all(&tx)).await;
    rows.unwrap();
    check("L77/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_with_two_has_many_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(
            F1Author::posts
                .with(F1Post::comments)
                .with(F1Post::categorizations),
        )
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L93", &authors.len());
    check("L94", &authors[0].posts().len());
    check("L95", &authors[1].posts().len());
    check(
        "L96",
        &authors[0]
            .posts()
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>(),
    );
}

/// `Firm.includes(account: { firm: :account })`: the account of the first firm is the account of its account's firm, read from memory at the third level.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_three_levels_by_ping_pong(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firms = ij::Firm::query()
        .with(ij::Firm::account.with(ij::Account::firm.with(ij::Firm::account)))
        .order_by(ij::Firm::id)
        .all(&tx)
        .await
        .unwrap();
    check("L115", &firms.len());
    let ping_pong = firms[0]
        .account()
        .and_then(|a| a.firm())
        .and_then(|f| f.account());
    check("L116", &ping_pong);
    check("L117#1", &ping_pong);
    check("L118#1", &ping_pong);
}

/// `Author.includes(post_about_thinking: :comments)`: an author with no such post has a nil first level, and the second level is not read for it.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_where_first_level_returns_nil(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = ij::Author::query()
        .with(ij::Author::post_about_thinking.with(ij::Post::comments))
        .order_by(ij::Author::id.desc())
        .all(&tx)
        .await
        .unwrap();
    let plain: Vec<&ij::Author> = authors.iter().map(|a| &**a).collect();
    check("L168", &plain);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preload_through_missing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = F1Post::query()
        .filter(F1Post::author_id.not_in_query(F1Author::query().select(F1Author::id)))
        .with(F1Post::author.with(F1Author::comments.with(F1Comment::post)))
        .first(&tx)
        .await
        .unwrap()
        .expect("first!");
    // `assert_queries_count(0) { assert_nil post.author }`: the loaded accessor reads memory
    // (D178: the zero-statement capture is not ported); the value is `nil`.
    let author: Option<&F1Author> = post.author().map(|a| &**a);
    check("L176/0:assert_nil", &author);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_missing_first_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = F1Post::query()
        .filter(F1Post::id.eq(Id::<F1Post>::new(3)))
        .with(F1Post::author.with(F1Author::comments.with(F1Comment::post)))
        .all(&tx)
        .await
        .unwrap();
    check("L181", &posts.len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_many_through(
) {
    let cx = Cx::new(&["vertices", "edges"]).await;
    let tx = cx.tx().await;
    let source = Vertex::query()
        .with(Vertex::sinks.with(Vertex::sinks.with(Vertex::sinks.with(Vertex::sinks))))
        .order_by(Vertex::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_queries_count(0)`: four loaded accessors, no statement.
    let (reached, sql) = capture(async { &source.sinks()[0].sinks()[0].sinks()[0] }).await;
    check("L186", &sql.statements.len());
    check("L186", &**reached);
}

/// `Vertex.includes(sources: { sources: { sources: :sources } })` (habtm over `edges`), four levels deep, read from memory.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_and_belongs_to_many(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sink = ij::Vertex::query()
        .with(
            ij::Vertex::sources
                .with(ij::Vertex::sources.with(ij::Vertex::sources.with(ij::Vertex::sources))),
        )
        .order_by(ij::Vertex::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let reached = sink
        .sources()
        .first()
        .and_then(|v| v.sources().first())
        .and_then(|v| v.sources().first())
        .and_then(|v| v.sources().first());
    check("L191#1", &reached);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_interdependent_one_level_and_two_levels(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(F1Author::comments)
        .with(F1Author::posts.with(F1Post::categorizations))
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L197", &authors.len());
    check("L198", &authors[0].comments().len());
    check("L199", &authors[1].comments().len());
    check("L200", &authors[0].posts().len());
    check("L201", &authors[1].posts().len());
    check(
        "L202",
        &authors[0]
            .posts()
            .iter()
            .map(|p| p.categorizations().len())
            .sum::<usize>(),
    );
}

/// `author.posts.includes(author: :first_posts)`: each post reaches its author once, and the author's `first_posts` (a `default_scope { where(id: 1) }`) is that one row, not repeated per post.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloaded_records_are_not_duplicated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = ij::Author::query()
        .order_by(ij::Author::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let posts = author
        .related(ij::Author::posts)
        .with(ij::Post::author.with(ij::Author::first_posts))
        .order_by(ij::Post::id)
        .all(&tx)
        .await
        .unwrap();
    let sizes: Vec<usize> = posts
        .iter()
        .map(|p| p.author().map_or(0, |a| a.first_posts().len()))
        .collect();
    check("L212", &sizes);
}

/// `author.preload(recent_post: :comments)` over a `has_one` ordered by `id DESC`: only the comments of the post the `has_one` picked are instantiated.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_constrains_loaded_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = ij::HookedAuthor::find(Id::new(1), &tx).await.unwrap();
    let mary = ij::HookedAuthor::find(Id::new(2), &tx).await.unwrap();
    let bob = ij::HookedAuthor::find(Id::new(3), &tx).await.unwrap();
    let old_post = ij::HookedPost::new()
        .author_id(david.id)
        .title("first post")
        .body("test")
        .create(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .post_id(old_post.id)
        .body("a response")
        .author(ij::HookedCommentAuthor::HookedAuthor(mary.id))
        .create(&tx)
        .await
        .unwrap();
    let recent_post = ij::HookedPost::new()
        .author_id(david.id)
        .title("first post")
        .body("test")
        .create(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .post_id(recent_post.id)
        .body("a response")
        .author(ij::HookedCommentAuthor::HookedAuthor(bob.id))
        .create(&tx)
        .await
        .unwrap();
    ij::reset_recorded();
    ij::HookedAuthor::query()
        .filter(ij::HookedAuthor::id.eq(david.id))
        .with(ij::HookedAuthor::recent_post.with(ij::HookedPost::comments))
        .all(&tx)
        .await
        .unwrap();
    let retrieved = ij::recorded_comments();
    check("L232", &retrieved.len());
    check("L233", &retrieved);
}

/// `has_one :recent_response, through: :recent_post, source: :comments`: preloading `recent_response: :author` instantiates only the author of the recent post's comment, besides the owner.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_through_constrains_loaded_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = ij::HookedAuthor::find(Id::new(1), &tx).await.unwrap();
    let mary = ij::HookedAuthor::find(Id::new(2), &tx).await.unwrap();
    let bob = ij::HookedAuthor::find(Id::new(3), &tx).await.unwrap();
    let old_post = ij::HookedPost::new()
        .author_id(david.id)
        .title("first post")
        .body("test")
        .create(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .post_id(old_post.id)
        .body("a response")
        .author(ij::HookedCommentAuthor::HookedAuthor(mary.id))
        .create(&tx)
        .await
        .unwrap();
    let recent_post = ij::HookedPost::new()
        .author_id(david.id)
        .title("first post")
        .body("test")
        .create(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .post_id(recent_post.id)
        .body("a response")
        .author(ij::HookedCommentAuthor::HookedAuthor(bob.id))
        .create(&tx)
        .await
        .unwrap();
    ij::reset_recorded();
    ij::HookedAuthor::query()
        .filter(ij::HookedAuthor::id.eq(david.id))
        .with(ij::HookedAuthor::recent_response.with(ij::HookedComment::author))
        .all(&tx)
        .await
        .unwrap();
    let retrieved = ij::recorded_authors();
    check("L253", &retrieved.len());
    check("L254", &retrieved);
}

// ---- STI rows (unit T3, D126): `Topic` / `Reply` and `Post` / `SpecialComment` -------------------
mod sti {
    use super::*;
    /// `FIXTURES` and `:topics` (`cascaded_eager_loading_test.rb:17`).
    const FIXTURES: &[&str] = &[
        "authors",
        "author_addresses",
        "posts",
        "categories",
        "categorizations",
        "comments",
        "companies",
        "accounts",
        "tags",
        "taggings",
        "people",
        "readers",
        "vertices",
        "edges",
        "topics",
    ];
    use loco_orm_conformance::ar::assoc::t3::{
        Author, Post, Reply, SpecialComment, Topic, VerySpecialComment,
    };

    /// `Topic.includes(:replies).order("topics.id")`.
    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_has_many_sti(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let topics = Topic::query()
            .with(Topic::replies)
            .order_by(Topic::id)
            .all(&tx)
            .await
            .unwrap();
        // `assert_queries_count(0)`: the loaded accessors read memory. The sizes Rails compares
        // are those of `topics(:first).replies`, a query of its own.
        let first = Topic::find(Id::new(1), &tx)
            .await
            .unwrap()
            .related(Topic::replies)
            .count(&tx)
            .await
            .unwrap();
        let second = Topic::find(Id::new(2), &tx)
            .await
            .unwrap()
            .related(Topic::replies)
            .count(&tx)
            .await
            .unwrap();
        let (sizes, sql) = capture(async {
            (
                topics[0].replies().len() as i64 == first,
                topics[1].replies().len() as i64 == second,
            )
        })
        .await;
        // The sizes are compared inside the block: a mismatch counts as a statement.
        check(
            "L124",
            &(sql.statements.len() + usize::from(!(sizes.0 && sizes.1))),
        );
    }

    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_has_many_sti_and_subclasses(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let saved = Reply::new()
            .title("gaga")
            .content("boo-boo")
            .parent_id(Id::<Topic>::new(1))
            .create(&tx)
            .await;
        check("L132", &saved.is_ok());
        let topics = Topic::query()
            .with(Topic::replies)
            .order_by(Topic::id)
            .all(&tx)
            .await
            .unwrap();
        let (sizes, sql) =
            capture(async { (topics[0].replies().len(), topics[1].replies().len()) }).await;
        check(
            "L135",
            &(sql.statements.len() + usize::from(sizes != (2, 0))),
        );
    }

    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_belongs_to_sti(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let replies = Reply::query()
            .with(Reply::topic)
            .order_by(Reply::parent_id)
            .all(&tx)
            .await
            .unwrap();
        let plain: Vec<&Reply> = replies.iter().map(|r| &**r).collect();
        check("L143", &plain);
        let (_, sql) = capture(async { replies[0].topic().is_some() }).await;
        check("L145", &sql.statements.len());
    }

    /// `includes: { posts: [:special_comments, :very_special_comment] }` for `posts.id = 4`.
    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_multiple_stis_and_order(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = Author::query()
            .with(
                Author::posts
                    .with(Post::special_comments)
                    .with(Post::very_special_comment),
            )
            .filter(Author::id.eq(Id::<Author>::new(1)))
            .first(&tx)
            .await
            .unwrap()
            .unwrap();
        check("L150", &*author);
        let post = author
            .posts()
            .iter()
            .find(|p| p.id.into_inner() == 4)
            .unwrap();
        let (_, sql) = capture(async {
            (
                post.special_comments().len(),
                post.very_special_comment().is_some(),
            )
        })
        .await;
        check("L151", &sql.statements.len());
    }

    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_of_stis_with_multiple_references(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authors = Author::query()
            .with(
                Author::posts.with(
                    Post::special_comments.with(
                        SpecialComment::post
                            .with(Post::special_comments)
                            .with(Post::very_special_comment),
                    ),
                ),
            )
            .filter(Author::id.eq(Id::<Author>::new(1)))
            .all(&tx)
            .await
            .unwrap();
        let plain: Vec<&Author> = authors.iter().map(|a| &**a).collect();
        check("L159", &plain);
        let post = authors[0]
            .posts()
            .iter()
            .find(|p| p.id.into_inner() == 4)
            .unwrap();
        let (_, sql) = capture(async {
            let back = post.special_comments()[0].post();
            (
                back.special_comments().len(),
                back.very_special_comment().is_some(),
            )
        })
        .await;
        check("L160", &sql.statements.len());
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_duplicated_includes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:categorizations).includes(categorizations: :author)` where `categorizations.id is not
    // null`: both includes name the categorizations, one join tree reads them with their authors.
    let categories = || {
        ij_cat::Category::query()
            .eager_load(
                ij_cat::Category::categorizations.eager_load(ij_cat::Categorization::author),
            )
            .filter(ij_cat::Categorization::id.is_not_null())
    };
    check(
        "L59/0:assert_equal",
        &categories().count(&tx).await.unwrap(),
    );
    check(
        "L59/2:assert_equal",
        &categories().all(&tx).await.unwrap().len(),
    );
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_twice_includes_edge_cases(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(categorizations: :author).includes(categorizations: :post)` where `posts.id is not
    // null`: the categorizations are joined once, with their author and their post.
    let categories = || {
        ij_cat::Category::query()
            .eager_load(
                ij_cat::Category::categorizations
                    .eager_load(ij_cat::Categorization::author)
                    .eager_load(ij_cat::Categorization::post),
            )
            .filter(ij_cat::Post::id.is_not_null())
    };
    check(
        "L67/0:assert_equal",
        &categories().count(&tx).await.unwrap(),
    );
    check(
        "L67/2:assert_equal",
        &categories().all(&tx).await.unwrap().len(),
    );
}
