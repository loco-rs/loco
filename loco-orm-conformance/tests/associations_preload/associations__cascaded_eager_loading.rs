//! `associations/cascaded_eager_loading_test.rb`.
//!
//! `includes(posts: :comments)` is `.includes(Author::posts.includes(Post::comments))`: one statement per
//! level (D61), and the loaded accessors (`posts()`, `comments()`) read memory only. The rows of
//! unit IJ (D195) use the models of `ar::ij`; the rows that still gap name their slug.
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
        .includes(Author::posts.includes(Post::comments))
        .order(Author::id)
        .all()
        .on(&tx)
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
        .includes(
            Author::posts
                .includes(Post::comments)
                .includes(Post::author),
        )
        .order(Author::id)
        .all()
        .on(&tx)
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
        .includes(Author::posts.includes(Post::comments))
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .order(Author::id)
        .all()
        .on(&tx)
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
        .includes(F1Author::posts.includes(F1Post::comments))
        .includes(F1Author::categorizations)
        .order(F1Author::id)
        .all()
        .on(&tx)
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
        .joins(ij::Author::posts)
        .eager_load(ij::Author::comments)
        .filter(ij::Post::tags_count.eq(1))
        .order(ij::Author::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (size, sql) = capture(async { authors.len() }).await;
    check("L40#0", &sql.statements.len());
    check("L40#1", &size);
    let (size, sql) = capture(async { authors[0].comments().len() }).await;
    check("L41#0", &sql.statements.len());
    check("L41#1", &size);
}

/// `Category` with its `posts` (habtm), `categorizations` and `authors`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: F1Post, join_table = "categories_posts",
    foreign_key = "category_id", association_foreign_key = "post_id")]
#[has_many(categorizations: PostedCategorization, foreign_key = category_id)]
#[has_many(authors: F1Author, through = categorizations, source = author)]
pub struct PostedCategory {
    pub id: Id<PostedCategory>,
    pub name: String,
}

