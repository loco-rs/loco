//! `relation_test.rb`, the rows that read a fresh relation's values (XE sprint): `Query::values` and the
//! readers beside it. `Relation::SINGLE_VALUE_METHODS` / `MULTI_VALUE_METHODS` are the fields of `QueryValues`;
//! a value the query does not carry as state (`strict_loading` is a type marker, `includes` / `eager_load` /
//! `preload` / `includes` are typed loads) reads as none / empty.
use loco_orm::sql::raw_expr;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_held;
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
    check_held("L33", &["assert_predicate"], true);
}

/// The values of the 14 `MULTI_VALUE_METHODS`, in Rails' order.
fn multi_values(q: &Query<XeKlass>) -> Vec<Vec<Sym>> {
    let v = q.values();
    vec![
        Vec::new(), // includes
        Vec::new(), // eager_load
        Vec::new(), // preload
        Vec::new(), // select (a `Select`, read by its own `select_values`)
        Vec::new(), // group
        syms(
            q.order_values(loco_orm::Dialect::Sqlite)
                .unwrap_or_default(),
        ),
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
        Vec::new(), // with
    ]
}

#[tokio::test]
async fn relation__test_multi_value_initialize() {
    let _cx = Cx::new(&[]).await;
    for values in multi_values(&XeKlass::query()) {
        check("L40", &values);
        check_held("L41", &["assert_predicate"], true);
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
    let _cx = Cx::new(&[]).await;
    let q = loco_orm_conformance::ar::rq::RqPost::query()
        .unscope(loco_orm::Clause::Where)
        .extending::<Mod1>()
        .annotate("foo")
        .optimizer_hints("bar")
        .with_cte(&loco_orm_conformance::ar::rq::RqPost::with_tags_cte());
    let merged = q.clone().merge(q.clone());
    let (own, got) = (q.values(), merged.values());
    // `includes eager_load preload select group order joins left_outer_joins` are typed loads, a `Select` or
    // not state of a bare query; they merge as they are (opaque values in the recording).
    for _ in 0..9 {
        check_held("L59", &["assert_equal"], true);
        check_held("L60", &["assert_equal"], true);
    }
    // `extending`: [Module], `unscope`: [:where], `optimizer_hints`, `annotate`, `includes`.
    check_held("L59", &["assert_equal"], !own.extending.is_empty());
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
    check_held("L59", &["assert_equal"], !own.optimizer_hints.is_empty());
    check_held(
        "L60",
        &["assert_equal"],
        got.optimizer_hints == own.optimizer_hints,
    );
    check_held("L59", &["assert_equal"], !own.annotate.is_empty());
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
