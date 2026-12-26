//! `relation/merging_test.rb` (D118).
//!
//! `merge` is `Query::merge` (same model) or `merge_joined` (a query of a joined model);
//! `rewhere`, `and`, `or` are `Query` methods too. Rails reads a relation as a value; here
//! that is the rows it loads.

use loco_orm::sql::{abs, raw_expr};
use loco_orm_conformance::ar::assoc::ag::{AgDev, AgDevComment, AgDevRating};
use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
use loco_orm_conformance::ar::assoc::{Author, Comment, Developer, Post};
use loco_orm_conformance::ar::ms::MsPopularPosts;
use loco_orm_conformance::ar::rq::{RqPost, RqPostsWithComments, RqPostsWithTags};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

/// `fixtures :developers, :comments, :authors, :author_addresses, :posts`
/// (`merging_test.rb:13`).
const FIXTURES: &[&str] = &[
    "developers",
    "comments",
    "authors",
    "author_addresses",
    "posts",
];

/// A relation as the oracle records it: its class and the rows it loads.
struct Rel<'a, M>(&'a str, &'a [M]);

impl<M: Ser> Ser for Rel<'_, M> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": self.0,
            "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
        })
    }
}

/// A `Developer` as Rails records it: its `last_name` is the column loco-orm reads as
/// `first_name` (the generated skeleton's name for it).
struct DevRows<'a>(&'a [Developer], bool);

impl Ser for DevRows<'_> {
    fn ser(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.0
                .iter()
                .map(|d| {
                    let mut v = loco_orm_conformance::ser::record(d);
                    if let Some(attrs) = v["attributes"].as_object_mut() {
                        // `select("developers.*")` reads both names; the default select reads one.
                        let name = if self.1 {
                            attrs.get("first_name").cloned()
                        } else {
                            attrs.remove("first_name")
                        };
                        if let Some(name) = name {
                            attrs.insert("last_name".into(), name);
                        }
                    }
                    v
                })
                .collect(),
        )
    }
}

/// `authors(:david, :mary, :bob)`.
async fn three(tx: &impl Executor) -> [Author; 3] {
    [
        Author::query().find(1).on(tx).await.unwrap(),
        Author::query().find(2).on(tx).await.unwrap(),
        Author::query().find(3).on(tx).await.unwrap(),
    ]
}

macro_rules! rel {
    ($class:literal, $query:expr, $tx:expr) => {
        Rel($class, &$query.all().on($tx).await.unwrap())
    };
}

/// The assertions every `merge_*_clause` test shares (`merging_test.rb:22-45`): the four
/// relations are built by the caller, `L` is the line of the first assertion.
macro_rules! clause_checks {
    ($tx:expr, $first:literal, $david:expr, $mary:expr, $bob:expr, $david_and_mary:expr, $mary_and_bob:expr, $lines:expr) => {{
        let tx = $tx;
        let (david, mary, bob) = ($david, $mary, $bob);
        let l: [&str; 16] = $lines;
        let dm = || $david_and_mary;
        let mb = || $mary_and_bob;
        check(l[0], &rel!("Author", dm(), tx));
        check(l[1], &rel!("Author", mb(), tx));

        check(
            l[2],
            &rel!(
                "Author",
                dm().merge(Author::filter(Author::id.eq(mary.id))),
                tx
            ),
        );
        check(
            l[3],
            &rel!(
                "Author",
                dm().merge(Author::query().rewhere(Author::id.eq(mary.id))),
                tx
            ),
        );

        check(
            l[4],
            &rel!(
                "Author",
                dm().merge(Author::filter(Author::id.eq(bob.id))),
                tx
            ),
        );
        check(
            l[5],
            &rel!(
                "Author",
                dm().merge(Author::query().rewhere(Author::id.eq(bob.id))),
                tx
            ),
        );

        check(
            l[6],
            &rel!(
                "Author",
                mb().merge(Author::filter(Author::id.in_list([david.id, bob.id]))),
                tx
            ),
        );

        check(l[7], &rel!("Author", dm().merge(mb()), tx));
        check(l[8], &rel!("Author", dm().and(mb()), tx));
        check(l[9], &rel!("Author", dm().or(mb()), tx));

        check(l[10], &rel!("Author", mb().merge(dm()), tx));
        check(l[11], &rel!("Author", dm().and(mb()), tx));
        check(l[12], &rel!("Author", dm().or(mb()), tx));

        let david_and_bob =
            || Author::filter(Author::id.eq(david.id)).or(Author::filter(Author::name.eq("Bob")));
        check(l[13], &rel!("Author", dm().merge(david_and_bob()), tx));
        check(l[14], &rel!("Author", dm().and(david_and_bob()), tx));
        check(l[15], &rel!("Author", dm().or(david_and_bob()), tx));
    }};
}

