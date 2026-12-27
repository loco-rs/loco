//! `relation_test.rb`, `relation/mutation_test.rb`, `scoping/named_scoping_test.rb` rows reopened in the sprint (XL, D3116):
//! a query's values as a snapshot (`Query::values`), its readers and the Rails fixtures `FakeKlass` / `foo` / `omg` / `lol`.
#![allow(non_snake_case)]

use loco_orm::sql::raw_expr;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, unchecked, use_test, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

#[model(table_name = "foo")]
pub struct Foo {
    pub id: Id<Foo>,
    pub fake_klass_id: Option<i64>,
}

#[model(table_name = "omg")]
pub struct Omg {
    pub id: Id<Omg>,
    pub fake_klass_id: Option<i64>,
}

#[model(table_name = "lol")]
pub struct Lol {
    pub id: Id<Lol>,
    pub fake_klass_id: Option<i64>,
}

/// Rails' `FakeKlass`: a model whose relations are never sent anywhere.
#[model(table_name = "posts")]
#[has_many(rel_foo: Foo, foreign_key = fake_klass_id)]
#[has_many(rel_omg: Omg, foreign_key = fake_klass_id)]
#[has_many(rel_lol: Lol, foreign_key = fake_klass_id)]
pub struct FakeKlass {
    pub id: Id<FakeKlass>,
    pub name: Option<String>,
    pub foo: Option<String>,
    pub bar: Option<String>,
}

fn nothing(q: Query<NullPost>) -> Query<NullPost> {
    q.none()
}

/// `NullPost < Post`: `default_scope { none }`.
#[model(table_name = "posts", default_scope = nothing)]
pub struct NullPost {
    pub id: Id<NullPost>,
}

fn first_one(q: Query<FirstPost>) -> Query<FirstPost> {
    q.filter(FirstPost::id.eq(Id::new(1)))
}

/// `FirstPost`: `default_scope { where(id: 1) }`.
#[model(table_name = "posts", default_scope = first_one)]
pub struct FirstPost {
    pub id: Id<FirstPost>,
}

/// `relation.model`: the class of the model the query reads.
fn class_of<M: Model>(_query: &Query<M>) -> serde_json::Value {
    serde_json::json!({ "__class": M::NAME })
}

fn syms(names: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<Sym> {
    names.into_iter().map(|n| Sym::new(n.as_ref())).collect()
}

/// `"posts"."name" DESC` read back as (ascending, column, table).
fn order_term(term: &str) -> (bool, String, String) {
    let ascending = !term.ends_with(" DESC");
    let bare = term.trim_end_matches(" DESC").trim_end_matches(" ASC");
    let (table, column) = bare.split_once('.').unwrap_or(("", bare));
    (
        ascending,
        column.trim_matches('"').to_owned(),
        table.trim_matches('"').to_owned(),
    )
}

// ---- relation/mutation_test.rb ------------------------------------------------------------------------------------

/// `assert relation.limit!(5).equal?(relation)`: every `!` method answers its receiver.
fn same_object(key: &str) {
    unchecked(
        key,
        &["assert"],
        "a query method takes the query by value and gives it back: no second object is left to compare",
    );
}

/// `includes_values` and the like: the loads of a query are its type.
const IN_THE_TYPE: &str = "part of the query's type, not a value it holds";

/// `(MULTI_VALUE_METHODS - [:extending, :order, :unscope, :select]).each { |method| test "##{method}!" }`:
/// `relation.annotate!(:foo)`; `annotate_values == [:foo]`.
#[tokio::test]
async fn relation__mutation__test_method() {
    let _cx = Cx::new(&[]).await;
    let relation = FakeKlass::query;
    let one_of = |method: &str, values: Vec<Sym>| {
        use_test(&format!("test_#{method}!"));
        same_object("L10");
        check("L11", &values);
    };
    one_of(
        "annotate",
        syms(relation().annotate("foo").values().annotate),
    );
    one_of(
        "group",
        syms(relation().group(FakeKlass::foo).group_values()),
    );
    one_of(
        "joins",
        syms(relation().joins(FakeKlass::rel_foo).values().joins),
    );
    one_of(
        "left_outer_joins",
        syms(
            relation()
                .left_joins(FakeKlass::rel_foo)
                .values()
                .left_outer_joins,
        ),
    );
    one_of(
        "optimizer_hints",
        syms(relation().optimizer_hints("foo").values().optimizer_hints),
    );
    one_of(
        "references",
        syms(
            relation()
                .references(FakeKlass::rel_foo)
                .values()
                .references,
        ),
    );
    for method in ["eager_load", "includes", "preload"] {
        use_test(&format!("test_#{method}!"));
        same_object("L10");
        unchecked("L11", &["assert_equal"], IN_THE_TYPE);
    }
}

#[tokio::test]
async fn relation__mutation__test_select() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().select(FakeKlass::foo);
    same_object("L16");
    check("L17", &syms(q.select_values()));
}

