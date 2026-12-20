//! Attribute predicates of `attribute_methods_test.rb` (D254): `attribute_present?(:x)` is
//! `shape.present(col)` and `x?` is `row.predicate(col)` or, for a value read from anywhere,
//! `value.predicate()`. The attribute's own type decides, never a column name.
use loco_orm::{sql, Attribute};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::b::Boolean;
use loco_orm_conformance::schema::c::Company;
use loco_orm_conformance::schema::d::Developer;

use crate::models::AtTopic;

const FIXTURES: &[&str] = &["topics", "developers", "companies"];

/// `ActiveModel::Type::Boolean::FALSE_VALUES`.
const FALSE_VALUES: [&str; 12] = [
    "0", "f", "F", "false", "FALSE", "off", "OFF", "t0", "n", "N", "no", "NO",
];

#[tokio::test]
async fn attribute_methods__test_attribute_present() {
    let _cx = Cx::new(FIXTURES).await;
    let t = AtTopic::new()
        .set(AtTopic::title, "hello there!".to_owned())
        .set(AtTopic::written_on, chrono::Utc::now().naive_utc())
        .set(AtTopic::author_name, String::new());
    check("L164", &t.present(AtTopic::title));
    check("L165", &t.present(AtTopic::heading));
    check("L166", &t.present(AtTopic::written_on));
    check("L167", &t.present(AtTopic::content));
    check("L168", &t.present(AtTopic::author_name));
}

#[tokio::test]
async fn attribute_methods__test_attribute_present_with_booleans() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L174",
        &Boolean::new()
            .set(Boolean::value, false)
            .present(Boolean::value),
    );
    check(
        "L178",
        &Boolean::new()
            .set(Boolean::value, true)
            .present(Boolean::value),
    );
    check("L181", &Boolean::new().present(Boolean::value));
    let b4 = Boolean::new()
        .set(Boolean::value, false)
        .create()
        .on(&tx)
        .await
        .expect("save");
    let found = Boolean::find(b4.id).on(&tx).await.expect("find");
    check("L186", &found.present(Boolean::value));
}

#[tokio::test]
#[allow(
    clippy::option_if_let_else,
    reason = "the match mirrors the two Rails branches it ports"
)]
async fn attribute_methods__test_string_attribute_predicate() {
    let _cx = Cx::new(FIXTURES).await;
    for value in [None, Some(""), Some(" ")] {
        let t = match value {
            Some(v) => AtTopic::new().set(AtTopic::author_name, v.to_owned()),
            None => AtTopic::new(),
        };
        check("L563", &t.predicate(AtTopic::author_name));
    }
    check(
        "L566",
        &AtTopic::new()
            .set(AtTopic::author_name, "Name".to_owned())
            .predicate(AtTopic::author_name),
    );
    for value in FALSE_VALUES {
        check(
            "L569",
            &AtTopic::new()
                .set(AtTopic::author_name, value.to_owned())
                .predicate(AtTopic::author_name),
        );
    }
}

/// `Developer.new(salary: "0")`: the string goes through the integer attribute cast.
fn cast_int(text: &str) -> i32 {
    let cast = loco_orm::types::Attr::<loco_orm::types::IntegerAttr<i64>>::cast(text)
        .expect("cast")
        .expect("a non-blank string casts to an integer");
    i32::try_from(cast.0).expect("fits an i32")
}

#[tokio::test]
async fn attribute_methods__test_number_attribute_predicate() {
    let _cx = Cx::new(FIXTURES).await;
    // `Developer.new(salary: nil / 0 / "0")`: nil, zero and the cast "0" all end as nil or zero.
    check("L575", &Developer::new().predicate(Developer::salary));
    check(
        "L575",
        &Developer::new()
            .set(Developer::salary, 0)
            .predicate(Developer::salary),
    );
    check(
        "L575",
        &Developer::new()
            .set(Developer::salary, cast_int("0"))
            .predicate(Developer::salary),
    );
    check(
        "L578",
        &Developer::new()
            .set(Developer::salary, 1)
            .predicate(Developer::salary),
    );
    check(
        "L579",
        &Developer::new()
            .set(Developer::salary, cast_int("1"))
            .predicate(Developer::salary),
    );
}

#[tokio::test]
async fn attribute_methods__test_user_defined_text_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    check("L600", &"text".to_owned().predicate());
    for value in FALSE_VALUES {
        check("L604", &value.to_owned().predicate());
    }
}

#[tokio::test]
async fn attribute_methods__test_user_defined_date_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    check("L616", &chrono::Utc::now().date_naive().predicate());
}

#[tokio::test]
async fn attribute_methods__test_user_defined_datetime_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    check("L627", &chrono::Utc::now().naive_utc().predicate());
}

#[tokio::test]
async fn attribute_methods__test_user_defined_time_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    check("L638", &chrono::Utc::now().time().predicate());
}

#[tokio::test]
async fn attribute_methods__test_user_defined_json_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    check("L649", &serde_json::json!({"key": "value"}).predicate());
    // `assert_not_predicate` records the assertion outcome: the refuted predicate held false.
    check("L652", &!serde_json::json!({}).predicate());
}

#[tokio::test]
async fn attribute_methods__test_custom_field_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `SELECT c1.*, c2.type AS string_value, c2.rating AS int_value FROM companies c1, companies
    // c2 WHERE c1.firm_id = c2.id AND c1.id = 2`: the two columns of company 2's firm.
    let client = Company::find(Id::new(2)).on(&tx).await.expect("client");
    let firm = Company::find(Id::new(client.firm_id.expect("firm")))
        .on(&tx)
        .await
        .expect("firm");
    check("L663", &firm.type_);
    check("L664", &firm.type_.predicate());
    check("L667", &!Some("  ".to_owned()).predicate());
    check("L669", &firm.rating);
    check("L670", &firm.rating.predicate());
    check("L673", &!Some(0_i64).predicate());
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    AtTopic::new()
        .set(AtTopic::title, "Budget".to_owned())
        .create()
        .on(&tx)
        .await
        .expect("create");
    let rows = AtTopic::query()
        .select((AtTopic::id, sql::val(1).eq(sql::val(2))))
        .all()
        .on(&tx)
        .await
        .expect("select");
    check("L743", &!rows[0].1.predicate());
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    AtTopic::new()
        .set(AtTopic::title, "Budget".to_owned())
        .create()
        .on(&tx)
        .await
        .expect("create");
    let rows = AtTopic::query()
        .select((AtTopic::id, sql::val(2).eq(sql::val(2))))
        .all()
        .on(&tx)
        .await
        .expect("select");
    check("L749", &rows[0].1.predicate());
}
