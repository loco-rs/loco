//! Validation options that follow `ActiveModel`: none of these needs a database.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::model::Model;
use loco_orm::prelude::*;

thread_local! {
    static HISTORY: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn log(event: &'static str) {
    HISTORY.with_borrow_mut(|h| h.push(event));
}

fn history() -> Vec<&'static str> {
    HISTORY.with_borrow_mut(std::mem::take)
}

#[model(table_name = "vr_docs", callbacks, contexts = [publish, archive])]
pub struct Doc {
    id: Id<Doc>,
    title: Option<String>,
}

impl Callbacks for Doc {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation_on(DocContext::Publish, |_| {
                log("publish");
                Ok(())
            })
            .before_validation_on([DocContext::Publish, DocContext::Archive], |_| {
                log("either");
                Ok(())
            })
            .before_validation_except_on(DocContext::Archive, |_| {
                log("not archive");
                Ok(())
            })
            .validate_on(Op::Create, |_, _| log("create"))
            .validate_except_on(Op::Create, |_, _| log("not create"))
            .after_validation_on(DocContext::Archive, |_| {
                log("after archive");
                Ok(())
            })
            .after_validation_except_on([DocContext::Publish, DocContext::Archive], |_| {
                log("after neither");
                Ok(())
            });
    }
}

#[test]
fn validation_callbacks_take_contexts() {
    let doc = || Doc::new().set(Doc::title, "t");
    doc().validate().unwrap();
    assert_eq!(history(), ["not archive", "create", "after neither"]);
    doc().context(DocContext::Publish).validate().unwrap();
    assert_eq!(
        history(),
        ["publish", "either", "not archive", "not create"]
    );
    doc().context(DocContext::Archive).validate().unwrap();
    assert_eq!(history(), ["either", "not create", "after archive"]);
}

#[model(primary_key = none)]
pub struct Signup {
    #[validate(confirmation)]
    name: Option<String>,
    #[transient]
    name_confirmation: Option<String>,
    #[validate(confirmation(case_sensitive = false, message = "%{attribute} differs"))]
    email: Option<String>,
    #[transient]
    email_confirmation: Option<String>,
}

#[test]
fn confirmation_compares_with_the_confirmation_attribute() {
    let ok = Signup::new().set(Signup::name, "Ann");
    ok.validate().unwrap();
    let errors = Signup::new()
        .set(Signup::name, "Ann")
        .set(Signup::name_confirmation, "ann")
        .set(Signup::email, "a@b.c")
        .set(Signup::email_confirmation, "A@B.C")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.full_messages(),
        ["Name confirmation doesn't match Name"]
    );
    let errors = Signup::new()
        .set(Signup::email_confirmation, "x")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.on(Signup::email_confirmation).to_vec(),
        ["Email differs"]
    );
    // The catalogue's name for the confirmed attribute.
    let errors = Signup::new()
        .set(Signup::name_confirmation, "x")
        .validate()
        .unwrap_err();
    let messages = Messages::new().attribute_name(Signup::name, "Full name");
    assert_eq!(
        messages
            .translate::<Signup>(&errors)
            .on(Signup::name_confirmation)
            .to_vec(),
        ["doesn't match Full name"]
    );
}

#[model(primary_key = none)]
pub struct Listed {
    #[validate(inclusion = ["a", "b"])]
    list: Option<String>,
    #[validate(inclusion = ["a", "b"], allow_nil)]
    optional: Option<String>,
    #[validate(inclusion = "aaa"..="bbb", allow_nil)]
    #[validate(exclusion = "abc"..="abd")]
    range: Option<String>,
    #[validate(inclusion = 0.., allow_nil)]
    #[validate(exclusion = ..=5)]
    number: Option<i64>,
    #[validate(inclusion(list_by = |draft| draft.get(Listed::optional).into_iter().collect::<Vec<_>>()), allow_nil)]
    of_record: Option<String>,
}

