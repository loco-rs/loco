//! `validations_test.rb`.
//!
//! `WrongReply.create!` is `WrongReply::new().create(&tx)`: a create whose
//! `#[validate]` rules fail answers `Error::Validation` and sends no statement.
//! `save(validate: false)` is `.skip_validation()` on the create shape.

use loco_orm::attributes::{Attribute, Typed};
use loco_orm::error::ValidationErrors;
use loco_orm::types::{AttributeInput, IntegerAttr};
use loco_orm::Build;
use loco_orm_conformance::ar::assoc::v1::{ContextReply, ContextReplyContext};
use loco_orm_conformance::ar::WrongReply;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use std::sync::Arc;

/// What was given to an attribute, as Rails recorded it.
fn input(given: &AttributeInput) -> serde_json::Value {
    match given {
        AttributeInput::Int(number) => serde_json::json!(number),
        AttributeInput::Text(text) => serde_json::json!(text),
        other => panic!("{other:?} was not given"),
    }
}

const FIXTURES: &[&str] = &["topics", "developers"];

#[tokio::test]
async fn validations__test_invalid_record_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `WrongReply.create!`, `WrongReply.new.save!`, and `r.save!` for a held `r`.
    check_err("L80", &WrongReply::new().create().on(&tx).await);
    check_err("L81", &WrongReply::new().create().on(&tx).await);
    let r = WrongReply::new().set(WrongReply::author_name, "r");
    let result = r.clone().create().on(&tx).await;
    check_err("L84", &result);
    let Err(Error::Validation(invalid)) = result else {
        panic!("stored");
    };
    let named = |record: &Build<WrongReply>| {
        let changed = record
            .changes()
            .iter()
            .map(|c| c.column().name())
            .collect::<Vec<_>>();
        (changed, record.attribute(WrongReply::author_name))
    };
    let same = |record: Build<WrongReply>| named(&record) == named(&r);
    // The record is the draft that was created: `assert_equal` of a new record asks for the same object.
    check_held("L87", &["assert_equal"], invalid.record().is_some_and(same));
}

#[tokio::test]
async fn validations__test_validate_with_bang() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `validate!` raises `RecordInvalid`: `validate()` answers the failures as `Err`.
    let invalid = WrongReply::new().validate().map_err(Error::Validation);
    check_err("L91", &invalid);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = [
        WrongReply::new().set(WrongReply::title, "OK"),
        WrongReply::new().set(WrongReply::title, "Wrong Create"),
    ];
    let created = WrongReply::query().create_all(rows).on(&tx).await;
    check_err("L105", &created);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `WrongReply.create!("title" => "OK") { |r| r.content = nil }`
    let r = WrongReply::new()
        .set(WrongReply::title, "OK")
        .set(WrongReply::content, None);
    check_err("L111", &r.create().on(&tx).await);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_many_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = ["OK", "Wrong Create"].map(|title| {
        let r = WrongReply::new().set(WrongReply::title, title);
        r.set(WrongReply::content, None)
    });
    let created = WrongReply::query().create_all(rows).on(&tx).await;
    check_err("L119", &created);
}

#[tokio::test]
async fn validations__test_save_without_validation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L128", &WrongReply::new().create().on(&tx).await.is_ok());
    check(
        "L129",
        &WrongReply::new()
            .skip_validation()
            .create()
            .on(&tx)
            .await
            .is_ok(),
    );
}

/// The failures of `validate()`, empty when it passed.
fn errors<T>(result: std::result::Result<T, ValidationErrors>) -> ValidationErrors {
    result.err().unwrap_or_default()
}

fn on(errors: &ValidationErrors, column: impl loco_orm::error::ErrorKey) -> Vec<String> {
    errors.on(column).map(str::to_owned).collect()
}

// `WrongReply`'s `on: :create`, `on: :update` and `on: :special_case` rules are
// `ContextReply` (unit V1, D102): `valid?(:name)` is `.context(..)`, and `valid?` on a new
// record is the create context, on a stored one the update context.

#[tokio::test]
async fn validations__test_valid_uses_create_context_when_new() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let errors = errors(
        ContextReply::new()
            .set(ContextReply::title, "Wrong Create")
            .validate(),
    );
    check("L22", &!errors.is_empty());
    check("L23", &!on(&errors, ContextReply::title).is_empty());
    check("L24", &on(&errors, ContextReply::title));
}

