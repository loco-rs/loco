//! `strict = MyError` (Rails `strict: MyError`), `into_error` as `validate!`, and the built-in rules a
//! `validate = f` function runs on the record.

use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::validate::Validator;
use loco_orm::Error;

#[derive(Debug)]
struct NoTitle(String);

impl std::fmt::Display for NoTitle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoTitle {}

#[model(primary_key = none)]
pub struct Page {
    #[validate(presence(strict = NoTitle))]
    pub title: Option<String>,
    #[validate(presence(strict))]
    pub slug: Option<String>,
    #[validate(presence)]
    pub body: Option<String>,
}

fn write_result(page: &loco_orm::Build<Page>) -> loco_orm::Result<()> {
    page.validate().map_err(ValidationErrors::into_error)
}

#[test]
fn a_strict_rule_raises_the_error_it_names() {
    let error = write_result(&Page::new()).unwrap_err();
    assert_eq!(error.label(), "strict_custom");
    assert_eq!(error.to_string(), "Title can't be blank");
    assert_eq!(error.validation().map(|e| e.len()), Some(3));
    let Error::StrictCustom { error, .. } = error else {
        panic!("the rule names its error");
    };
    assert_eq!(
        error.downcast_ref::<NoTitle>().map(|e| e.0.as_str()),
        Some("Title can't be blank")
    );

    let page = Page::new().set(Page::title, "a");
    let Err(Error::StrictValidation { message, .. }) = write_result(&page) else {
        panic!("`strict` alone raises StrictValidation");
    };
    assert_eq!(message, "Slug can't be blank");

    let page = page.set(Page::slug, "a");
    assert!(matches!(write_result(&page), Err(Error::Validation(_))));
    assert!(write_result(&page.set(Page::body, "b")).is_ok());
}

#[model(primary_key = none, validate = record_rules)]
pub struct Note {
    pub title: Option<String>,
    pub spam: Option<String>,
    pub text: Option<String>,
}

fn record_rules(v: &Validator<Note>) {
    v.presence(Note::title);
    v.absence(Note::spam);
    v.length(Note::text, 2..4);
    v.validates_each(
        Note::title,
        &|v: &Validator<Note>, name: &'static str, value: Option<&String>| {
            if value.is_none() {
                v.add_message(name, "is needed");
            }
        },
    );
}

#[test]
fn a_model_function_runs_the_built_in_rules() {
    let errors = Note::new().set(Note::spam, "x").validate().unwrap_err();
    assert_eq!(
        errors.full_messages(),
        [
            "Title can't be blank",
            "Spam must be blank",
            "Text is too short (minimum is 2 characters)",
            "Title is needed",
        ]
    );
    let note = Note::new().set(Note::title, "t");
    assert!(note.clone().set(Note::text, "abc").validate().is_ok());
    let errors = note.set(Note::text, "abcd").validate().unwrap_err();
    assert_eq!(
        errors.full_messages(),
        ["Text is too long (maximum is 3 characters)"]
    );
}

/// A price in cents, as an attribute type of its own.
pub struct Cents;

#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub struct Price(i64);

impl std::fmt::Display for Price {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} cents", self.0)
    }
}

impl loco_orm::validate::Numeric for Price {
    fn number(&self) -> Option<loco_orm::validate::Number> {
        Some(self.0.into())
    }
}

impl AttributeType for Cents {
    type Value = Price;
    type Db = i64;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<Price>> {
        Ok(match input {
            AttributeInput::Int(cents) => Some(Price(cents)),
            _ => None,
        })
    }
    fn deserialize(cents: i64) -> Price {
        Price(cents)
    }
    fn serialize(price: &Price) -> i64 {
        price.0
    }
}

/// The rules reach the model through a macro, closures included.
macro_rules! ware {
    ($with:expr) => {
        #[model(primary_key = none, validate(with = $with))]
        pub struct Ware {
            #[validate(numericality(less_than = 100), comparison(greater_than = Attr(Price(5))))]
            pub price: Option<Attr<Cents>>,
        }
    };
}
ware!(|v: &Validator<Ware>| {
    if v.get(Ware::price) == Some(Attr(Price(50))) {
        v.error(Ware::price, "is odd");
    }
});

#[test]
fn a_rule_reads_the_value_of_an_attribute_type() {
    let check = |cents| Ware::new().set(Ware::price, Attr(Price(cents))).validate();
    assert!(check(10).is_ok());
    let messages = |cents| {
        check(cents)
            .unwrap_err()
            .on(Ware::price)
            .to_vec()
            .join(", ")
    };
    assert_eq!(messages(5), "must be greater than 5 cents");
    assert_eq!(messages(100), "must be less than 100");
    assert_eq!(messages(50), "is odd");
}
