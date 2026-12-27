//! `relation/mutation_test.rb` (D118): `merge!(select: :foo)` and `merge(-> { select(:foo) })`
//! are Rails' hash and proc spellings of `merge`; both are `na(R03)` and need no port.

//! `relation/mutation_test.rb`. A `!` method changes its receiver; a query method answers the changed query, so the
//! change in place (`relation.limit!(5).equal?(relation)`) is not checked.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__mutation__test_skip_query_cache() {
    let _cx = Cx::new(&[]).await;
    // `relation.skip_query_cache!; assert relation.skip_query_cache_value`.
    check(
        "L135",
        &Post::query().skip_query_cache().skips_query_cache(),
    );
}

// ---- `extending` (Rails `extending!(mod)`; D2528) ---------------------------------------------
//
// A Rails module is a trait the application implements for `Query<..>`, named by an `Extension`
// marker; `extending::<E>()` records the marker, `extensions()` lists them (`extending_values`),
// `is_extended_by::<E>()` is `relation.is_a?(mod)`. `Module.new` is anonymous, so the oracle
// records each as `{"__class": null}`.

struct Mod1;
impl Extension for Mod1 {
    const NAME: &'static str = "Mod1";
}
struct Mod2;
impl Extension for Mod2 {
    const NAME: &'static str = "Mod2";
}

/// The modules of `extending_values`, each an anonymous module to the oracle.
struct Modules(Vec<&'static str>);
impl Ser for Modules {
    fn ser(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.0
                .iter()
                .map(|_| serde_json::json!({ "__class": null }))
                .collect(),
        )
    }
}

#[tokio::test]
async fn relation__mutation__test_extending() {
    let _cx = Cx::new(&[]).await;
    let relation = Post::query().extending::<Mod1>();
    // `relation.extending!(mod).equal?(relation)`: the extended query is the query, carrying `mod`.
    check("L42", &(relation.extensions() == ["Mod1"]));
    check("L43", &Modules(relation.extensions().to_vec()));
    check("L44", &relation.is_extended_by::<Mod1>());
    let relation = relation.extending::<Mod2>();
    check("L47#0", &Modules(relation.extensions().to_vec()));
    // Anonymous modules are all alike in the trace: which two, and in what order.
    check_held(
        "L47#0",
        &["assert_equal"],
        relation.extensions() == ["Mod1", "Mod2"],
    );
}

#[tokio::test]
async fn relation__mutation__test_extending_with_empty_args() {
    let _cx = Cx::new(&[]).await;
    // `relation.extending!` with no modules.
    check(
        "L52",
        &Modules(Post::query().extending::<()>().extensions().to_vec()),
    );
}

#[tokio::test]
async fn relation__test_extensions() {
    let _cx = Cx::new(&[]).await;
    // `Relation.new(FakeKlass).extensions` is `[]`.
    check("L66", &Modules(Post::query().extensions().to_vec()));
}