#[tokio::test]
async fn validations__test_valid_uses_update_context_when_persisted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = ContextReply::new()
        .set(ContextReply::title, "Bad")
        .set(ContextReply::content, "Good")
        .create()
        .on(&tx)
        .await;
    check("L31", &saved.is_ok());
    let r = saved.unwrap();
    let checked = r
        .change()
        .set(ContextReply::title, "Wrong Update")
        .validate();
    check("L34", &checked.is_ok());
    let errors = errors(checked);
    check("L36", &!on(&errors, ContextReply::title).is_empty());
    check("L37", &on(&errors, ContextReply::title));
}

#[tokio::test]
async fn validations__test_valid_using_special_context() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let special = ContextReplyContext::SpecialCase;
    let r = ContextReply::new()
        .set(ContextReply::title, "Valid title")
        .context(special)
        .validate();
    check("L42", &r.is_ok());
    check("L43", &on(&errors(r), ContextReply::author_name).join(""));

    let r = ContextReply::new()
        .set(ContextReply::title, "Valid title")
        .set(ContextReply::author_name, "secret")
        .set(ContextReply::content, "Good")
        .context(special)
        .validate();
    check("L47", &r.is_ok());

    let r = ContextReply::new()
        .set(ContextReply::title, "Valid title")
        .set(ContextReply::content, "Good")
        .context(special)
        .validate();
    check("L50", &r.is_ok());
    check("L51", &on(&errors(r), ContextReply::author_name).join(""));

    let r = ContextReply::new()
        .set(ContextReply::title, "Valid title")
        .set(ContextReply::author_name, "secret")
        .set(ContextReply::content, "Good")
        .context(special)
        .validate();
    check("L54", &r.is_ok());
}

#[tokio::test]
async fn validations__test_invalid_using_multiple_contexts() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let r = ContextReply::new()
        .set(ContextReply::title, "Wrong Create")
        .context(ContextReplyContext::SpecialCase)
        .context(ContextReplyContext::Create)
        .validate();
    check("L59", &r.is_err());
    let errors = errors(r);
    check("L60", &on(&errors, ContextReply::author_name).join(""));
    check("L61", &on(&errors, ContextReply::title).join(""));
}

#[tokio::test]
async fn validations__test_validate() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let special = ContextReplyContext::SpecialCase;
    // `r.validate` (the create context) leaves `author_name` alone.
    check(
        "L68",
        &on(
            &errors(ContextReply::new().validate()),
            ContextReply::author_name,
        ),
    );
    check(
        "L71",
        &on(
            &errors(ContextReply::new().context(special).validate()),
            ContextReply::author_name,
        ),
    );
    check(
        "L76",
        &on(
            &errors(
                ContextReply::new()
                    .set(ContextReply::author_name, "secret")
                    .context(special)
                    .validate(),
            ),
            ContextReply::author_name,
        ),
    );
}

#[tokio::test]
async fn validations__test_validate_with_bang_and_context() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let special = ContextReplyContext::SpecialCase;
    let invalid = ContextReply::new()
        .context(special)
        .validate()
        .map_err(Error::Validation);
    check_err("L97", &invalid);
    let r = ContextReply::new()
        .set(ContextReply::title, "Valid title")
        .set(ContextReply::author_name, "secret")
        .set(ContextReply::content, "Good")
        .context(special)
        .validate();
    check("L101", &r.is_ok());
}

#[tokio::test]
async fn validations__test_validators() {
    use loco_orm_conformance::ar::va::{VaCompany, VaParrot};
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `Parrot.validators` / `validators_on(:name)`: the one `validates_presence_of :name`.
    check("L163", &VaParrot::validators().len());
    check("L164", &VaCompany::validators().len());
    check("L165", &VaParrot::validators_on(VaParrot::name).len());
    check("L166", &VaCompany::validators_on(VaCompany::name).len());
}

// The rows that were `na(R04)` (unit XN, D3302): text assigned to a typed attribute is cast, and
// the validator reads the cast value.

#[tokio::test]
async fn validations__test_throw_away_typing() {
    use loco_orm_conformance::ar::ValidDeveloper;
    let _cx = Cx::new(FIXTURES).await;
    // `Developer.new("name" => "David", "salary" => "100,000")`: the text is cast by the attribute, and the
    // salary range refuses the number.
    let salary = Arc::new(Typed::<IntegerAttr<i32>>::new());
    let salary = Attribute::from_user("salary", "100,000", salary);
    let AttributeInput::Int(number) = *salary.value().unwrap() else {
        panic!("an integer");
    };
    let d = ValidDeveloper::new()
        .set(ValidDeveloper::name, "David")
        .set(ValidDeveloper::salary, i32::try_from(number).unwrap());
    check("L142", &d.validate().is_err());
    check("L143", &d.attribute(ValidDeveloper::salary));
    check("L144", &input(salary.value_before_type_cast()));
}

