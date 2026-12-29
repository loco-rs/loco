//! `enum_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302). Rails casts
//! what an enum attribute is assigned (an integer, a label, a symbol, a blank string): `assign`, and `cast_input` for
//! the cast alone.
use super::enum_test::{awdr, is_first, is_not_first};
use super::models::*;
use loco_orm::types::cast;
use loco_orm::types::{AttributeInput, DbBoolEnum, DbIntEnum};
use loco_orm::CastInput as _;
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, known_gap, unchecked, Dialect};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

/// `Book.type_for_attribute(:status).cast(x)`.
fn type_cast(input: impl Into<AttributeInput>) -> Option<BStatus> {
    BStatus::cast_input(input.into()).unwrap()
}

/// `type.serialize(x)`: the stored value of what `x` is cast to.
fn type_serialize(input: impl Into<AttributeInput>) -> Option<i32> {
    type_cast(input).map(|status| status.as_int())
}

/// What Rails does with a value the enum has not: `cast` gives it back, `serialize` makes it nil.
fn unknown_is_an_error(key: &str, kind: &str) {
    unchecked(
        key,
        &[kind],
        "a value that is no variant cannot be returned as one: the cast is an error",
    );
}

#[tokio::test]
async fn enum__test_type_cast() {
    let _cx = Cx::new(FIXTURES).await;
    check("L18", &type_cast(0));
    check("L19", &type_cast(1));
    check("L20", &type_cast(2));
    // Rust has no symbols: `:proposed` is the same text as `"proposed"`.
    check("L22", &type_cast("proposed"));
    check("L23", &type_cast("written"));
    check("L24", &type_cast("published"));
    check("L26", &type_cast("proposed"));
    check("L27", &type_cast("written"));
    check("L28", &type_cast("published"));
    unknown_is_an_error("L30", "assert_equal");
    unknown_is_an_error("L31", "assert_equal");
}

#[tokio::test]
async fn enum__test_type_serialize() {
    let _cx = Cx::new(FIXTURES).await;
    check("L37", &type_serialize(0));
    check("L38", &type_serialize(1));
    check("L39", &type_serialize(2));
    // Rust has no symbols: `:proposed` is the same text as `"proposed"`.
    check("L41", &type_serialize("proposed"));
    check("L42", &type_serialize("written"));
    check("L43", &type_serialize("published"));
    check("L45", &type_serialize("proposed"));
    check("L46", &type_serialize("written"));
    check("L47", &type_serialize("published"));
    unknown_is_an_error("L49", "assert_nil");
    unknown_is_an_error("L50", "assert_nil");
}

