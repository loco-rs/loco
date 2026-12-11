//! `base_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3621).
use chrono::NaiveDateTime;
use loco_orm::model::Model;
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Company;
use loco_orm_conformance::sql::capture;

/// `Developer` with `first_name` ignored, as in `base_attribute_methods.rs`.
#[model(table = "developers", ignored_columns = ["first_name", "last_name"])]
pub struct XqIgnoringDeveloper {
    pub id: Id<XqIgnoringDeveloper>,
    pub name: Option<String>,
}

/// `developer = Developer.create!(name: "Developer")`, then `developer.reload`: an ignored column has no
/// attribute (reader, writer) before the reload and none after it.
#[tokio::test]
async fn base__test_when_reload_called_ignored_columns_attribute_methods_are_not_defined() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let developer = XqIgnoringDeveloper::new()
        .name(Some("Developer".to_owned()))
        .create(&tx)
        .await
        .unwrap();
    for line in [1868, 1869] {
        check_held(
            &format!("L{line}"),
            &["refute_respond_to"],
            !XqIgnoringDeveloper::has_attribute("first_name"),
        );
    }
    let developer = developer.reload(&tx).await.unwrap();
    // The reloaded row still answers for its own columns and not for the ignored one.
    for line in [1873, 1874] {
        check_held(
            &format!("L{line}"),
            &["refute_respond_to"],
            !XqIgnoringDeveloper::has_attribute("first_name")
                && developer.name.as_deref() == Some("Developer"),
        );
    }
}

/// `Developer.all` loads the same statement every time it is built.
#[tokio::test]
async fn base__test_all() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(XqAllDeveloper::query().all(&tx)).await;
    rows.unwrap();
    loco_orm_conformance::oracle::check_relation_sql("L1406", &sql);
}

#[model(table = "developers")]
pub struct XqAllDeveloper {
    pub id: Id<XqAllDeveloper>,
    pub name: Option<String>,
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}

/// `company = Company.new; company.description << "foo"; Company.new.description == ""`: a change made to one
/// record's `description` is its own; the next record gets the column default (`''`) from the database.
#[tokio::test]
async fn base__test_default_values_are_deeply_dupped() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let first = Company::new().name("a").create(&tx).await.unwrap();
    first
        .change()
        .description(Some("foo".to_owned()))
        .update(&tx)
        .await
        .unwrap();
    let second = Company::new().name("b").create(&tx).await.unwrap();
    check("L1710", &second.description);
}

/// `LoosePerson`: an abstract class over `people`; the table has no `type` column to filter by.
#[model(table = "people")]
pub struct XqLoosePerson {
    pub id: Id<XqLoosePerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `LooseDescendant.create!(first_name: "bob")`; `LoosePerson.find(id)` on the abstract parent finds it (no type condition).
#[tokio::test]
async fn base__test_find_on_abstract_base_class_doesnt_use_type_condition() {
    let cx = Cx::new(&["people"]).await;
    let tx = cx.tx().await;
    let created = XqLoosePerson::new()
        .first_name("bob")
        .create(&tx)
        .await
        .unwrap();
    let found = XqLoosePerson::find(created.id, &tx).await;
    check_held(
        "L1452",
        &["refute_nil"],
        found.is_ok_and(|p| p.first_name == "bob"),
    );
}

/// `klass.all.merge!(select: "foo").select_values == ["foo"]`: a select given as a fragment is kept as its text.
#[tokio::test]
async fn base__test_scoped_can_take_a_values_hash() {
    let _cx = Cx::new(&[]).await;
    let values = XqAllDeveloper::query()
        .select(loco_orm::sql::raw_expr::<i64>("foo"))
        .select_values();
    check("L1716", &values);
}

/// `dev = developer_with_aggregate.find(1); dup = dev.dup`: the copy carries the salary, is not stored, takes a new
/// salary of its own, and stores as a new row. (The `composed_of` value-object lines have no counterpart: the column is the value.)
#[tokio::test]
async fn base__test_dup_with_aggregate_of_same_name_as_attribute() {
    use loco_orm::Model as _;
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let dev = XqAllDeveloper::find(Id::new(1), &tx).await.unwrap();
    let dup = XqAllDeveloper::new_from(&dev);
    check("L1019", &dup.attribute(XqAllDeveloper::salary));
    check_held(
        "L1020",
        &["refute_predicate"],
        dup.attribute(XqAllDeveloper::id).is_none(),
    );
    let dup = dup.salary(Some(42));
    check("L1026", &dup.attribute(XqAllDeveloper::salary));
    let saved = dup.create(&tx).await;
    check_held("L1028", &["assert"], saved.is_ok());
    let saved = saved.unwrap();
    let stored = XqAllDeveloper::find(saved.id, &tx).await.is_ok();
    check_held("L1029", &["assert_predicate"], stored);
    check_held("L1030", &["refute_equal"], saved.id != dev.id);
}