#[test]
fn lists_and_ranges_read_as_in_rails() {
    let errors = Listed::new().validate().unwrap_err();
    assert_eq!(errors.full_messages(), ["List is not included in the list"]);
    let listed = || Listed::new().set(Listed::list, "a");
    for (text, valid) in [
        ("aaa", true),
        ("bbb", true),
        ("aaab", false),
        ("abc", false),
    ] {
        assert_eq!(
            listed().set(Listed::range, text).validate().is_ok(),
            valid,
            "{text}"
        );
    }
    for (number, valid) in [(-1, false), (5, false), (6, true)] {
        assert_eq!(
            listed().set(Listed::number, number).validate().is_ok(),
            valid
        );
    }
    let of_record = listed()
        .set(Listed::optional, "b")
        .set(Listed::of_record, "b");
    of_record.validate().unwrap();
    assert!(listed().set(Listed::of_record, "b").validate().is_err());
}

#[model(primary_key = none)]
pub struct Formatted {
    #[validate(format = r"\A[a-z]*\z")]
    slug: Option<String>,
    #[validate(format(with = r"\A[a-z]+\z", message = "can't be %{value}"))]
    code: Option<String>,
    #[validate(format(without = "foo"))]
    #[validate(format(with = r"(?m)^bar$", multiline), allow_nil)]
    body: Option<String>,
    #[validate(format(with_by = |draft| if draft.get(Formatted::slug).is_some() {
        regex::Regex::new("^s").unwrap()
    } else {
        regex::Regex::new("^n").unwrap()
    }), allow_nil)]
    of_record: Option<String>,
}

#[test]
fn format_takes_without_and_reads_null_as_empty() {
    let errors = Formatted::new().validate().unwrap_err();
    assert_eq!(errors.full_messages(), ["Code can't be "]);
    let ok = || Formatted::new().set(Formatted::code, "x");
    ok().validate().unwrap();
    ok().set(Formatted::body, "x\nbar").validate().unwrap();
    assert!(ok().set(Formatted::body, "foo\nbar").validate().is_err());
    ok().set(Formatted::of_record, "n").validate().unwrap();
    assert!(ok().set(Formatted::of_record, "s").validate().is_err());
}

/// A validator with options, for text of any model.
struct StartsWith {
    prefix: &'static str,
}

impl<M: Model> EachValidator<M, String> for StartsWith {
    fn validate_each(
        &self,
        record: &Validator<'_, M>,
        attribute: &'static str,
        value: Option<&String>,
    ) {
        if !value.is_some_and(|v| v.starts_with(self.prefix)) {
            record.add_message(attribute, format!("does not start with {}", self.prefix));
        }
    }
}

fn no_shouting<M: Model>(
    record: &Validator<'_, M>,
    attribute: &'static str,
    value: Option<&String>,
) {
    if value.is_some_and(|v| v.ends_with('!')) {
        record.add(attribute, ErrorKind::Named("too_loud"));
    }
}

#[model(primary_key = none)]
pub struct Checked {
    #[validate(with = StartsWith { prefix: "Mr." }, allow_nil)]
    name: Option<String>,
    #[validate(with = no_shouting)]
    motto: Option<String>,
    #[validate(presence(message_key = too_quiet), options(unit = "dB"))]
    #[validate(acceptance(allow_nil = false, message = "say yes"))]
    terms: Option<bool>,
}

#[test]
fn validators_of_your_own_and_message_keys() {
    let errors = Checked::new()
        .set(Checked::name, "Ann")
        .set(Checked::motto, "Go!")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.full_messages(),
        [
            "Name does not start with Mr.",
            "Motto Translation missing: en.errors.messages.too_loud",
            "Terms can't be blank",
            "Terms say yes",
        ]
    );
    let messages = Messages::new()
        .message(&ErrorKind::Named("too_loud"), "is too loud")
        .model_message::<Checked>(&ErrorKind::Named("too_quiet"), "below 10 %{unit}");
    let translated = messages.translate::<Checked>(&errors);
    assert_eq!(translated.on(Checked::motto).to_vec(), ["is too loud"]);
    assert_eq!(
        translated.on(Checked::terms).to_vec(),
        ["below 10 dB", "say yes"]
    );
    assert!(errors.of_kind(Checked::terms, "blank"));
    // `unit` is part of the failure, as in Rails: `added?(:terms, :blank)` is false.
    assert!(!errors.has_kind(Checked::terms, &ErrorKind::Blank));
}