#[tokio::test]
async fn enum__test_find_via_where_with_values_to_s() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.statuses[:published].to_s`: the stored integer as text, cast back to the variant.
    let as_text = |s: BStatus| s.as_int().to_string();
    let variant = |text: &str| {
        cast::integer(text)
            .and_then(|n| i32::try_from(n).ok())
            .and_then(BStatus::from_int)
            .unwrap()
    };
    let published = variant(&as_text(BStatus::Published));
    let written = variant(&as_text(BStatus::Written));
    let q = EBook::filter;
    is_first("L106", books::AWDR, q(EBook::status.eq(published)), &tx).await;
    is_not_first("L107", q(EBook::status.eq(written)), &tx).await;
    let twice = EBook::status.in_list([published, published]);
    is_first("L108", books::AWDR, q(twice), &tx).await;
    let twice = EBook::status.in_list([written, written]);
    is_not_first("L109", q(twice), &tx).await;
    is_not_first("L110", q(EBook::status.ne(published)), &tx).await;
    is_first("L111", books::AWDR, q(EBook::status.ne(written)), &tx).await;
    is_first("L112", books::AWDR, q(EBook::cover.eq(Cover::Soft)), &tx).await;
}

#[tokio::test]
async fn enum__test_find_via_where_with_large_number() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `status: [2, 9223372036854775808]`: a number the column cannot hold names no status, and Rails leaves it
    // out of the list too (`status = 2`).
    let statuses = |numbers: [&str; 2]| -> Vec<BStatus> {
        numbers
            .iter()
            .filter_map(|number| cast::integer_for_write(number, 4).ok().flatten())
            .filter_map(|n| i32::try_from(n).ok())
            .filter_map(BStatus::from_int)
            .collect()
    };
    let large = i64::MAX.unsigned_abs() + 1;
    let numbers = [2.to_string(), large.to_string()];
    let listed = EBook::status.in_list(statuses([&numbers[0], &numbers[1]]));
    is_first("L140", books::AWDR, EBook::filter(listed), &tx).await;
    let listed = EBook::status.in_list(statuses(["2", "9223372036854775808"]));
    is_first("L141", books::AWDR, EBook::filter(listed), &tx).await;
    // `status: 2..9223372036854775808`: Rails drops the end no status can reach and sends `status >= 2`.
    let from_two = || EBook::filter(EBook::status.in_range(BStatus::Published..));
    is_first("L142", books::AWDR, from_two(), &tx).await;
    is_first("L143", books::AWDR, from_two(), &tx).await;
}

#[tokio::test]
async fn enum__test_assign_empty_string_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await.change();
    let book = book.assign(EBook::status, "").unwrap();
    check("L375", &book.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_assign_long_empty_string_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await.change();
    let book = book.assign(EBook::status, "   ").unwrap();
    check("L390", &book.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_assign_false_value_to_a_field_defined_as_not_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await.change();
    let book = book.assign(EBook::status, false).unwrap();
    check("L380", &book.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_assign_false_value_to_a_field_defined_as_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await.change();
    let book = book.assign(EBook::boolean_status, false).unwrap();
    check(
        "L385",
        &book.attribute(EBook::boolean_status).map(|s| s.label()),
    );
}

#[tokio::test]
async fn enum__test_attribute_before_type_cast() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await.change();
    check("L414", &input(&book.before_type_cast(EBook::status)));
    check("L415", &book.attribute(EBook::status));
    let book = book.assign(EBook::status, "published").unwrap();
    check("L419", &input(&book.before_type_cast(EBook::status)));
    check("L420", &book.attribute(EBook::status));
}

/// An untyped value as Rails records it.
fn input(value: &AttributeInput) -> serde_json::Value {
    match value {
        AttributeInput::Nil => serde_json::Value::Null,
        AttributeInput::Int(n) => (*n).into(),
        AttributeInput::Text(text) => text.as_str().into(),
        other => format!("{other:?}").into(),
    }
}

#[tokio::test]
async fn enum__test_find_via_where_should_be_type_casted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::enabled().create(EBook::new()).on(&tx).await.unwrap();
    check("L148", &book.is_enabled());
    // `Book.boolean_statuses[:enabled].to_s`: the stored value as text, cast back to the boolean.
    let text = BooleanStatus::Enabled.as_bool().to_string();
    let enabled = cast::boolean(&text).and_then(BooleanStatus::from_bool);
    let found = EBook::filter(EBook::boolean_status.in_list(enabled))
        .last()
        .on(&tx)
        .await
        .unwrap();
    check("L151", &found);
    let soft = EBook::cover.eq(Cover::from_label("soft").unwrap());
    is_first("L152", books::AWDR, EBook::filter(soft), &tx).await;
    let not_hard = EBook::cover.ne(Cover::from_label("hard").unwrap());
    is_first("L153", books::AWDR, EBook::filter(not_hard), &tx).await;
}

/// `enum :status, ["9223372036854775808", "-9223372036854775809"]`: names that look like numbers.
#[db_enum(int)]
pub enum LargeName {
    #[label("9223372036854775808")]
    Large = 0,
    #[label("-9223372036854775809")]
    Small = 1,
}

#[model(table_name = "books")]
pub struct LargeNameBook {
    pub id: Id<LargeNameBook, i32>,
    pub status: Option<LargeName>,
}

#[tokio::test]
async fn enum__test_serializable_with_large_number_label() {
    use loco_orm::__private::{DbIntEnum, EnumLabels};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let names = ["9223372036854775808", "-9223372036854775809"];
    // `type.serializable?(name)`: the name is one of the enum's.
    check("L1034", &LargeName::from_label(names[0]).is_some());
    check("L1035", &LargeName::from_label(names[1]).is_some());
    for key in ["L1037", "L1038"] {
        unchecked(
            key,
            &["refute"],
            "an enum's number is an `i32`: one beyond its range cannot be handed to `from_int`",
        );
    }
    let mut stored = Vec::new();
    for name in names {
        let status = LargeName::from_label(name).unwrap();
        stored.push(
            LargeNameBook::new()
                .set(LargeNameBook::status, status)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    check("L1043", &stored[0].status.unwrap().as_int());
    check("L1044", &stored[1].status.unwrap().as_int());
    for ((key, name), made) in [("L1046", names[0]), ("L1047", names[1])]
        .into_iter()
        .zip(&stored)
    {
        let found =
            LargeNameBook::filter(LargeNameBook::status.eq(LargeName::from_label(name).unwrap()))
                .last()
                .on(&tx)
                .await
                .unwrap();
        check_held(
            key,
            &["assert_equal"],
            found.is_some_and(|b| b.id == made.id),
        );
    }
}
