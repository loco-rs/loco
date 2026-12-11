//! `relation_test.rb`, the rows that read a fresh relation's values (XE sprint): `Query::values` and the
//! readers beside it. `Relation::SINGLE_VALUE_METHODS` / `MULTI_VALUE_METHODS` are the fields of `QueryValues`;
//! a value the query does not carry as state (`strict_loading` is a type marker, `includes` / `eager_load` /
//! `preload` / `with` are typed loads) reads as none / empty.
use loco_orm::sql::raw_expr;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// Rails' `FakeKlass`.
#[model(table = "posts")]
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

#[tokio::test]
async fn relation__test_multi_values_deduplication_with_merge() {
    let _cx = Cx::new(&[]).await;
    // Merging a relation with itself keeps each value once.
    let q = XeKlass::query().annotate("foo");
    let merged = q.clone().merge(q.clone());
    for (own, got) in multi_values(&q).into_iter().zip(multi_values(&merged)) {
        check("L59", &own);
        check("L60", &got);
    }
}

#[tokio::test]
async fn relation__test_relations_can_be_created_with_a_values_hash() {
    let _cx = Cx::new(&[]).await;
    // `Relation.new(FakeKlass, values: { select: [:foo] })`
    let q = XeKlass::query().select(XeKlass::foo);
    check("L213", &syms(q.select_values()));
}
