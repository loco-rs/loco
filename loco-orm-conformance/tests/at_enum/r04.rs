//! `enum_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302). Rails casts
//! what an enum attribute is assigned (an integer, a name, a symbol, a blank string); here the
//! cast is the step before the typed setter: `from_int`, `from_name` and `types::cast`.
use super::enum_test::{is_first, is_not_first};
use super::models::*;
use loco_orm::types::cast::{self, Casted};
use loco_orm::types::DbBoolEnum;
use loco_orm::types::DbIntEnum;
use loco_orm::types::EnumLabels;
use loco_orm::write::tracked::Tracked;
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, known_gap, unchecked, Dialect};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

/// `Book.type_for_attribute(:status).cast(x)`: an integer or a name becomes the name; what is
/// neither stays as it was given.
fn type_cast(input: &str) -> String {
    cast::integer(input)
        .filter(|_| input.trim().chars().all(|c| c.is_ascii_digit()))
        .and_then(|n| i32::try_from(n).ok())
        .and_then(BStatus::from_int)
        .or_else(|| BStatus::from_name(input))
        .map_or_else(|| input.to_owned(), |s| s.name().to_owned())
}

/// `type.serialize(x)`: the stored integer of an integer, or of a name; `nil` for neither.
fn type_serialize(input: &str) -> Option<i32> {
    let by_int = cast::integer(input)
        .filter(|_| input.trim().chars().all(|c| c.is_ascii_digit()))
        .and_then(|n| i32::try_from(n).ok());
    by_int.or_else(|| BStatus::from_name(input).map(|s| s.as_int()))
}

#[tokio::test]
async fn enum__test_type_cast() {
    let _cx = Cx::new(FIXTURES).await;
    for (key, input) in [("L18", "0"), ("L19", "1"), ("L20", "2")] {
        check(key, &type_cast(input));
    }
    for (key, input) in [
        ("L22", "proposed"),
        ("L23", "written"),
        ("L24", "published"),
    ] {
        check(key, &type_cast(input));
    }
    for (key, input) in [
        ("L26", "proposed"),
        ("L27", "written"),
        ("L28", "published"),
    ] {
        check(key, &type_cast(input));
    }
    // `:unknown` stays a symbol and `"unknown"` a string: what is no variant is left as it is.
    check("L30", &Sym::new(&type_cast("unknown")));
    check("L31", &type_cast("unknown"));
}

#[tokio::test]
async fn enum__test_type_serialize() {
    let _cx = Cx::new(FIXTURES).await;
    for (key, input) in [("L37", "0"), ("L38", "1"), ("L39", "2")] {
        check(key, &type_serialize(input));
    }
    for (key, input) in [
        ("L41", "proposed"),
        ("L42", "written"),
        ("L43", "published"),
    ] {
        check(key, &type_serialize(input));
    }
    for (key, input) in [
        ("L45", "proposed"),
        ("L46", "written"),
        ("L47", "published"),
    ] {
        check(key, &type_serialize(input));
    }
    check("L49", &type_serialize("unknown"));
    check("L50", &type_serialize("unknown"));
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

/// `enum :boolean_status, { enabled: true, disabled: false }`.
#[db_enum(bool, on(BooleanBook::boolean_status))]
enum BooleanStatus {
    #[stored(true)]
    Enabled,
    #[stored(false)]
    Disabled,
}

#[model(table_name = "books")]
struct BooleanBook {
    id: Id<BooleanBook, i32>,
    boolean_status: Option<BooleanStatus>,
}

#[allow(
    clippy::unused_async,
    reason = "the port keeps the async signature its call sites await; test code"
)]
/// `@book.status = text`: the variant a label names, or nil for a text that names none.
async fn assigned(cx: &Cx, text: &str) -> Option<BStatus> {
    let tx = cx.tx().await;
    let awdr = i32::try_from(books::AWDR).unwrap();
    let book = EBook::find(awdr).on(&tx).await.unwrap();
    let change = book.change().set(EBook::status, BStatus::from_label(text));
    change.unsaved().unwrap().status
}

#[tokio::test]
async fn enum__test_assign_empty_string_value() {
    let cx = Cx::new(FIXTURES).await;
    check(
        "L375",
        &assigned(&cx, "").await.map(super::models::BStatus::name),
    );
}

#[tokio::test]
async fn enum__test_assign_long_empty_string_value() {
    let cx = Cx::new(FIXTURES).await;
    check(
        "L390",
        &assigned(&cx, "   ").await.map(super::models::BStatus::name),
    );
}

#[tokio::test]
async fn enum__test_assign_false_value_to_a_field_defined_as_not_boolean() {
    let cx = Cx::new(FIXTURES).await;
    // `status = false`: `false` names no `status` variant (they are proposed, written, published).
    check(
        "L380",
        &assigned(&cx, "false")
            .await
            .map(super::models::BStatus::name),
    );
}

#[tokio::test]
async fn enum__test_assign_false_value_to_a_field_defined_as_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@book.boolean_status = false`: the stored value names the label.
    let mut book = Tracked::new(
        BooleanBook::new()
            .set(BooleanBook::boolean_status, BooleanStatus::Enabled)
            .create()
            .on(&tx)
            .await
            .unwrap(),
    );
    book.boolean_status = BooleanStatus::from_bool(false);
    check("L385", &book.is_disabled().then_some("disabled"));
}

#[tokio::test]
async fn enum__test_attribute_before_type_cast() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::find(i32::try_from(books::AWDR).unwrap())
        .on(&tx)
        .await
        .unwrap();
    // A typed record keeps no value from before the cast: `Casted` has it, made here from the column's integer and from
    // the text that is assigned.
    let stored = Casted::from_database(
        book.status.map(|s| s.as_int()).unwrap().to_string(),
        book.status,
    );
    check("L414", &stored.before_type_cast().parse::<i64>().unwrap());
    check("L415", &book.status.map(super::models::BStatus::name));
    // `@book.status = "published"`: the text assigned is what `_before_type_cast` holds.
    let typed = Casted::from_user("published", BStatus::from_name);
    check("L419", &typed.before_type_cast());
    check("L420", &typed.value().map(super::models::BStatus::name));
}

#[tokio::test]
async fn enum__test_find_via_where_should_be_type_casted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.enabled.create!`: the `enabled` boolean status.
    let book = BooleanBook::new()
        .set(BooleanBook::boolean_status, BooleanStatus::Enabled)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L148", &book.is_enabled());
    // `where(boolean_status: "true")`: the text is cast to the boolean.
    let enabled = cast::boolean(&true.to_string()).unwrap();
    check(
        "L151",
        &EBook::filter(EBook::boolean_status.eq(enabled))
            .order(EBook::id.desc())
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    // `where(cover: "soft")` / `where.not(cover: "hard")`: the label is cast to the value.
    let soft = Cover::from_name("soft").unwrap();
    let hard = Cover::from_name("hard").unwrap();
    check(
        "L152",
        &EBook::filter(EBook::cover.eq(soft))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L153",
        &EBook::filter(EBook::cover.ne(hard))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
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
