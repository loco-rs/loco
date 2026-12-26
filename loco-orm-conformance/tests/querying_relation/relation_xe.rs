//! `relation_test.rb`, the rows that read a fresh relation's values (XE sprint): `Query::values` and the
//! readers beside it. `Relation::SINGLE_VALUE_METHODS` / `MULTI_VALUE_METHODS` are the fields of `QueryValues`;
//! a value the query does not carry as state (`strict_loading` is a type marker, `includes` / `eager_load` /
//! `preload` / `includes` are typed loads) reads as none / empty.
use loco_orm::sql::raw_expr;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;

/// Rails' `FakeKlass`.
#[model(table_name = "posts")]
pub struct XeKlass {
    pub id: Id<XeKlass>,
    pub foo: Option<String>,
}

fn syms(names: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<Sym> {
    names.into_iter().map(|n| Sym::new(n.as_ref())).collect()
}

#[tokio::test]
async fn relation__test_initialize_single_values() {
    let _cx = Cx::new(&[]).await;
    let q = XeKlass::query();
    let v = q.values();
    // `limit offset lock readonly reordering strict_loading reverse_order distinct skip_query_cache`
    check("L29", &v.limit);
    check("L29", &v.offset);
    check("L29", &v.lock);
    check("L29", &v.readonly);
    check("L29", &v.reordering);
    check("L29", &v.strict_loading);
    check("L29", &v.reverse_order);
    check("L29", &v.distinct);
    check("L29", &v.skip_query_cache);
    // `create_with_value` is `{}`, frozen.
    let create_with: serde_json::Map<String, serde_json::Value> = q
        .create_with_values()
        .iter()
        .map(|(k, _)| ((*k).to_owned(), serde_json::Value::Null))
        .collect();
    check("L32", &serde_json::Value::Object(create_with));
    unchecked(
        "L33",
        &["assert_predicate"],
        "frozen: the reader returns a copy",
    );
}

/// `includes`, `eager_load`, `preload`, `select` and `group` change the type of the query, which
/// holds no list of them.
const IN_THE_TYPE: &str = "part of the query's type, not a value it holds";

/// The values of the 14 `MULTI_VALUE_METHODS`, in Rails' order; `None` for one that is a type.
fn multi_values(q: &Query<XeKlass>) -> Vec<Option<Vec<Sym>>> {
    let v = q.values();
    let held = vec![
        syms(q.order_values(loco_orm::Dialect::Sqlite).unwrap()),
        syms(v.joins.iter()),
        syms(v.left_outer_joins.iter()),
        syms(v.references.iter()),
        syms(v.extending.iter()),
        v.unscope
            .iter()
            .map(|c| Sym::new(&format!("{c:?}")))
            .collect(),
        syms(v.optimizer_hints.iter()),
        syms(v.annotate.iter()),
        syms(v.with.iter()),
    ];
    std::iter::repeat_n(None, 5)
        .chain(held.into_iter().map(Some))
        .collect()
}

#[tokio::test]
async fn relation__test_multi_value_initialize() {
    let _cx = Cx::new(&[]).await;
    for values in multi_values(&XeKlass::query()) {
        match values {
            Some(values) => check("L40", &values),
            None => unchecked("L40", &["assert_equal"], IN_THE_TYPE),
        }
        unchecked(
            "L41",
            &["assert_predicate"],
            "frozen: the reader returns a copy",
        );
    }
}

struct Mod1;
impl loco_orm::Extension for Mod1 {
    const NAME: &'static str = "Mod1";
}

/// The method values the test sets, one each: `unscope`, `extending`, `annotate`, `optimizer_hints`,
/// `references` and `includes`; `merge(self)` keeps each once.
#[tokio::test]
async fn relation__test_multi_values_deduplication_with_merge() {
    if known_gap(OracleDialect::Sqlite, "merge-eager-load-twice")
        || known_gap(OracleDialect::Postgres, "merge-eager-load-twice")
    {
        return;
    }
    let cx = Cx::new(&["posts", "authors"]).await;
    let tx = cx.tx().await;
    let q = loco_orm_conformance::ar::rq::RqPost::query()
        .unscope(loco_orm::Clause::Where)
        .extending::<Mod1>()
        .annotate("foo")
        .optimizer_hints("bar")
        .with_cte(&loco_orm_conformance::ar::rq::RqPost::with_tags_cte());
    let merged = q.clone().merge(q.clone());
    let (own, got) = (q.values(), merged.values());
    // `includes`, `eager_load` and `preload` hold their relation in the type: what they load shows in the
    // statements, and a merge with itself sends the same ones.
    let posts = loco_orm_conformance::ar::rq::RqPost::query;
    let author = loco_orm_conformance::ar::rq::RqPost::author;
    let (_, includes) = capture(posts().includes(author).all().on(&tx)).await;
    let merged = posts().includes(author).merge(posts().includes(author));
    let (_, includes_merged) = capture(merged.all().on(&tx)).await;
    let (_, joined) = capture(posts().eager_load(author).all().on(&tx)).await;
    let merged = posts().eager_load(author).merge(posts().eager_load(author));
    let (_, joined_merged) = capture(merged.all().on(&tx)).await;
    let (_, preload) = capture(posts().preload(author).all().on(&tx)).await;
    let merged = posts().preload(author).merge(posts().preload(author));
    let (_, preload_merged) = capture(merged.all().on(&tx)).await;
    for (own, merged, sent) in [
        (includes, includes_merged, 2),
        (joined, joined_merged, 1),
        (preload, preload_merged, 2),
    ] {
        check_held("L59", &["assert_equal"], own.statements.len() == sent);
        check_held(
            "L60",
            &["assert_equal"],
            merged.statements == own.statements,
        );
    }
    // A selection and a grouping hold their columns; neither can be merged.
    let selected = posts().select(loco_orm_conformance::ar::rq::RqPost::title);
    let grouped = posts().group(loco_orm_conformance::ar::rq::RqPost::title);
    for held in [selected.select_values(), grouped.group_values()] {
        check_held("L59", &["assert_equal"], held == ["title"]);
        unchecked("L60", &["assert_equal"], IN_THE_TYPE);
    }
    // `order`, `joins`, `left_outer_joins`, `references`: each once in the query and in the merge.
    let once = |own: Vec<String>, merged: Vec<String>, value: &str| {
        check_held("L59", &["assert_equal"], own == [value]);
        check_held("L60", &["assert_equal"], merged == [value]);
    };
    let texts = |names: Vec<&'static str>| names.into_iter().map(str::to_owned).collect::<Vec<_>>();
    let orders = |q: &Query<loco_orm_conformance::ar::rq::RqPost>| {
        q.order_values(loco_orm::Dialect::Sqlite).unwrap()
    };
    let ordered = loco_orm_conformance::ar::rq::RqPost::query().order(raw_expr::<i64>("bar"));
    once(
        orders(&ordered),
        orders(&ordered.clone().merge(ordered.clone())),
        "bar",
    );
    let joined = loco_orm_conformance::ar::rq::RqPost::query()
        .joins(loco_orm_conformance::ar::rq::RqPost::author);
    once(
        texts(joined.values().joins),
        texts(joined.clone().merge(joined.clone()).values().joins),
        "authors",
    );
    let left = loco_orm_conformance::ar::rq::RqPost::query()
        .left_joins(loco_orm_conformance::ar::rq::RqPost::author);
    once(
        texts(left.values().left_outer_joins),
        texts(left.clone().merge(left.clone()).values().left_outer_joins),
        "authors",
    );
    let referring = loco_orm_conformance::ar::rq::RqPost::query()
        .references(loco_orm_conformance::ar::rq::RqPost::author);
    once(
        referring.values().references,
        referring
            .clone()
            .merge(referring.clone())
            .values()
            .references,
        "authors",
    );
    // `extending`: [Module], `unscope`: [:where], `optimizer_hints`, `annotate`, `includes`.
    check_held("L59", &["assert_equal"], own.extending == ["Mod1"]);
    check_held("L60", &["assert_equal"], got.extending == own.extending);
    check(
        "L59",
        &own.unscope
            .iter()
            .map(|_| Sym::new("where"))
            .collect::<Vec<_>>(),
    );
    check(
        "L60",
        &got.unscope
            .iter()
            .map(|_| Sym::new("where"))
            .collect::<Vec<_>>(),
    );
    check_held("L59", &["assert_equal"], own.optimizer_hints == ["bar"]);
    check_held(
        "L60",
        &["assert_equal"],
        got.optimizer_hints == own.optimizer_hints,
    );
    check_held("L59", &["assert_equal"], own.annotate == ["foo"]);
    check_held("L60", &["assert_equal"], got.annotate == own.annotate);
    check_held("L59", &["assert_equal"], own.with.len() == 1);
    check_held("L60", &["assert_equal"], got.with.len() == 1);
}

#[tokio::test]
async fn relation__test_relations_can_be_created_with_a_values_hash() {
    let _cx = Cx::new(&[]).await;
    // `Relation.new(FakeKlass, values: { select: [:foo] })`
    let q = XeKlass::query().select(XeKlass::foo);
    check("L213", &syms(q.select_values()));
}

/// `posts` with an attribute of its own for `select("'title' as post_title")`.
#[model(table_name = "posts")]
pub struct XePost {
    pub id: Id<XePost>,
    pub title: String,
    #[transient]
    pub post_title: Option<String>,
}

/// A record read with `select` knows which columns it has.
#[tokio::test]
async fn relation__test_respond_to_for_non_selected_element() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let post = loco_orm_conformance::models::Post::query()
        .select_partial(loco_orm_conformance::models::Post::title)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L305",
        &["refute_respond_to"],
        !post.has(loco_orm_conformance::models::Post::body)
            && post.has(loco_orm_conformance::models::Post::title),
    );
    // `select("'title' as post_title")`: the alias is not the column.
    let aliased = XePost::query()
        .select_partial(raw_expr::<String>("'title'").read_as(XePost::post_title))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L308",
        &["refute_respond_to"],
        !aliased.has(XePost::title) && aliased.has(XePost::post_title),
    );
}