#[test]
fn full_messages_of_nested_paths() {
    let mut errors = ValidationErrors::new();
    for name in [
        "contacts[0].addresses[12].street",
        "contacts[0].addresses[12].country",
    ] {
        errors.add_kind_named(name, ErrorKind::Blank);
    }
    let messages = Messages::new()
        .path_name::<Checked>("contacts/addresses.country", "Country")
        .path_format::<Checked>("contacts/addresses.street", "%{message}!");
    assert_eq!(
        messages
            .clone()
            .customize_full_message()
            .full_messages::<Checked>(&errors),
        ["can't be blank!", "Country can't be blank"]
    );
    assert_eq!(
        messages.full_messages::<Checked>(&errors)[1],
        "Contacts[0] addresses[12] country can't be blank"
    );
    assert_eq!(
        Messages::new()
            .nested_format::<Checked>("contacts.addresses", "%{attribute}: %{message}")
            .customize_full_message()
            .full_messages::<Checked>(&errors)[0],
        "Contacts addresses street: can't be blank"
    );
}

/// Rails' `validates_with NeedsPrefix, prefix: "x"`: options in the fields, any model.
struct NeedsPrefix(&'static str);

impl<M: Model> ModelValidator<M> for NeedsPrefix {
    fn validate(&self, record: &Validator<'_, M>) {
        record.add_with("base", ErrorKind::Invalid, format!("needs {}", self.0));
    }
}

fn runs_another(record: &Validator<'_, Shared>) {
    record.validates_with(&NeedsPrefix("inner"));
}

fn is_long<M: Model>(_: &Draft<'_, M>) -> bool {
    false
}

#[model(
    primary_key = none,
    validate(with = NeedsPrefix("outer")),
    validate(with = NeedsPrefix("skipped"), when = is_long),
    validate(with = NeedsPrefix("kept"), unless = [is_long, |_| false]),
    validate = runs_another
)]
pub struct Shared {
    #[validate(inclusion = "abcde")]
    letters: Option<String>,
}

#[test]
fn shared_model_validators_and_text_as_a_list() {
    let errors = Shared::new()
        .set(Shared::letters, "bcd")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.base().to_vec(),
        ["needs outer", "needs kept", "needs inner"]
    );
    assert_eq!(errors.len(), 3);
    let errors = Shared::new()
        .set(Shared::letters, "bd")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.on(Shared::letters).to_vec(),
        ["is not included in the list"]
    );
}

#[model(primary_key = none)]
pub struct Pledge {
    #[transient]
    #[validate(presence)]
    pub code_word: Option<String>,
    #[validate(numericality(greater_than = 5, message = "is odd"))]
    pub amount: Option<i32>,
    #[validate(numericality(in_range = 1..=3, message = "is off"))]
    pub stars: Option<i32>,
}

#[test]
fn messages_reach_transient_attributes_and_missing_numbers() {
    let messages = Messages::new()
        .attribute_name(Pledge::code_word, "Secret")
        .attribute_message(Pledge::code_word, &ErrorKind::Blank, "must be said");
    let errors = Pledge::new().set(Pledge::stars, 9).validate().unwrap_err();
    // The columns' rules run first, then those of the transient attributes.
    assert_eq!(
        messages.full_messages::<Pledge>(&messages.translate::<Pledge>(&errors)),
        ["Amount is odd", "Stars is off", "Secret must be said"]
    );
}
