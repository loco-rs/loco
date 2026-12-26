//! `reflection_test.rb`, the schema-reflection rows (D120, D4106). `Topic.columns` is
//! `db.schema().columns("topics")`; `column_for_attribute(:x)` is `column("topics", "x")`, which is
//! `None` (not a `NullColumn`) for a name the table lacks. `type_for_attribute(:x)` is the type of
//! the attribute constant, `Topic::x`; by a name known only at run time it is
//! `AttributeRegistration::type_for_attribute`.
use loco_orm::attributes::{AttributeRegistration, Typed, ValueType};
use loco_orm::reflect::Reflect;
use loco_orm::types::{AttributeInput, StringAttr};
use loco_orm::Column;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::ar::assoc::xq::YamlTopic as AliasedTopic;
use loco_orm_conformance::ar::dj::CpkBook;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_passes, known_gap, unchecked, Dialect};
use loco_orm_conformance::prelude::*;

/// The name Rails gives the type of an attribute.
trait TypeName {
    const NAME: &'static str;
}

impl TypeName for String {
    const NAME: &'static str = "string";
}

impl<M> TypeName for Id<M> {
    const NAME: &'static str = "integer";
}

impl<T: TypeName> TypeName for Option<T> {
    const NAME: &'static str = T::NAME;
}

/// `type_for_attribute(name).type`: the type the model declares for the attribute.
fn type_of<C: Column>(_attribute: C) -> Sym
where
    C::Type: TypeName,
{
    Sym::new(C::Type::NAME)
}

/// `fixtures :topics, :customers, :companies, :subscribers, :price_estimates`.
const FIXTURES: &[&str] = &["topics", "subscribers"];

#[tokio::test]
async fn reflection__test_read_attribute_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _first = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let mut names = loco_orm::write::tracked::attribute_names::<Topic>();
    names.sort_unstable();
    check("L54", &names);
}

#[tokio::test]
async fn reflection__test_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = tx.schema().columns("topics").await.map(|c| c.len());
    check("L61", &n.unwrap_or(0));
}

#[tokio::test]
async fn reflection__test_columns_are_returned_in_the_order_they_were_declared() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let names: Vec<String> = tx
        .schema()
        .columns("topics")
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"))
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L66", &names);
}

#[tokio::test]
async fn reflection__test_content_columns() {
    let _cx = Cx::new(FIXTURES).await;
    let columns = Topic::content_columns();
    check("L72", &columns.len());
    let mut names: Vec<&str> = columns.iter().map(|c| c.name).collect();
    names.sort_unstable();
    check("L73", &names);
}

#[tokio::test]
async fn reflection__test_content_columns_excludes_all_composite_primary_key_components() {
    let _cx = Cx::new(FIXTURES).await;
    let names: Vec<&str> = CpkBook::content_columns().iter().map(|c| c.name).collect();
    check("L77", &names);
}

#[tokio::test]
async fn reflection__test_column_string_type_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = tx
        .schema()
        .column("topics", "title")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    let ty = || title.as_ref().map(|c| Sym::new(rails_type(c.ty)));
    check("L81", &ty());
    check("L82", &ty());
    check("L83", &type_of(AliasedTopic::title));
    check("L84", &type_of(AliasedTopic::title));
    check("L85", &type_of(AliasedTopic::heading));
    check("L86", &type_of(AliasedTopic::heading));
    check("L87", &title.and_then(|c| c.limit));
}

#[tokio::test]
async fn reflection__test_column_null_not_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let null = |name: &'static str| {
        let tx = &tx;
        async move {
            tx.schema()
                .column("subscribers", name)
                .await
                .unwrap_or_else(|e| panic!("column: {e}"))
                .map(|c| c.null)
        }
    };
    check("L92", &null("name").await);
    check("L93", &null("nick").await);
}

#[tokio::test]
async fn reflection__test_integer_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = tx
        .schema()
        .column("topics", "id")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    let ty = || id.as_ref().map(|c| Sym::new(rails_type(c.ty)));
    check("L101", &ty());
    check("L102", &ty());
    check("L103", &type_of(Topic::id));
    check("L104", &type_of(Topic::id));
}

#[tokio::test]
async fn reflection__test_non_existent_columns_return_null_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let read = || async {
        tx.schema()
            .column("topics", "attribute_that_doesnt_exist")
            .await
            .unwrap_or_else(|e| panic!("column: {e}"))
    };
    let column = read().await;
    check_passes("L109", column.is_none());
    unchecked("L110", &["assert_equal"], "`None` has no name");
    check("L111", &column.as_ref().map(|c| c.sql_type.clone()));
    check("L112", &column.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check_passes("L115", read().await.is_none());
}

#[tokio::test]
async fn reflection__test_non_existent_types_are_identity_types() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let topic = AttributeRegistration::new();
    topic.attribute("title", Typed::<StringAttr<250>>::new());
    // A value no other type leaves as it is.
    let object = || AttributeInput::Json(serde_json::json!([{"a": null}]));
    for [deserialize, cast, serialize] in [["L122", "L123", "L124"], ["L127", "L128", "L129"]] {
        let ty = topic.type_for_attribute("attribute_that_doesnt_exist");
        check_passes(deserialize, ty.deserialize(object()).unwrap() == object());
        check_passes(cast, ty.cast(object()).unwrap() == object());
        check_passes(serialize, ty.serialize_value(object()).unwrap() == object());
    }
}