#[model(table_name = "categorizations")]
#[belongs_to(author: F1Author)]
pub struct PostedCategorization {
    pub id: Id<PostedCategorization>,
    pub category_id: Option<Id<PostedCategory>>,
    pub author_id: Option<Id<F1Author>>,
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_join_for_count(
) {
    let cx = Cx::new(&[FIXTURES, &["categories_posts"]].concat()).await;
    let tx = cx.tx().await;
    let categories = || {
        PostedCategory::query()
            .joins(PostedCategory::categorizations)
            .includes(PostedCategory::posts.includes(F1Post::comments))
            .includes(PostedCategory::authors)
    };
    check("L51", &categories().count().on(&tx).await.unwrap());
    let loaded = categories().all().on(&tx).await.unwrap();
    check("L52", &loaded.len());
    check(
        "L53",
        &categories().distinct().count().on(&tx).await.unwrap(),
    );
    let mut ids: Vec<i64> = loaded.iter().map(|c| *c.id.get()).collect();
    ids.sort_unstable();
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
            .joins(T3Author::special_posts)
            .includes(T3Author::posts)
            .includes(T3Author::categorizations)
    };
    check("L76", &authors().count().on(&tx).await.unwrap());
    let (rows, sql) = capture(authors().all().on(&tx)).await;
    rows.unwrap();
    check("L77/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_with_two_has_many_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .includes(
            F1Author::posts
                .includes(F1Post::comments)
                .includes(F1Post::categorizations),
        )
        .order(F1Author::id)
        .all()
        .on(&tx)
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
        .includes(ij::Firm::account.includes(ij::Account::firm.includes(ij::Firm::account)))
        .order(ij::Firm::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L115", &firms.len());
    let ping_pong = || {
        firms[0]
            .account()
            .and_then(|a| a.firm())
            .and_then(|f| f.account())
    };
    check("L116", &ping_pong());
    for (count, account) in [("L117#0", "L117#1"), ("L118#0", "L118#1")] {
        let (reached, sql) = capture(async { ping_pong() }).await;
        check(count, &sql.statements.len());
        check(account, &reached);
    }
}

/// `Author.includes(post_about_thinking: :comments)`: an author with no such post has a nil first level, and the second level is not read for it.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_where_first_level_returns_nil(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = ij::Author::query()
        .includes(ij::Author::post_about_thinking.includes(ij::Post::comments))
        .order(ij::Author::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let plain: Vec<&ij::Author> = authors.iter().map(|a| &**a).collect();
    check("L168", &plain);
    let (first, sql) = capture(async {
        authors[2]
            .post_about_thinking()
            .and_then(|post| post.comments().first())
    })
    .await;
    check("L169", &sql.statements.len());
    if first.is_none() {
        panic!("the thinking post of david has a comment");
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preload_through_missing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = F1Post::query()
        .filter(F1Post::author_id.not_in_query(F1Author::query().select(F1Author::id)))
        .includes(F1Post::author.includes(F1Author::comments.includes(F1Comment::post)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("first!");
    // `assert_queries_count(0) { assert_nil post.author }`
    let (author, sql) = capture(async { post.author().map(|a| &**a) }).await;
    let author: Option<&F1Author> = author;
    check("L176/3:assert_equal", &sql.statements.len());
    check("L176/0:assert_nil", &author);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_missing_first_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = F1Post::query()
        .filter(F1Post::id.eq(Id::<F1Post>::new(3)))
        .includes(F1Post::author.includes(F1Author::comments.includes(F1Comment::post)))
        .all()
        .on(&tx)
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
        .includes(
            Vertex::sinks.includes(Vertex::sinks.includes(Vertex::sinks.includes(Vertex::sinks))),
        )
        .order(Vertex::id)
        .first()
        .on(&tx)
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
        .includes(ij::Vertex::sources.includes(
            ij::Vertex::sources.includes(ij::Vertex::sources.includes(ij::Vertex::sources)),
        ))
        .order(ij::Vertex::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (reached, sql) = capture(async {
        sink.sources()
            .first()
            .and_then(|v| v.sources().first())
            .and_then(|v| v.sources().first())
            .and_then(|v| v.sources().first())
    })
    .await;
    check("L191#0", &sql.statements.len());
    check("L191#1", &reached);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_interdependent_one_level_and_two_levels(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .includes(F1Author::comments)
        .includes(F1Author::posts.includes(F1Post::categorizations))
        .order(F1Author::id)
        .all()
        .on(&tx)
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
        .order(ij::Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `Post.where(author: author).includes(author: :first_posts)`
    let expected = ij::Post::query()
        .filter(ij::Post::author.is(&author).unwrap())
        .includes(ij::Post::author.includes(ij::Author::first_posts))
        .order(ij::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let expected: Vec<usize> = expected
        .iter()
        .map(|p| p.author().map_or(0, |a| a.first_posts().len()))
        .collect();
    check("L212#0", &expected);
    let posts = author
        .related(ij::Author::posts)
        .includes(ij::Post::author.includes(ij::Author::first_posts))
        .order(ij::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let sizes: Vec<usize> = posts
        .iter()
        .map(|p| p.author().map_or(0, |a| a.first_posts().len()))
        .collect();
    check("L212#0", &sizes);
}

/// `author.preload(recent_post: :comments)` over a `has_one` ordered by `id DESC`: only the comments of the post the `has_one` picked are instantiated.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_constrains_loaded_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = ij::HookedAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let mary = ij::HookedAuthor::find(Id::new(2)).on(&tx).await.unwrap();
    let bob = ij::HookedAuthor::find(Id::new(3)).on(&tx).await.unwrap();
    let old_post = ij::HookedPost::new()
        .set(ij::HookedPost::author_id, david.id)
        .set(ij::HookedPost::title, "first post")
        .set(ij::HookedPost::body, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .set(ij::HookedComment::post_id, old_post.id)
        .set(ij::HookedComment::body, "a response")
        .set(
            ij::HookedComment::author,
            ij::HookedCommentAuthor::HookedAuthor(mary.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let recent_post = ij::HookedPost::new()
        .set(ij::HookedPost::author_id, david.id)
        .set(ij::HookedPost::title, "first post")
        .set(ij::HookedPost::body, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .set(ij::HookedComment::post_id, recent_post.id)
        .set(ij::HookedComment::body, "a response")
        .set(
            ij::HookedComment::author,
            ij::HookedCommentAuthor::HookedAuthor(bob.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::reset_recorded();
    ij::HookedAuthor::query()
        .filter(ij::HookedAuthor::id.eq(david.id))
        .includes(ij::HookedAuthor::recent_post.includes(ij::HookedPost::comments))
        .all()
        .on(&tx)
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
    let david = ij::HookedAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let mary = ij::HookedAuthor::find(Id::new(2)).on(&tx).await.unwrap();
    let bob = ij::HookedAuthor::find(Id::new(3)).on(&tx).await.unwrap();
    let old_post = ij::HookedPost::new()
        .set(ij::HookedPost::author_id, david.id)
        .set(ij::HookedPost::title, "first post")
        .set(ij::HookedPost::body, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .set(ij::HookedComment::post_id, old_post.id)
        .set(ij::HookedComment::body, "a response")
        .set(
            ij::HookedComment::author,
            ij::HookedCommentAuthor::HookedAuthor(mary.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let recent_post = ij::HookedPost::new()
        .set(ij::HookedPost::author_id, david.id)
        .set(ij::HookedPost::title, "first post")
        .set(ij::HookedPost::body, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::HookedComment::new()
        .set(ij::HookedComment::post_id, recent_post.id)
        .set(ij::HookedComment::body, "a response")
        .set(
            ij::HookedComment::author,
            ij::HookedCommentAuthor::HookedAuthor(bob.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::reset_recorded();
    ij::HookedAuthor::query()
        .filter(ij::HookedAuthor::id.eq(david.id))
        .includes(ij::HookedAuthor::recent_response.includes(ij::HookedComment::author))
        .all()
        .on(&tx)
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
    use loco_orm::sql::raw_expr;
    use loco_orm_conformance::ar::assoc::t3::{Author, Post, Reply, SpecialComment, Topic};

    /// `Topic.includes(:replies).order("topics.id")`.
    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_has_many_sti(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let topics = Topic::query()
            .includes(Topic::replies)
            .order(Topic::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        // `assert_queries_count(0)`: the loaded accessors read memory. The sizes Rails compares
        // are those of `topics(:first).replies`, a query of its own.
        let first = Topic::find(Id::new(1))
            .on(&tx)
            .await
            .unwrap()
            .related(Topic::replies)
            .count()
            .on(&tx)
            .await
            .unwrap();
        let second = Topic::find(Id::new(2))
            .on(&tx)
            .await
            .unwrap()
            .related(Topic::replies)
            .count()
            .on(&tx)
            .await
            .unwrap();
        let (sizes, sql) = capture(async {
            (
                i64::try_from(topics[0].replies().len()).unwrap() == first,
                i64::try_from(topics[1].replies().len()).unwrap() == second,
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
            .set(Reply::title, "gaga")
            .set(Reply::content, "boo-boo")
            .set(Reply::parent_id, Id::<Topic>::new(1))
            .create()
            .on(&tx)
            .await;
        check("L132", &saved.is_ok());
        let topics = Topic::query()
            .includes(Topic::replies)
            .order(Topic::id)
            .order(raw_expr::<String>("replies_topics.id"))
            .all()
            .on(&tx)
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
            .includes(Reply::topic)
            .order(Reply::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let plain: Vec<&Reply> = replies.iter().map(|r| &**r).collect();
        check("L143", &plain);
        // `topics(:first)` is no `Reply`: the list has no row with its id.
        check_held(
            "L144",
            &["refute_includes"],
            replies.iter().all(|r| r.id.into_inner() != 1),
        );
        let (topic, sql) = capture(async { replies[0].topic() }).await;
        check("L145", &sql.statements.len());
        check("L145#1", &topic.unwrap());
    }

    /// `includes: { posts: [:special_comments, :very_special_comment] }` for `posts.id = 4`.
    #[tokio::test]
    async fn associations__cascaded_eager_loading__test_eager_association_loading_with_multiple_stis_and_order(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = Author::query()
            .includes(
                Author::posts
                    .includes(Post::special_comments)
                    .includes(Post::very_special_comment),
            )
            .order(Author::name)
            .order(raw_expr::<String>("comments.body"))
            .order(raw_expr::<String>("very_special_comments_posts.body"))
            .filter(loco_orm::raw::condition("posts.id = 4"))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        check("L150", &*author);
        let post = &author.posts()[0];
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
            .includes(
                Author::posts.includes(
                    Post::special_comments.includes(
                        SpecialComment::post
                            .includes(Post::special_comments)
                            .includes(Post::very_special_comment),
                    ),
                ),
            )
            .order(raw_expr::<String>(
                "comments.body, very_special_comments_posts.body",
            ))
            .filter(loco_orm::raw::condition("posts.id = 4"))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let plain: Vec<&Author> = authors.iter().map(|a| &**a).collect();
        check("L159", &plain);
        let post = &authors[0].posts()[0];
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
    // null`: both includes name the categorizations, one join reads them.
    let categories = || {
        ij_cat::Category::query()
            .includes(ij_cat::Category::categorizations)
            .includes(ij_cat::Category::categorizations.includes(ij_cat::Categorization::author))
            .filter(loco_orm::raw::condition("categorizations.id is not null"))
            .references(ij_cat::Category::categorizations)
    };
    check(
        "L59/0:assert_equal",
        &categories().count().on(&tx).await.unwrap(),
    );
    check(
        "L59/2:assert_equal",
        &categories().all().on(&tx).await.unwrap().len(),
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
            .includes(ij_cat::Category::categorizations.includes(ij_cat::Categorization::author))
            .includes(ij_cat::Category::categorizations.includes(ij_cat::Categorization::post))
            .filter(loco_orm::raw::condition("posts.id is not null"))
            .references(ij_cat::Categorization::post)
    };
    check(
        "L67/0:assert_equal",
        &categories().count().on(&tx).await.unwrap(),
    );
    check(
        "L67/2:assert_equal",
        &categories().all().on(&tx).await.unwrap().len(),
    );
}