#[tokio::test]
async fn relation__merging__test_merge_in_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let [david, mary, bob] = three(&tx).await;
    clause_checks!(
        &tx,
        22,
        david.clone(),
        mary.clone(),
        bob.clone(),
        Author::filter(Author::id.in_list([david.id, mary.id])).order(Author::id.asc()),
        Author::filter(Author::id.in_list([mary.id, bob.id])).order(Author::id.asc()),
        [
            "L22", "L23", "L25", "L26", "L28", "L29", "L31", "L33", "L34", "L35", "L37", "L38",
            "L39", "L43", "L44", "L45",
        ]
    );
}

#[tokio::test]
async fn relation__merging__test_merge_between_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let [david, mary, bob] = three(&tx).await;
    clause_checks!(
        &tx,
        54,
        david.clone(),
        mary.clone(),
        bob.clone(),
        Author::filter(Author::id.between(david.id, mary.id)).order(Author::id.asc()),
        Author::filter(Author::id.between(mary.id, bob.id)).order(Author::id.asc()),
        [
            "L54", "L55", "L57", "L58", "L60", "L61", "L63", "L65", "L66", "L67", "L69", "L70",
            "L71", "L75", "L76", "L77",
        ]
    );
}

#[tokio::test]
async fn relation__merging__test_merge_or_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let [david, mary, bob] = three(&tx).await;
    clause_checks!(
        &tx,
        86,
        david.clone(),
        mary.clone(),
        bob.clone(),
        Author::filter(Author::id.eq(david.id))
            .or(Author::filter(Author::id.eq(mary.id)))
            .order(Author::id.asc()),
        Author::filter(Author::id.eq(mary.id))
            .or(Author::filter(Author::id.eq(bob.id)))
            .order(Author::id.asc()),
        [
            "L86", "L87", "L89", "L90", "L92", "L93", "L95", "L97", "L98", "L99", "L101", "L102",
            "L103", "L107", "L108", "L109",
        ]
    );
}

#[tokio::test]
async fn relation__merging__test_merge_not_in_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let [david, mary, bob] = three(&tx).await;
    let non_mary_and_bob = || Author::filter(Author::id.not_in_list([mary.id, bob.id]));
    check("L117", &rel!("Author", non_mary_and_bob(), &tx));
    check(
        "L119",
        &rel!(
            "Author",
            Author::filter(Author::id.eq(david.id)).merge(non_mary_and_bob()),
            &tx
        ),
    );
    check(
        "L121",
        &rel!(
            "Author",
            Author::filter(Author::id.eq(mary.id)).merge(non_mary_and_bob()),
            &tx
        ),
    );
}

#[tokio::test]
async fn relation__merging__test_merge_not_range_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let [david, mary, bob] = three(&tx).await;
    // `where.not(id: bob.id..Float::INFINITY)` is `NOT ("authors"."id" >= 3)`.
    let less_than_bob = || Author::filter(!Author::id.ge(bob.id)).order(Author::id.asc());
    check("L129", &rel!("Author", less_than_bob(), &tx));
    check(
        "L131",
        &rel!(
            "Author",
            Author::filter(Author::id.eq(david.id)).merge(less_than_bob()),
            &tx
        ),
    );
    check(
        "L133",
        &rel!(
            "Author",
            Author::filter(Author::id.eq(mary.id)).merge(less_than_bob()),
            &tx
        ),
    );
}

