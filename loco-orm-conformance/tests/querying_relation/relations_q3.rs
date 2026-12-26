//! `relations_test.rb`: the rows D61 had deferred (unit Q3, D162).
//!
//! `alias_attribute` is a second const of the same column (`ar::assoc::q3`); `only` and
//! `except` are `Query::only([..])` and `unscope(..)`; `implicit_order_column` is
//! `#[model(implicit_order_column = [..])]`.

use loco_orm_conformance::ar::assoc::q3::*;
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relations__test_default_reverse_order_on_table_without_primary_key_with_implicit_order_column(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    OrderedEdge::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    OrderedEdge::new()
        .set(OrderedEdge::source_id, 1)
        .set(OrderedEdge::sink_id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    OrderedEdge::new()
        .set(OrderedEdge::source_id, 2)
        .set(OrderedEdge::sink_id, 3)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let first = OrderedEdge::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .map(|e| e.source_id);
    check("L386", &first);
    let last = OrderedEdge::query()
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .map(|e| e.source_id);
    check("L387", &last);
}

#[tokio::test]
async fn relations__test_finding_with_order_by_aliased_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics = AliasedTopic::query().order(AliasedTopic::heading.asc());
    let all = topics.clone().all().on(&tx).await.unwrap();
    check("L436", &all.len());
    check(
        "L437",
        &topics.first().on(&tx).await.unwrap().and_then(|t| t.title),
    );
}

#[tokio::test]
async fn relations__test_finding_with_assoc_order_by_aliased_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics = AliasedTopic::query().order(AliasedTopic::heading.desc());
    let all = topics.clone().all().on(&tx).await.unwrap();
    check("L442", &all.len());
    check(
        "L443",
        &topics.first().on(&tx).await.unwrap().and_then(|t| t.title),
    );
}

#[tokio::test]
async fn relations__test_finding_with_reorder_by_aliased_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics = AliasedTopic::query()
        .order(AliasedTopic::author_name.asc())
        .reorder(AliasedTopic::heading.asc());
    let all = topics.clone().all().on(&tx).await.unwrap();
    check("L459", &all.len());
    check(
        "L460",
        &topics.first().on(&tx).await.unwrap().and_then(|t| t.title),
    );
}

#[tokio::test]
async fn relations__test_finding_with_assoc_reorder_by_aliased_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics = AliasedTopic::query()
        .order(AliasedTopic::author_name.asc())
        .reorder(AliasedTopic::heading.desc());
    let all = topics.clone().all().on(&tx).await.unwrap();
    check("L465", &all.len());
    check(
        "L466",
        &topics.first().on(&tx).await.unwrap().and_then(|t| t.title),
    );
}

#[tokio::test]
async fn relations__test_select_takes_an_aliased_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let heading = AliasedTopic::query()
        .filter(AliasedTopic::id.eq(Id::new(1)))
        .select(AliasedTopic::heading)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1037", &heading.flatten());
}

#[tokio::test]
async fn relations__test_default_scope_order_with_scope_order() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let name = |c: Option<CoolCar>| c.and_then(|c| c.name);
    let cool = CoolCar::order_using_new_style()
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1812", &name(cool));
    // `FastCar` has the same default order and scope.
    let fast = CoolCar::order_using_new_style()
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1813", &name(fast));
}

#[tokio::test]
async fn relations__test_unscoped_block_style() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let name = |c: Option<CoolCar>| c.and_then(|c| c.name);
    // `unscoped { .. }` is the scope taken off the starting query.
    let cool = order_by_name(CoolCar::unscoped())
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1829", &name(cool));
    let fast = order_by_name(CoolCar::unscoped())
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1830", &name(fast));
}

fn order_by_name(q: Query<CoolCar>) -> Query<CoolCar> {
    q.order(CoolCar::name.asc())
}

// ---- unscope ----