#[tokio::test]
async fn validations__test_numericality_validation_checks_against_raw_value() {
    use loco_orm::validate::DecimalInput;
    use loco_orm_conformance::ar::assoc::xn::XnWibble;
    let _cx = Cx::new(FIXTURES).await;
    let raws = |text: &str, float: f64, exact: Decimal| {
        [
            DecimalInput::from(text),
            DecimalInput::from(float),
            DecimalInput::from(exact),
        ]
    };
    for raw in raws("97.179", 97.179, Decimal::new(97_179, 3)) {
        let subject = XnWibble::new().set(
            XnWibble::wibble,
            loco_orm::validate::DecimalInput::from(raw),
        );
        check("L192", &subject.attribute(XnWibble::wibble).unwrap());
        check("L193", &subject.validate().is_ok());
    }
    for raw in raws("97.174", 97.174, Decimal::new(97_174, 3)) {
        let subject = XnWibble::new().set(
            XnWibble::wibble,
            loco_orm::validate::DecimalInput::from(raw),
        );
        check("L198", &subject.attribute(XnWibble::wibble).unwrap());
        check("L199", &subject.validate().is_err());
    }
}

// ---- numericality and a custom getter (unit XB, sprint) ---------------------------------------------------

/// `PriceEstimate`: `validates_numericality_of :price`, and a getter that formats it.
#[model(table_name = "price_estimates")]
pub struct XbPriceEstimate {
    pub id: Id<XbPriceEstimate>,
    #[validate(numericality)]
    pub price: Option<i32>,
}
loco_orm_conformance::ser_model!(XbPriceEstimate);

impl XbPriceEstimate {
    /// `def price; number_to_currency super; end`: a method of its own, never what the validation reads.
    #[allow(
        clippy::single_option_map,
        reason = "helper named after the Rails method it ports; test code"
    )]
    fn price_formatted(price: Option<i32>) -> Option<String> {
        price.map(|p| format!("${p}.00"))
    }
}

#[tokio::test]
async fn validations__test_numericality_validator_wont_be_affected_by_custom_getter() {
    let cx = Cx::new(&["price_estimates"]).await;
    let tx = cx.tx().await;
    // `PriceEstimate.new(price: 50)`. A record holds the value alone; where it came from is known to the
    // attribute the application casts it with.
    let given = Attribute::from_user("price", 50, Arc::new(Typed::<IntegerAttr<i32>>::new()));
    let AttributeInput::Int(price) = *given.value().unwrap() else {
        panic!("an integer");
    };
    let draft = XbPriceEstimate::new().set(XbPriceEstimate::price, i32::try_from(price).unwrap());
    let price = draft.attribute(XbPriceEstimate::price);
    check("L206", &XbPriceEstimate::price_formatted(price));
    check("L207", &input(given.value_before_type_cast()));
    check("L208", &price);
    check("L210", &given.came_from_user());
    check("L211", &draft.validate().is_ok());
    let saved = draft.create().on(&tx).await.unwrap();
    // A save forgets the assignment.
    let given = given.forgetting_assignment().unwrap();
    check("L215", &!given.came_from_user());
    check("L216", &saved.valid().on(&tx).await.is_ok());
}

/// `Class.new(Topic) { validates_numericality_of :wibble, only_integer: true }`, on the topic's `title`.
#[model(table_name = "topics")]
pub struct WibbleTopic {
    pub id: Id<WibbleTopic>,
    #[validate(numericality(only_integer))]
    pub title: Option<String>,
}

#[tokio::test]
async fn validations__test_numericality_validation_with_mutation() {
    // The topic is a stored one with the text in its title: a draft hands out no value to change in place.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let first = WibbleTopic::first().on(&tx).await.unwrap().unwrap();
    let mut topic = WibbleTopic {
        title: Some("123-4567".to_owned()),
        ..first
    };
    let refused = topic.valid_without_queries().is_err();
    // `topic.wibble.gsub!("-", "")`: the text changed in place.
    topic.title.as_mut().unwrap().retain(|c| c != '-');
    check("L178", &(refused && topic.valid_without_queries().is_ok()));
}