#[tokio::test]
async fn relation__mutation__test_order() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().order(raw_expr::<String>("name ASC"));
    same_object("L21");
    check("L22", &q.order_values(loco_orm::Dialect::Sqlite).unwrap());
}

#[tokio::test]
async fn relation__mutation__test_order_with_symbol_prepends_the_table_name() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().order(FakeKlass::name.asc());
    let terms = q.order_values(loco_orm::Dialect::Sqlite).unwrap();
    let (ascending, column, table) = order_term(&terms[0]);
    same_object("L26");
    check_held("L28", &["assert_predicate"], ascending);
    check("L29", &column);
    check("L30", &table);
}

#[tokio::test]
async fn relation__mutation__test_limit() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().limit(5);
    same_object("L56");
    check("L57", &q.limit_value());
}

#[tokio::test]
async fn relation__mutation__test_from() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().from_text("foo");
    same_object("L68");
    check("L69", &q.source_text().map(str::to_owned));
}

#[tokio::test]
async fn relation__mutation__test_reorder() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query()
        .order(raw_expr::<String>("foo"))
        .reorder(raw_expr::<String>("bar"));
    same_object("L80");
    check("L81", &q.order_values(loco_orm::Dialect::Sqlite).unwrap());
    check_held("L82", &["assert"], q.values().reordering == Some(true));
}

#[tokio::test]
async fn relation__mutation__test_reorder_with_symbol_prepends_the_table_name() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().reorder(FakeKlass::name.asc());
    let terms = q.order_values(loco_orm::Dialect::Sqlite).unwrap();
    let (ascending, column, table) = order_term(&terms[0]);
    same_object("L86");
    check_held("L89", &["assert_predicate"], ascending);
    check("L90", &column);
    check("L91", &table);
}

#[tokio::test]
async fn relation__mutation__test_none() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let q = FakeKlass::query().none();
    same_object("L123");
    check_held(
        "L124",
        &["assert_predicate"],
        q.clone().has_none().on(&tx).await.unwrap(),
    );
    check_held("L125", &["assert_predicate"], q.values().none);
}

// ---- relation_test.rb --------------------------------------------------------------------------------------------

#[tokio::test]
async fn relation__test_construction() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().from_table("b");
    check("L16", &class_of(&q));
    check("L17", &Sym::new(q.values().table.unwrap_or_default()));
    unchecked(
        "L18",
        &["refute"],
        "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type",
    );
}

#[tokio::test]
async fn relation__test_responds_to_model_and_returns_klass() {
    let _cx = Cx::new(&[]).await;
    check("L23", &class_of(&FakeKlass::query()));
}

#[tokio::test]
async fn relation__test_empty_scope() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query();
    check("L132", &q.is_empty_scope());
    let merged = q.clone().merge(q);
    check("L135", &merged.is_empty_scope());
    // A default scope is a scope: `NullPost.all` and `FirstPost.all` are not empty.
    check("L137", &!NullPost::query().is_empty_scope());
    check("L138", &!FirstPost::query().is_empty_scope());
}