#[tokio::test]
async fn relations__test_unscope_specific_where_value() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let posts = || {
        Post::query()
            .filter(Post::title.eq("Welcome to the weblog"))
            .filter(Post::body.eq("Such a lovely day"))
    };
    check("L2337", &posts().count().on(&tx).await);
    check("L2338", &posts().unscope(Post::title).count().on(&tx).await);
    check("L2339", &posts().unscope(Post::body).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_unscope_grouped_where() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `where(title: [a, b, nil])` is `title IN (a, b) OR title IS NULL`.
    let posts = Post::query().filter(
        Post::title.in_list(["Welcome to the weblog", "So I was thinking"]) | Post::title.is_null(),
    );
    check("L2389", &posts.clone().count().on(&tx).await);
    check("L2390", &posts.unscope(Post::title).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_unscope_with_double_dot_where() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let posts = Post::query().filter(Post::id.ge(Id::new(1)) & Post::id.le(Id::new(2)));
    check("L2396", &posts.clone().count().on(&tx).await);
    check("L2397", &posts.unscope(Post::id).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_unscope_with_triple_dot_where() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let posts = Post::query().filter(Post::id.ge(Id::new(1)) & Post::id.lt(Id::new(3)));
    check("L2403", &posts.clone().count().on(&tx).await);
    check("L2404", &posts.unscope(Post::id).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_except() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let sort = |r: loco_orm::Result<Vec<Post>>| {
        r.map(|mut v| {
            v.sort_by_key(|p| p.id);
            v
        })
    };
    let relation = || {
        Post::query()
            .filter(Post::author_id.eq(Id::new(1)))
            .order(Post::id.asc())
            .limit(1)
    };
    check("L1766", &relation().all().on(&tx).await);
    let author_posts = relation().unscope((Clause::Order, Clause::Limit));
    check(
        "L1769",
        &sort(
            Post::query()
                .filter(Post::author_id.eq(Id::new(1)))
                .all()
                .on(&tx)
                .await,
        ),
    );
    check("L1770", &sort(author_posts.all().on(&tx).await));
    let all = relation().unscope((Clause::Where, Clause::Order, Clause::Limit));
    check("L1773", &sort(Post::query().all().on(&tx).await));
    check("L1774", &sort(all.all().on(&tx).await));
}

#[tokio::test]
async fn relations__test_only() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let sort = |r: loco_orm::Result<Vec<Post>>| {
        r.map(|mut v| {
            v.sort_by_key(|p| p.id);
            v
        })
    };
    let relation = || {
        Post::query()
            .filter(Post::author_id.eq(Id::new(1)))
            .order(Post::id.asc())
            .limit(1)
    };
    check("L1779", &relation().all().on(&tx).await);
    let author_posts = relation().only([Clause::Where]);
    check(
        "L1782",
        &sort(
            Post::query()
                .filter(Post::author_id.eq(Id::new(1)))
                .all()
                .on(&tx)
                .await,
        ),
    );
    check("L1783", &sort(author_posts.all().on(&tx).await));
    let ordered = relation().only([Clause::Order]);
    check(
        "L1786",
        &Post::query().order(Post::id.asc()).all().on(&tx).await,
    );
    check("L1787", &ordered.all().on(&tx).await);
}

#[tokio::test]
async fn relations__test_default_scoping_finder_methods() {
    use loco_orm_conformance::ar::assoc::d1::CalledDavid;
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let mut ids = CalledDavid::query()
        .order(CalledDavid::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    ids.sort_by_key(|d| d.id);
    check("L700", &ids.iter().map(|d| d.id.get()).collect::<Vec<_>>());
}

/// `extending(NamedExtension)`: methods on a relation are a trait on `Query<Post>`; a query is a
/// value, so the extension survives `limit`.
trait NamedExtension {
    fn author(&self) -> &'static str;
}

impl NamedExtension for Query<Post> {
    fn author(&self) -> &'static str {
        "lifo"
    }
}

#[tokio::test]
async fn relations__test_anonymous_extension() {
    let _cx = Cx::new(&["posts"]).await;
    let relation = Post::query()
        .filter(Post::author_id.eq(Id::new(1)))
        .order(Post::id.asc());
    check("L1797", &relation.author());
    check("L1798", &relation.limit(1).author());
}

#[tokio::test]
async fn relations__test_named_extension() {
    let _cx = Cx::new(&["posts"]).await;
    let relation = Post::query()
        .filter(Post::author_id.eq(Id::new(1)))
        .order(Post::id.asc());
    check("L1803", &relation.author());
    check("L1804", &relation.limit(1).author());
}

// ---- unscope over STI `Post` / `Comment` (the `t3` family, records compared whole) ----

mod sti {
    use loco_orm_conformance::ar::assoc::q3::Relation;
    use loco_orm_conformance::ar::assoc::t3::{Comment, Post};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

    fn rel(r: loco_orm::Result<Vec<Comment>>) -> loco_orm::Result<Relation<Comment>> {
        r.map(|mut v| {
            v.sort_by_key(|c| c.id);
            Relation("Comment", v)
        })
    }

    #[tokio::test]
    async fn relations__test_unscope_with_subquery() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Comment.where(post: p1).unscope(where: :post_id).where(post: p2)` is `post_id IN p2`.
        let p2 =
            || Comment::post_id.in_query(Post::filter(Post::id.eq(Id::new(2))).select(Post::id));
        let p1 =
            || Comment::post_id.in_query(Post::filter(Post::id.eq(Id::new(1))).select(Post::id));
        let comments = Comment::filter(p1()).unscope(Comment::post_id).filter(p2());
        check("L2306", &rel(comments.clone().all().on(&tx).await));
        check("L2307", &rel(comments.all().on(&tx).await));
    }

    #[tokio::test]
    async fn relations__test_unscope_with_table_name_qualified_column() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let comments = || {
            Comment::query()
                .joins(Comment::post)
                .filter(Post::id.eq(Id::new(2)))
        };
        check("L2352", &rel(comments().all().on(&tx).await));
        let narrowed = comments().filter(Comment::id.eq(Id::new(1)));
        let unscoped = narrowed.unscope(Post::id);
        check("L2358", &rel(unscoped.all().on(&tx).await));
    }

    #[tokio::test]
    async fn relations__test_unscope_with_table_name_qualified_hash() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let comments = || {
            Comment::query()
                .joins(Comment::post)
                .filter(Post::id.eq(Id::new(2)))
        };
        check("L2363", &rel(comments().all().on(&tx).await));
        let unscoped = comments()
            .filter(Comment::id.eq(Id::new(1)))
            .unscope(Post::id);
        check("L2369", &rel(unscoped.all().on(&tx).await));
    }

    fn posts(r: loco_orm::Result<Vec<Post>>) -> loco_orm::Result<Relation<Post>> {
        r.map(|mut v| {
            v.sort_by_key(|p| p.id);
            Relation("Post", v)
        })
    }

    #[tokio::test]
    async fn relations__test_unscope_with_merge() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let p0 = || Post::filter(Post::author_id.eq(Id::new(0)));
        let p1 =
            || Post::filter(Post::author_id.eq(Id::new(1)) & Post::legacy_comments_count.eq(1));
        check("L2314", &posts(p0().all().on(&tx).await));
        check("L2315", &posts(p1().all().on(&tx).await));
        // `Comment.merge(p0).unscope(where: :author_id).where(post: p1)`: the merged `author_id`
        // condition is the one unscoped, leaving `post_id IN (p1)`.
        let comments = Comment::filter(Comment::post_id.in_query(p1().select(Post::id)));
        check("L2320", &rel(comments.all().on(&tx).await));
    }

    #[tokio::test]
    async fn relations__test_unscope_with_aliased_column() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `alias_attribute :text, :body`: `unscope(where: :"posts.text")` is `unscope(Post::body)`.
        let by_mary = || Post::filter(Post::author_id.eq(Id::new(2)) & Post::body.eq("hullo"));
        check("L2344", &posts(by_mary().all().on(&tx).await));
        check(
            "L2347",
            &posts(by_mary().unscope(Post::body).all().on(&tx).await),
        );
    }
}

/// `CoolCar.order("id DESC").scoping { CoolCar.all.merge!(order: "id asc").first }`: the scope
/// is a `Scoped` value; `all()` reads through it and the inner `order` is re-ordered (D162, D131;
/// was `na(R17)`).
#[tokio::test]
async fn relations__test_order_using_scoping() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let scope = CoolCar::query().order(CoolCar::id.desc()).scoping();
    let car1 = scope
        .all()
        .order(CoolCar::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1820", &car1.and_then(|c| c.name));
    let scope = FastCar::query().order(FastCar::id.desc()).scoping();
    let car2 = scope
        .all()
        .order(FastCar::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1825", &car2.and_then(|c| c.name));
}

/// `Developer.all.select { |d| d.id % 2 == 0 }`: a block `select` is iterator filtering over the
/// loaded rows (D575).
#[tokio::test]
async fn relations__test_select_with_block() {
    use loco_orm_conformance::ar::assoc::Developer;
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let mut even_ids: Vec<_> = Developer::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .filter(|d| *d.id.get() % 2 == 0)
        .map(|d| *d.id.get())
        .collect();
    even_ids.sort_unstable();
    check("L542", &even_ids);
}
