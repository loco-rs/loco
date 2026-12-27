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
    let cool = CoolCar::order_using_new_style()
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1812", &cool.and_then(|c| c.name));
    let fast = fast_order_using_new_style(FastCar::query())
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1813", &fast.and_then(|c| c.name));
}

#[tokio::test]
async fn relations__test_unscoped_block_style() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    // `CoolCar.unscoped { CoolCar.order_using_new_style .. }`: inside the block the class starts from the scope's query.
    let cool_cars = CoolCar::unscoped().scoping();
    let fast_cars = FastCar::unscoped().scoping();
    let cool = order_by_name(cool_cars.all())
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1829", &cool.and_then(|c| c.name));
    let fast = fast_order_using_new_style(fast_cars.all())
        .limit(1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1830", &fast.and_then(|c| c.name));
}

/// `FastCar.order_using_new_style`: the scope of `Car`, `order("name asc")`.
fn fast_order_using_new_style(q: Query<FastCar>) -> Query<FastCar> {
    q.order(FastCar::name.asc())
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
    let titles = [
        Some("Welcome to the weblog"),
        Some("So I was thinking"),
        None,
    ];
    let posts = Post::query().filter(Post::title.in_list_nullable(titles));
    check("L2389", &posts.clone().count().on(&tx).await);
    check("L2390", &posts.unscope(Post::title).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_unscope_with_double_dot_where() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let posts = Post::query().filter(Post::id.in_range(Id::new(1)..=Id::new(2)));
    check("L2396", &posts.clone().count().on(&tx).await);
    check("L2397", &posts.unscope(Post::id).count().on(&tx).await);
}

#[tokio::test]
async fn relations__test_unscope_with_triple_dot_where() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let posts = Post::query().filter(Post::id.in_range(Id::new(1)..Id::new(3)));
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
    // `except` is `unscope`; `relation.scoping { Post.except(..) }` starts from the scope.
    let scope = relation().scoping();
    let author_posts = relation().unscope((Clause::Order, Clause::Limit));
    check("L1769", &sort(author_posts.all().on(&tx).await));
    let scoped = scope.all().unscope((Clause::Order, Clause::Limit));
    check("L1770", &sort(scoped.all().on(&tx).await));
    let all = relation().unscope((Clause::Where, Clause::Order, Clause::Limit));
    check("L1773", &sort(all.all().on(&tx).await));
    let scoped = scope
        .all()
        .unscope((Clause::Where, Clause::Order, Clause::Limit));
    check("L1774", &sort(scoped.all().on(&tx).await));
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
    let scope = relation().scoping();
    let author_posts = relation().only([Clause::Where]);
    check("L1782", &sort(author_posts.all().on(&tx).await));
    let scoped = scope.all().only([Clause::Where]);
    check("L1783", &sort(scoped.all().on(&tx).await));
    let all_posts = relation().only([Clause::Order]);
    check("L1786", &all_posts.all().on(&tx).await);
    let scoped = scope.all().only([Clause::Order]);
    check("L1787", &scoped.all().on(&tx).await);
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

/// The mark `extending(Post::NamedExtension)` puts on the query.
struct Named;
impl Extension for Named {
    const NAME: &'static str = "Post::NamedExtension";
}

/// The mark of `extending do .. end`.
struct Anonymous;
impl Extension for Anonymous {
    const NAME: &'static str = "";
}

/// What the extension's method answers when the query carries the mark `E`: a trait is on every `Query<Post>`, so it is the
/// mark that tells an extended query.
fn extended_author<E: Extension>(relation: &Query<Post>) -> Option<&'static str> {
    relation.is_extended_by::<E>().then(|| relation.author())
}

#[tokio::test]
async fn relations__test_anonymous_extension() {
    let _cx = Cx::new(&["posts"]).await;
    let relation = Post::query()
        .filter(Post::author_id.eq(Id::new(1)))
        .order(Post::id.asc())
        .extending::<Anonymous>();
    check("L1797", &extended_author::<Anonymous>(&relation));
    check("L1798", &extended_author::<Anonymous>(&relation.limit(1)));
}

#[tokio::test]
async fn relations__test_named_extension() {
    let _cx = Cx::new(&["posts"]).await;
    let relation = Post::query()
        .filter(Post::author_id.eq(Id::new(1)))
        .order(Post::id.asc())
        .extending::<Named>();
    check("L1803", &extended_author::<Named>(&relation));
    check("L1804", &extended_author::<Named>(&relation.limit(1)));
}

// ---- unscope over STI `Post` / `Comment` (the `t3` family, records compared whole) ----

