//! `base_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3621).
use chrono::NaiveDateTime;
use loco_orm::model::Model;
use loco_orm::prelude::*;
use loco_orm::NewRow as _;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Company;
use loco_orm_conformance::sql::capture;

/// `Developer` with `first_name` ignored, as in `base_attribute_methods.rs`.
#[model(table_name = "developers", ignored_columns = ["first_name", "last_name"])]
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
        .set(XqIgnoringDeveloper::name, Some("Developer".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    for line in [1868, 1869] {
        check(
            &format!("L{line}"),
            &!XqIgnoringDeveloper::has_attribute("first_name"),
        );
    }
    let developer = developer.reload().on(&tx).await.unwrap();
    // The reloaded row still answers for its own columns and not for the ignored one.
    for line in [1873, 1874] {
        check(
            &format!("L{line}"),
            &(!XqIgnoringDeveloper::has_attribute("first_name")
                && developer.name.as_deref() == Some("Developer")),
        );
    }
}

/// `Developer.all` loads the same statement every time it is built.
#[tokio::test]
async fn base__test_all() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    loco_orm_conformance::oracle::unchecked(
        "L1405",
        &["assert_kind_of"],
        "`query()` is a `Query` by its type",
    );
    let (rows, sql) = capture(XqAllDeveloper::query().all().on(&tx)).await;
    rows.unwrap();
    loco_orm_conformance::oracle::check_relation_sql("L1406", &sql);
}

#[model(table_name = "developers")]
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
    let mut first = Company::new().unsaved(&tx).await.unwrap();
    first.change_in_place(Company::description, |description| {
        description.push_str("foo");
    });
    let changed = first.get(Company::description).as_deref() == Some("foo");
    let second = Company::new().unsaved(&tx).await.unwrap();
    let untouched = second.get(Company::description);
    check(
        "L1710",
        &if changed {
            untouched
        } else {
            Some("the first never changed".to_owned())
        },
    );
}

/// `LoosePerson`: an abstract class over `people`; the table has no `type` column to filter by.
#[model(table_name = "people")]
pub struct XqLoosePerson {
    pub id: Id<XqLoosePerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `LooseDescendant < LoosePerson`.
#[model(table_name = "people")]
pub struct XqLooseDescendant {
    pub id: Id<XqLooseDescendant>,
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
    let created = XqLooseDescendant::new()
        .set(XqLooseDescendant::first_name, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = XqLoosePerson::find(Id::new(created.id.into_inner()))
        .on(&tx)
        .await;
    check_held(
        "L1452",
        &["refute_nil"],
        found.is_ok_and(|p| p.first_name == "bob"),
    );
}

/// `klass.all.merge!(select: "foo").select_values == ["foo"]`: a select given as a fragment is kept as its text.
/// `merge!` with a hash calls `select!`, which is `select` here: a query with a projection is another type and
/// is not merged.
#[tokio::test]
async fn base__test_scoped_can_take_a_values_hash() {
    let _cx = Cx::new(&[]).await;
    let values = XqAllDeveloper::query()
        .select(loco_orm::sql::raw_expr::<i64>("foo"))
        .select_values();
    check("L1716", &values);
}

/// `k = Class.new(Joke); k.table_name = :cold_jokes`: a class that names its table.
#[model(table_name = "cold_jokes")]
pub struct ColdJoke {
    pub id: Id<ColdJoke>,
}

#[tokio::test]
async fn base__test_set_table_name_symbol_converted_to_string() {
    let _cx = Cx::new(&[]).await;
    check("L1343", &<ColdJoke as Model>::TABLE);
}

// ---- `k.table_name = ..`, given twice to one class: here two models, each with its own table (D6470) ----

/// `klass.table_name = "foo"`.
#[model(table_name = "foo")]
pub struct XqFoo {
    pub id: Id<XqFoo>,
}

/// `klass.table_name = "bar"`.
#[model(table_name = "bar")]
pub struct XqBar {
    pub id: Id<XqBar>,
}

#[tokio::test]
async fn base__test_quoted_table_name_after_set_table_name() {
    use loco_orm::raw::quoting::quote_table_name;
    let _cx = Cx::new(&[]).await;
    check("L1350", &<XqFoo as Model>::TABLE);
    check("L1351", &quote_table_name(<XqFoo as Model>::TABLE));
    check("L1354", &<XqBar as Model>::TABLE);
    check("L1355", &quote_table_name(<XqBar as Model>::TABLE));
}

#[tokio::test]
async fn base__test_switching_between_table_name() {
    use loco_orm_conformance::schema::{c, f::FunnyJoke};
    let cx = Cx::new(&["funny_jokes"]).await;
    let tx = cx.tx().await;
    let before = FunnyJoke::query().count().on(&tx).await.unwrap();
    // `k.table_name = "cold_jokes"; k.create`, then the same with "funny_jokes": each row goes to its own table.
    c::ColdJoke::new().create().on(&tx).await.unwrap();
    FunnyJoke::new().create().on(&tx).await.unwrap();
    let after = FunnyJoke::query().count().on(&tx).await.unwrap();
    check("L1291", &(after as i64 - before as i64));
}

#[tokio::test]
async fn base__test_clear_cache_when_setting_table_name() {
    use loco_orm_conformance::schema::{c, f::FunnyJoke};
    let _cx = Cx::new(&[]).await;
    let names = |columns: &[loco_orm::model::ColumnInfo]| -> Vec<&'static str> {
        columns.iter().map(|column| column.name).collect()
    };
    let funny = names(<FunnyJoke as Model>::COLUMNS);
    let cold = names(<c::ColdJoke as Model>::COLUMNS);
    // The columns belong to the table of the model: nothing is left of the other table's.
    check_held(
        "L1311",
        &["refute_equal"],
        funny == ["id", "name"] && cold == ["id", "cold_name"],
    );
}