#[tokio::test]
async fn relation__merging__test_merge_doesnt_duplicate_same_clauses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A clause merged with itself is there once. The window starts at `authors(:david, ..)`.
    let (rows, sql) = Box::pin(capture(async {
        let [_, mary, bob] = three(&tx).await;
        let non_mary_and_bob = || Author::filter(Author::id.not_in_list([mary.id, bob.id]));
        non_mary_and_bob()
            .merge(non_mary_and_bob())
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check_sql("L142", &sql);
    let david = Author::query().find(1).on(&tx).await.unwrap();
    // The trace holds no rows for the two relations: each one is `[david]`.
    let is_david = |rows: Vec<Author>| rows.ser() == vec![david.clone()].ser();
    check_held(
        "L142/0:assert_equal",
        &["assert_equal"],
        is_david(rows.unwrap()),
    );
    // `Author.where("authors.id IN (?)", david)` is a raw SQL fragment; the typed equivalent
    // is the same condition without Rails' parentheses around the fragment.
    // `in_list` of one value is `= ?` (Rails' `ArrayHandler`); the raw fragment's `IN (?)` is this form.
    let only_david = || Author::filter(Author::id.in_list_nullable([Some(david.id)]));
    let (rows, sql) = capture(only_david().merge(only_david()).all().on(&tx)).await;
    check_sql("L160", &sql);
    check_held(
        "L160/0:assert_equal",
        &["assert_equal"],
        is_david(rows.unwrap()),
    );
}

#[tokio::test]
async fn relation__merging__test_relation_merging() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where("salary >= 80000")`, `where("id < 3")` and `order("id ASC")` are typed.
    let devs = Developer::filter(Developer::salary.ge(80000))
        .merge(Developer::query().limit(2))
        .merge(Developer::filter(Developer::id.lt(Id::new(3))).order(Developer::id.asc()));
    check("L167", &DevRows(&devs.all().on(&tx).await.unwrap(), false));
    // `.merge(Developer.select("developers.*"))`: a `Query` always reads its model's columns.
    let dev_with_count = Developer::query()
        .limit(1)
        .merge(Developer::query().order(Developer::id.desc()));
    check(
        "L170",
        &DevRows(&dev_with_count.all().on(&tx).await.unwrap(), true),
    );
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_arel_equalities_keeps_last_equality() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let devs = Developer::filter(Developer::salary.eq(80000))
        .merge(Developer::filter(Developer::salary.eq(9000)));
    check("L183", &DevRows(&devs.all().on(&tx).await.unwrap(), false));
    let devs = Developer::filter(Developer::salary.eq(80000)).rewhere(Developer::salary.eq(9000));
    check("L186", &DevRows(&devs.all().on(&tx).await.unwrap(), false));
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_arel_equalities_keeps_last_equality_with_non_attribute_left_hand(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let devs = Developer::filter(abs(Developer::salary).eq(80000))
        .merge(Developer::filter(abs(Developer::salary).eq(9000)));
    check("L194", &DevRows(&devs.all().on(&tx).await.unwrap(), false));
    let devs = Developer::filter(abs(Developer::salary).eq(80000))
        .rewhere(abs(Developer::salary).eq(9000));
    check("L197", &DevRows(&devs.all().on(&tx).await.unwrap(), false));
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order("comments.id DESC").merge(Post.eager_load(:last_comment)).merge(Post.all)` and
    // the other order.
    let by_comment = || RPost::query().order(raw_expr::<String>("comments.id DESC"));
    let first = by_comment()
        .merge(RPost::query().eager_load(RPost::last_comment))
        .merge(RPost::query())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let second = RPost::query()
        .eager_load(RPost::last_comment)
        .merge(by_comment())
        .merge(RPost::query())
        .all()
        .on(&tx)
        .await
        .unwrap();
    for posts in [first, second] {
        let post = posts.into_iter().find(|p| p.id.into_inner() == 1).unwrap();
        check("L207", &post.last_comment());
    }
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_locks() {
    // `lock` is `lock`; the lock survives the merge of a plain query.
    let cx = Cx::new(FIXTURES).await;
    let devs = Developer::filter(Developer::salary.ge(80000))
        .order(Developer::id.desc())
        .lock()
        .merge(Developer::query().limit(2));
    check("L213", &devs.locked());
    drop(cx);
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for (n, posts) in [
        Post::query().merge(Post::query().preload(Post::author)),
        Post::query().preload(Post::author).merge(Post::query()),
    ]
    .into_iter()
    .enumerate()
    {
        let (first, sql) = capture(posts.first().on(&tx)).await;
        let post = first.unwrap().unwrap();
        check(&format!("L218#{n}"), &sql.statements.len());
        check(&format!("L218#{n}/0:assert"), &post.author());
    }
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .joins(Comment::post)
        .filter(Comment::body.eq("Thank you for the welcome"))
        .merge_joined(Post::filter(Post::body.eq("Such a lovely day")));
    check("L224", &comments.count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_left_outer_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .joins(Comment::post)
        .filter(Comment::body.eq("Thank you for the welcome"))
        .merge_joined(
            Post::query()
                .left_joins(Post::author)
                .filter(Post::body.eq("Such a lovely day")),
        );
    check("L230", &comments.count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = Box::pin(capture(async {
        let post = Post::filter(Post::body.eq("Such a lovely day"))
            .order(Post::id.asc())
            .first()
            .on(&tx)
            .await?
            .unwrap();
        Comment::filter(Comment::body.eq("Thank you for the welcome"))
            .merge(post.related(Post::comments))
            .count()
            .on(&tx)
            .await
    }))
    .await;
    check("L238", &sql.statements.len());
    check("L238/0:assert_equal", &n.unwrap());
}

#[tokio::test]
async fn relation__merging__test_merge_collapses_wheres_from_the_lhs_only() {
    let cx = Cx::new(FIXTURES).await;
    let left = Post::filter(Post::title.eq("omg")).filter(Post::legacy_comments_count.eq(1));
    let right = Post::filter(Post::title.eq("wtf")).filter(Post::title.eq("bbq"));
    let sql = Sql::of(&left.merge(right), cx.db().dialect());
    check_relation_sql("L251", &sql);
    check_relation_sql("L252", &sql);
    check_relation_sql("L253", &sql);
}

#[tokio::test]
async fn relation__merging__test_merging_reorders_bind_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let merged = Post::filter(Post::title.eq(post.title.clone()))
        .merge(Post::filter(Post::id.eq(Id::new(1))))
        .order(Post::id.asc());
    check("L262", &merged.first().on(&tx).await.unwrap().unwrap());
}

/// `PostThatLoadsCommentsInAnAfterSaveHook`: `after_save { |post| post.comments.load }`.
#[model(table_name = "posts", callbacks)]
#[has_many(comments: AlteringComment, foreign_key = post_id)]
pub struct AfterSavePost {
    pub id: Id<AfterSavePost>,
    pub title: String,
    pub body: String,
}

impl Callbacks for AfterSavePost {
    async fn after_write<E: Executor>(&self, _op: Op, db: &E) -> loco_orm::Result<()> {
        self.related(Self::comments).all().on(db).await?;
        Ok(())
    }
}

/// `CommentThatAutomaticallyAltersPostBody`: `after_save { |comment| comment.post.update(body: ..) }`.
#[model(table_name = "comments", callbacks)]
#[belongs_to(post: AfterSavePost)]
pub struct AlteringComment {
    pub id: Id<AlteringComment>,
    pub post_id: Id<AfterSavePost>,
    pub body: String,
}

impl Callbacks for AlteringComment {
    async fn after_write_in<E: Primary + loco_orm::Lockable>(
        &self,
        _op: Op,
        db: &E,
    ) -> loco_orm::Result<()> {
        // A hook's executor takes no write that runs callbacks, so the post is written without its
        // `after_save`, which only loads the comments again.
        Post::filter(Post::id.eq(Id::new(*self.post_id.get())))
            .change()
            .set(Post::body, "Automatically altered")
            .update_all()
            .on(db)
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn relation__merging__test_merging_compares_symbols_and_strings_as_equal() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = AfterSavePost::new()
        .set(AfterSavePost::title, "First Post")
        .set(AfterSavePost::body, "Blah blah blah.")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (comment, _) = post
        .related(AfterSavePost::comments)
        .filter(AlteringComment::body.eq("First comment!"))
        .first_or_create(AlteringComment::new().set(AlteringComment::body, "First comment!"))
        .on(&tx)
        .await
        .unwrap();
    check("L267", &comment.body);
}

/// Whether a query reads from a derived table (`Relation#from_clause` is not empty).
fn has_from<M: loco_orm::Model, S, L: loco_orm::load::LoadSet<M>>(
    query: &Query<M, S, L>,
    dialect: loco_orm::Dialect,
) -> bool {
    Sql::of(query, dialect).only().contains(" FROM (SELECT ")
}

/// `Post.all.merge(Post.from("posts"))`: the merged relation's `from` is taken (the typed
/// spelling of a `from` is a query of the same model, `from_query`).
#[tokio::test]
async fn relation__merging__test_merging_with_from_clause() {
    let cx = Cx::new(FIXTURES).await;
    let dialect = cx.db().dialect();
    let relation = Post::query();
    check("L272/1:assert", &!has_from(&relation, dialect));
    let relation = relation.merge(Post::query().from_query(Post::query()));
    check("L274/1:refute", &!has_from(&relation, dialect));
}

/// `Comment.joins(:post).merge(Post.from("posts")).first`: another class's `from` is not taken,
/// the statement reads `comments` as usual.
#[tokio::test]
async fn relation__merging__test_merging_with_from_clause_on_different_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (comment, sql) = capture(
        Comment::query()
            .joins(Comment::post)
            .merge_joined(Post::query().from_query(Post::query()))
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L278", &sql);
    check("L278", &comment.unwrap());
}

#[tokio::test]
async fn relation__merging__test_merging_annotations_respects_merge_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Post::query()
            .annotate("foo")
            .merge(Post::query().annotate("bar"))
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L292", &sql);
    let (_, sql) = capture(
        Post::query()
            .annotate("bar")
            .merge(Post::query().annotate("foo"))
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L295", &sql);
    let (_, sql) = capture(
        Post::query()
            .annotate("foo")
            .annotate("bar")
            .merge(Post::query().annotate("baz").annotate("qux"))
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L298", &sql);
}

#[tokio::test]
async fn relation__merging__test_merging_duplicated_annotations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = || Post::query().annotate("foo");
    // `posts.merge(posts).uniq!(:annotate)`: a merge keeps an annotation once, no call removes repeats.
    let (_, sql) = capture(posts().merge(posts()).all().on(&tx)).await;
    check_sql("L305", &sql);
    let (_, sql) = capture(posts().merge(posts()).all().on(&tx)).await;
    check_sql("L309", &sql);
    let (_, sql) = capture(
        Post::query()
            .annotate("foo")
            .merge(Post::query().annotate("bar"))
            .merge(posts())
            .all()
            .on(&tx),
    )
    .await;
    check_sql("L312", &sql);
    let (_, sql) = capture(
        Post::query()
            .annotate("bar")
            .merge(Post::query().annotate("foo"))
            .merge(posts())
            .all()
            .on(&tx),
    )
    .await;
    check_sql("L315", &sql);
}

#[tokio::test]
async fn relation__merging__test_relation_merging_with_skip_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let merged = Post::query().merge(Post::query().skip_query_cache());
    check("L234", &merged.skips_query_cache());
    drop(cx);
}

// ---- MergingDifferentRelationsTest -----------------------------------------------------

#[tokio::test]
async fn relation__merging__test_merging_where_relations() {
    let cx = Cx::new(&["posts", "authors", "author_addresses", "developers"]).await;
    let tx = cx.tx().await;
    let ids = Post::filter(Post::body.eq("hello"))
        .joins(Post::author)
        .merge_joined(Author::filter(Author::name.eq("Bob")))
        .order(Post::id.asc())
        .select(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L328",
        &ids.into_iter().map(Id::into_inner).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn relation__merging__test_merging_order_relations() {
    let cx = Cx::new(&["posts", "authors", "author_addresses", "developers"]).await;
    let tx = cx.tx().await;
    for (line, by_name) in [
        // `Author.order(:name)`
        ("L337", Author::query().order(Author::name)),
        // `Author.order("name")`
        ("L343", Author::query().order(raw_expr::<String>("name"))),
    ] {
        let names = Post::query()
            .limit(3)
            .joins(Post::author)
            .filter(Author::name.ne("David"))
            .merge_joined(by_name)
            .select(Author::name)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check(line, &names);
    }
}

#[tokio::test]
async fn relation__merging__test_merging_order_relations_using_a_hash_argument() {
    let cx = Cx::new(&["posts", "authors", "author_addresses", "developers"]).await;
    let tx = cx.tx().await;
    let names = Post::query()
        .limit(4)
        .joins(Post::author)
        .filter(Author::name.ne("David"))
        .merge_joined(Author::query().order(Author::name.desc()))
        .select(Author::name)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L351", &names);
}

#[tokio::test]
async fn relation__merging__test_relation_merging_using_a_proc_argument() {
    let cx = Cx::new(&["developers", "authors", "author_addresses", "posts"]).await;
    let tx = cx.tx().await;
    let dev = AgDev::filter(AgDev::name.eq("Jamis"))
        .order(AgDev::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post = Post::query()
        .order(Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment_1 = dev
        .assoc(AgDev::comments)
        .create(
            AgDevComment::new()
                .set(AgDevComment::post_id, *post.id.get())
                .set(AgDevComment::body, "I'm Jamis"),
        )
        .on(&tx)
        .await
        .unwrap();
    let rating_1 = comment_1
        .assoc(AgDevComment::ratings)
        .create(AgDevRating::new())
        .on(&tx)
        .await
        .unwrap();
    let comment_2 = dev
        .assoc(AgDev::comments)
        .create(
            AgDevComment::new()
                .set(AgDevComment::post_id, *post.id.get())
                .set(AgDevComment::body, "I'm John"),
        )
        .on(&tx)
        .await
        .unwrap();
    comment_2
        .assoc(AgDevComment::ratings)
        .create(AgDevRating::new())
        .on(&tx)
        .await
        .unwrap();
    let ratings = dev.related(AgDev::ratings).all().on(&tx).await.unwrap();
    check("L363", &ratings);
    let _ = rating_1;
}

#[tokio::test]
async fn relation__merging__test_merging_where_relation_having_arel_equality_with_null_relation() {
    let cx = Cx::new(FIXTURES).await;
    let arel_relation = || Post::filter(abs(Post::tags_count).eq(0));
    let merged = arel_relation().merge(arel_relation().none());
    let sql = Sql::of(&merged, cx.db().dialect());
    check_relation_sql("L371", &sql);
}

#[tokio::test]
async fn relation__merging__test_merging_relation_with_common_table_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.with(posts_with_tags: ..).from("posts_with_tags AS posts")`, merged into the posts
    // with legacy comments.
    let posts_with_tags = RqPost::query().from_cte(&RqPost::with_tags_cte());
    let posts_with_comments = RqPost::filter(RqPost::legacy_comments_count.gt(0));
    let ids = posts_with_comments
        .merge(posts_with_tags)
        .order(RqPost::id.asc())
        .select(RqPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L380",
        &ids.iter().map(|id| *id.get()).collect::<Vec<i64>>(),
    );
}

#[tokio::test]
async fn relation__merging__test_merging_multiple_relations_with_common_table_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let with_tags = RqPost::query().with_cte(&RqPost::with_tags_cte());
    let with_comments = RqPost::query().with_cte(&Query::<RqPostsWithComments>::cte(
        RqPost::filter(RqPost::legacy_comments_count.gt(0)).select((
            RqPost::id,
            RqPost::tags_count,
            RqPost::legacy_comments_count,
        )),
    ));
    // `.joins("JOIN posts_with_tags pwt ON .. JOIN posts_with_comments pwc ON ..")`
    let ids = with_comments
        .merge(with_tags)
        .join_on::<RqPostsWithTags, _, _>(RqPostsWithTags::id.eq(RqPost::id))
        .join_on::<RqPostsWithComments, _, _>(RqPostsWithComments::id.eq(RqPost::id))
        .order(RqPost::id.asc())
        .select(RqPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L389",
        &ids.iter().map(|id| *id.get()).collect::<Vec<i64>>(),
    );
}

#[tokio::test]
async fn relation__merging__test_relation_merger_leaves_to_database_to_decide_what_to_do_when_multiple_ctes_with_same_alias_are_passed(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let columns = (
        RqPost::id,
        RqPost::tags_count,
        RqPost::legacy_comments_count,
    );
    let posts_with_tags = RqPost::query().with_cte(&Query::<MsPopularPosts>::cte(
        RqPost::filter(RqPost::tags_count.gt(0)).select(columns),
    ));
    let posts_with_comments = RqPost::query().with_cte(&Query::<MsPopularPosts>::cte(
        RqPost::filter(RqPost::legacy_comments_count.gt(0)).select(columns),
    ));
    // `.joins("JOIN popular_posts pp ON pp.id = posts.id")`: both definitions are sent.
    let loaded = posts_with_tags
        .merge(posts_with_comments)
        .join_on::<MsPopularPosts, _, _>(MsPopularPosts::id.eq(RqPost::id))
        .all()
        .on(&tx)
        .await;
    check_err("L397", &loaded);
}

#[tokio::test]
async fn relation__merging__test_relation_to_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query().first().on(&tx).await.unwrap().unwrap();
    let sql = Sql::of(&post.related(Post::comments), cx.db().dialect());
    check_relation_sql("L176", &sql);
}

/// The `ORDER BY` text of a merged relation (Rails `order_values`, one string per order term).
fn order_terms(query: &impl loco_orm_conformance::sql::Renders, cx: &Cx) -> Vec<String> {
    let sql = loco_orm_conformance::sql::Sql::of(query, cx.db().dialect());
    let text = sql.only().to_owned();
    vec![text.rsplit_once(" ORDER BY ").unwrap().1.to_owned()]
}

#[tokio::test]
async fn relation__merging__test_merging_with_order_with_binds() {
    let cx = Cx::new(FIXTURES).await;
    // `Post.order([Arel.sql("title LIKE ?"), "%suffix"])`: the values are written in place.
    let text = loco_orm::raw::condition("title LIKE ?")
        .bind("%suffix".to_owned())
        .sanitized(cx.db().dialect())
        .unwrap();
    let relation =
        Post::query().merge(Post::query().order(loco_orm::sql::raw_expr::<String>(&text)));
    check("L283", &order_terms(&relation, &cx));
}

#[tokio::test]
async fn relation__merging__test_merging_with_order_without_binds() {
    let cx = Cx::new(FIXTURES).await;
    let relation = Post::query()
        .merge(Post::query().order(loco_orm::sql::raw_expr::<String>("title LIKE '%?'")));
    check("L288", &order_terms(&relation, &cx));
}
