//! Attribute predicates of `attribute_methods_test.rb` (D254): `attribute_present?(:x)` is
//! `shape.present(col)` and `x?` is `row.predicate(col)` or, for a value read from anywhere,
//! `value.predicate()`. The attribute's own type decides, never a column name.
use loco_orm::raw::{self, WithValues};
use loco_orm::types::{cast, Attr, AttributeInput};
use loco_orm::{sql, Attribute};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::b::Boolean;
use loco_orm_conformance::schema::c::Company;
use loco_orm_conformance::schema::d::Developer;

use crate::models::{AtTopic, AtUserDefined};

const FIXTURES: &[&str] = &["topics", "developers", "companies"];

/// The texts of `ActiveModel::Type::Boolean::FALSE_VALUES`; Rails lists each as a string and as a
/// symbol, after `false` and `0`.
const FALSE_VALUES: [&str; 7] = ["0", "f", "F", "false", "FALSE", "off", "OFF"];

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
    let topic = |value: AttributeInput| {
        AtUserDefined::new().set(AtUserDefined::user_defined_text, Attr::cast(value).unwrap())
    };
    let predicate =
        |value: AttributeInput| topic(value).predicate(AtUserDefined::user_defined_text);
    check("L600", &predicate("text".into()));
    check("L604", &predicate(false.into()));
    check("L604", &predicate(0_i64.into()));
    for value in FALSE_VALUES {
        // The string, then the symbol.
        check("L604", &predicate(value.into()));
        check("L604", &predicate(value.into()));
    }
}

#[tokio::test]
async fn attribute_methods__test_user_defined_date_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    let topic = AtUserDefined::new().set(
        AtUserDefined::user_defined_date,
        chrono::Utc::now().date_naive(),
    );
    check("L616", &topic.predicate(AtUserDefined::user_defined_date));
}

#[tokio::test]
async fn attribute_methods__test_user_defined_datetime_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    let topic = AtUserDefined::new().set(
        AtUserDefined::user_defined_datetime,
        chrono::Utc::now().naive_utc(),
    );
    check(
        "L627",
        &topic.predicate(AtUserDefined::user_defined_datetime),
    );
}

#[tokio::test]
async fn attribute_methods__test_user_defined_time_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    let topic =
        AtUserDefined::new().set(AtUserDefined::user_defined_time, chrono::Utc::now().time());
    check("L638", &topic.predicate(AtUserDefined::user_defined_time));
}

#[tokio::test]
async fn attribute_methods__test_user_defined_json_attribute_predicate() {
    let _cx = Cx::new(&[]).await;
    let topic = |value| AtUserDefined::new().set(AtUserDefined::user_defined_json, value);
    let predicate = |value| topic(value).predicate(AtUserDefined::user_defined_json);
    check("L649", &predicate(serde_json::json!({"key": "value"})));
    // `assert_not_predicate` records the assertion outcome: the refuted predicate held false.
    check("L652", &!predicate(serde_json::json!({})));
}

#[tokio::test]
async fn attribute_methods__test_custom_field_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut object = raw::query::<WithValues<Company, (Option<String>, Option<i64>)>>(
        "SELECT c1.*, c2.type as string_value, c2.rating as int_value \
         FROM companies c1, companies c2 WHERE c1.firm_id = c2.id AND c1.id = 2",
    )
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap()
    .values;
    check("L663", &object.0);
    check("L664", &object.0.predicate());
    object.0 = Some("  ".to_owned());
    check("L667", &!object.0.predicate());
    check("L669", &object.1);
    check("L670", &object.1.predicate());
    // `object.int_value = "0"`, cast by the column's type.
    object.1 = cast::integer("0");
    check("L673", &!object.1.predicate());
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