mod sti {
    use loco_orm_conformance::ar::assoc::q3::Relation;
    use loco_orm_conformance::ar::assoc::t3::{Comment, Post};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

    /// `assert_empty relation`: the oracle records the verdict as the inner 1.
    async fn empty<S>(key: &str, q: &Query<Comment, S>, tx: &Transaction<'_>) {
        let verdict = q.clone().is_empty().on(tx).await.unwrap();
        check(&format!("{key}/1:assert"), &verdict);
    }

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
        let p1 = || Post::filter(Post::id.eq(Id::new(1)));
        let p2 = || Post::filter(Post::id.eq(Id::new(2)));
        let sql = |q: Query<Post>| Sql::of(&q, cx.db().dialect());
        // `assert_not_equal p1, p2`: two relations not loaded, told apart by what they send.
        let differ = sql(p1()).binds != sql(p2()).binds;
        check_held("L2302", &["refute_equal"], differ);
        // `where(post: p1)` is `post_id IN (p1)`.
        let of = |p: Query<Post>| Comment::post_id.in_query(p.select(Post::id));
        let comments = Comment::filter(of(p1()))
            .unscope(Comment::post_id)
            .filter(of(p2()));
        let comments = rel(comments.all().on(&tx).await).unwrap();
        let firsts = async |p: Query<Post>| {
            let post = p.first().on(&tx).await.unwrap().unwrap();
            rel(post.related(Post::comments).all().on(&tx).await).unwrap()
        };
        let other = firsts(p1()).await;
        check("L2306", &(other.1 != comments.1).then_some(&comments));
        check("L2307#0", &comments);
        check("L2307#0", &firsts(p2()).await);
    }

    #[tokio::test]
    async fn relations__test_unscope_with_table_name_qualified_column() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let comments = Comment::query()
            .joins(Comment::post)
            .filter(Post::id.eq(Id::new(2)));
        check("L2352", &rel(comments.clone().all().on(&tx).await));
        let comments = comments.filter(Comment::id.eq(Id::new(1)));
        empty("L2355", &comments, &tx).await;
        // `unscope(where: :"posts.id")`.
        let comments = comments.unscope(Post::id);
        check("L2358", &rel(comments.all().on(&tx).await));
    }

    #[tokio::test]
    async fn relations__test_unscope_with_table_name_qualified_hash() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let comments = Comment::query()
            .joins(Comment::post)
            .filter(Post::id.eq(Id::new(2)));
        check("L2363", &rel(comments.clone().all().on(&tx).await));
        let comments = comments.filter(Comment::id.eq(Id::new(1)));
        empty("L2366", &comments, &tx).await;
        // `unscope(where: { posts: :id })`: the typed column names its table.
        let comments = comments.unscope(Post::id);
        check("L2369", &rel(comments.all().on(&tx).await));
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
        // `Comment.merge(p0).unscope(where: :author_id).where(post: p1)`. A condition on another
        // model needs its table in the query, so the comments join their post, a join Rails does not write; every comment has one.
        let comments = Comment::query()
            .joins(Comment::post)
            .merge_joined(p0())
            .unscope(Post::author_id)
            .filter(Comment::post_id.in_query(p1().select(Post::id)));
        let comments = rel(comments.all().on(&tx).await).unwrap();
        let firsts = async |p: Query<Post>| {
            let post = p.first().on(&tx).await.unwrap().unwrap();
            rel(post.related(Post::comments).all().on(&tx).await).unwrap()
        };
        let other = firsts(p0()).await;
        check("L2319", &(other.1 != comments.1).then_some(&comments));
        check("L2320#0", &comments);
        check("L2320#0", &firsts(p1()).await);
    }

    #[tokio::test]
    async fn relations__test_unscope_with_aliased_column() {
        // `alias_attribute :text, :body`: a second name of the column, a local one here (a model's own is an associated
        // const beside its columns).
        let text = Post::body;
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let in_order = |r: loco_orm::Result<Vec<Post>>| r.map(|v| Relation("Post", v));
        let by_mary = Post::filter(Post::author_id.eq(Id::new(2)))
            .filter(text.eq("hullo"))
            .order(Post::id.asc());
        check("L2344", &in_order(by_mary.clone().all().on(&tx).await));
        // `unscope(where: :"posts.text")`.
        let by_mary = by_mary.unscope(text);
        check("L2347", &in_order(by_mary.all().on(&tx).await));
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
        .merge(CoolCar::query().order(CoolCar::id.asc()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1820", &car1.and_then(|c| c.name));
    let scope = FastCar::query().order(FastCar::id.desc()).scoping();
    let car2 = scope
        .all()
        .merge(FastCar::query().order(FastCar::id.asc()))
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