#[tokio::test]
async fn relation__test_references_values() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query();
    check("L160", &syms(q.references_values()));
    // `references(:foo).references(:omg, :lol)`: one relation a call.
    let q = q
        .references(FakeKlass::rel_foo)
        .references(FakeKlass::rel_omg)
        .references(FakeKlass::rel_lol);
    check("L162", &syms(q.references_values()));
}

#[tokio::test]
async fn relation__test_references_values_dont_duplicate() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query()
        .references(FakeKlass::rel_foo)
        .references(FakeKlass::rel_foo);
    check("L168", &syms(q.references_values()));
}

// ---- scoping/named_scoping_test.rb ----------------------------------------------------------------------------------

mod named {
    use loco_orm_conformance::ar::assoc::r3::RTopic as Topic;
    use loco_orm_conformance::oracle::{check_held, check_holds, check_relation_sql};
    use loco_orm_conformance::prelude::*;
    use loco_orm_conformance::sql::Sql;

    const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

    /// `scope :written_before, ->(time) { where("written_on < ?", time) if time }`: a body answering nothing is `all`.
    fn written_before(q: Query<Topic>, time: Option<NaiveDateTime>) -> Option<Query<Topic>> {
        Some(q.filter(loco_orm::raw::condition("written_on < ?").bind(time?)))
    }

    /// `scope :approved, -> { where(approved: true) }`.
    fn approved(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_procedural_scopes_returning_nil() {
        let cx = Cx::new(FIXTURES).await;
        let q = Topic::query().scope_opt(|q| written_before(q, None));
        check_relation_sql("L112", &Sql::of(&q, cx.db().dialect()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_rand_should_select_a_random_object_from_proxy() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = approved(Topic::query()).all().on(&tx).await.unwrap();
        // `sample`: any one of the rows.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let at = usize::try_from(nanos).unwrap() % rows.len();
        let picked = rows.get(at).map(loco_orm_conformance::ser::Ser::ser);
        let class = picked.map(|row| row["__record"].clone());
        check("L421", &serde_json::json!({ "__class": class }));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scope_should_respond_to_own_methods_and_methods_of_the_proxy(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let approved = || approved(Topic::query());
        check_held(
            "L73",
            &["assert_respond_to"],
            approved().limit(1).all().on(&tx).await.is_ok(),
        );
        check_held(
            "L74",
            &["assert_respond_to"],
            approved().count().on(&tx).await.is_ok(),
        );
        check_held(
            "L75",
            &["assert_respond_to"],
            approved().all().on(&tx).await.map(|r| r.len()).is_ok(),
        );
    }

    /// A model over a table the database does not have: its query renders without any statement being sent.
    #[model(table_name = "table_that_does_not_exist_yet", default_scope = hidden)]
    pub struct WithoutTable {
        pub id: Id<WithoutTable>,
        pub hidden: Option<bool>,
    }

    fn hidden(q: Query<WithoutTable>) -> Query<WithoutTable> {
        q.filter(WithoutTable::hidden.eq(false))
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scoped_are_lazy_loaded_if_table_still_does_not_exist() {
        let cx = Cx::new(&[]).await;
        let sql = Sql::of(&WithoutTable::query(), cx.db().dialect());
        check_holds("L581", !sql.statements.is_empty());
    }
}

// ---- more of relation/mutation_test.rb ------------------------------------------------------------------------------

#[tokio::test]
async fn relation__mutation__test_regroup() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query()
        .group(FakeKlass::foo)
        .regroup(FakeKlass::bar);
    same_object("L146");
    check("L147", &q.group_values());
}

#[tokio::test]
async fn relation__mutation__test_create_with() {
    let _cx = Cx::new(&[]).await;
    let q = FakeKlass::query().create_with(FakeKlass::new().set(FakeKlass::foo, "bar"));
    let values: serde_json::Map<String, serde_json::Value> = q
        .create_with_values()
        .into_iter()
        .map(|(name, value)| (format!(":{name}"), loco_orm_conformance::ser::bind(&value)))
        .collect();
    same_object("L109");
    check("L110", &serde_json::Value::Object(values));
}
