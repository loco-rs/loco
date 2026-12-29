//! `activemodel/test/cases/errors_test.rb`: 87 manifest rows.
//!
//! Where a Ruby test names an attribute by a string (`errors["name"]`) the port uses the column again:
//! a column is the only key. A `Proc` given as a type or message is called by the caller here.

use crate::support::{all_details, error, hash, or_nil, set, sym};
use loco_orm::error::{ErrorFilter, ErrorKind, ValidationError, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm_conformance::oracle::{check_held, check_pair_equal, check_passes, unchecked};
use loco_orm_conformance::prelude::*;
use serde_json::json;

#[model(primary_key = none)]
struct Person {
    name: Option<String>,
    age: Option<i64>,
    gender: Option<String>,
    email: Option<String>,
    foo: Option<String>,
    baz: Option<String>,
}

/// `Person.human_attribute_name(attr)` is `attr` in the Ruby test.
fn names() -> Messages {
    ["name", "name_test", "email"]
        .into_iter()
        .fold(Messages::new(), |m, name| {
            m.attribute_name_at::<Person>(name, name)
        })
}

/// `Person#validate!`.
fn validate(name: Option<&str>, errors: &mut ValidationErrors) {
    if name.is_none() {
        errors.push(
            ValidationError::new(Person::name, ErrorKind::Blank).with_message("cannot be nil"),
        );
    }
}

/// `errors.add(:name, "text")` as a value.
fn own(text: &str) -> ValidationError {
    ValidationError::new(Person::name, ErrorKind::Custom).with_message(text)
}

/// `too_long` with no `count`.
const TOO_LONG: ErrorKind = ErrorKind::Named("too_long");

#[tokio::test]
async fn am__errors__test_delete() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    errors.delete(Person::name);
    check("L37", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_include() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    check(
        "L43",
        &errors.include(Person::foo).then(
            || json!({ "__errors": { ":foo": errors.on(Person::foo).iter().collect::<Vec<_>>() } }),
        ),
    );
    check(
        "L44",
        &errors.include(Person::foo).then(
            || json!({ "__errors": { ":foo": errors.on(Person::foo).iter().collect::<Vec<_>>() } }),
        ),
    );
}

#[tokio::test]
async fn am__errors__test_each_when_arity_is_negative() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    errors.add_kind(Person::gender, ErrorKind::Blank);
    check(
        "L52",
        &errors
            .objects()
            .map(|e| Sym::new(e.attribute()))
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn am__errors__test_any() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::default());
    check("L58", &!errors.is_empty());
    check("L59", &errors.objects().any(|_| true));
}

#[tokio::test]
async fn am__errors__test_first() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    let first: Option<ValidationError> = errors.first();
    check_passes("L67", first.is_some());
}

#[tokio::test]
async fn am__errors__test_dup() {
    let _cx = Cx::active_model().await;
    // The two sets do not share their list: emptying the copy leaves the original as it was.
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::default());
    let mut dup = errors.clone();
    dup.clear();
    check_passes("L74", errors.len() == 1);
}

#[tokio::test]
async fn am__errors__test_has_key() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    check("L80", &errors.include(Person::foo));
    check("L81", &errors.include(Person::foo));
}

#[tokio::test]
async fn am__errors__test_has_no_key() {
    let _cx = Cx::active_model().await;
    check("L86", &ValidationErrors::new().include(Person::name));
}

#[tokio::test]
async fn am__errors__test_key() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    check("L92", &errors.include(Person::foo));
    check("L93", &errors.include(Person::foo));
}

#[tokio::test]
async fn am__errors__test_no_key() {
    let _cx = Cx::active_model().await;
    check("L98", &ValidationErrors::new().include(Person::name));
}

#[tokio::test]
async fn am__errors__test_clear_errors() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    validate(None, &mut errors);
    check("L105", &errors.len());
    errors.clear();
    check("L107", &set(&errors));
}

#[tokio::test]
async fn am__errors__test_error_access_is_indifferent() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "omg");
    check("L114", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_attribute_names_returns_the_error_attributes() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    errors.add(Person::baz, "zomg");
    let names: Vec<Sym> = errors.attribute_names().into_iter().map(Sym::new).collect();
    check("L122", &names);
}

#[tokio::test]
async fn am__errors__test_attribute_names_only_returns_unique_attribute_names() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    errors.add(Person::foo, "zomg");
    let names: Vec<Sym> = errors.attribute_names().into_iter().map(Sym::new).collect();
    check("L130", &names);
}

#[tokio::test]
async fn am__errors__test_attribute_names_returns_an_empty_array_after_try_to_get_a_message_only() {
    let _cx = Cx::active_model().await;
    let errors = ValidationErrors::new();
    let _ = errors.on(Person::foo).iter().collect::<Vec<_>>();
    let _ = errors.on(Person::baz);
    let names: Vec<Sym> = errors.attribute_names().into_iter().map(Sym::new).collect();
    check("L138", &names);
}

#[tokio::test]
async fn am__errors__test_detecting_whether_there_are_errors_with_empty_blank_include() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    let _ = errors.on(Person::foo).iter().collect::<Vec<_>>();
    check("L144", &set(&errors));
    check("L145", &errors.is_empty());
    check_held("L146", &["refute_includes"], !errors.include(Person::foo));
    errors.add(Person::foo, "New error");
    check("L149", &set(&errors));
    check("L150", &!errors.is_empty());
    check_held("L151", &["assert_includes"], errors.include(Person::foo));
}

#[tokio::test]
async fn am__errors__test_include_does_not_add_a_key_to_messages_hash() {
    let _cx = Cx::active_model().await;
    let errors = ValidationErrors::new();
    let _ = errors.include(Person::foo);
    check("L158", &errors.to_json().contains_key("foo"));
}

#[tokio::test]
async fn am__errors__test_adding_errors_using_conditionals_with_person_validate() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    validate(None, &mut errors);
    check("L164", &names().full_messages::<Person>(&errors));
    check("L165", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_creates_an_error_object_and_returns_it() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    let added = errors.add_kind(Person::name, ErrorKind::Blank);
    check("L172", &Sym::new(added.attribute()));
    check("L173", &Sym::new(added.kind().code()));
    let first = errors.first().unwrap();
    check("L174", &error::<Person>(&first, &names(), &[]));
    check_pair_equal("L174#0", &added, &first);
}

#[tokio::test]
async fn am__errors__test_add_with_type_as_symbol() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    check("L181", &Sym::new(errors.first().unwrap().kind().code()));
    check("L182", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_with_type_as_string() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "custom msg");
    check("L191", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_with_type_as_nil() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::default());
    check("L198", &Sym::new(errors.first().unwrap().kind().code()));
    check("L199", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_with_type_as_proc_which_evaluates_to_string() {
    // The ORM takes a message, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let message = || "custom msg";
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, message());
    check("L209", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_type_being_proc_which_evaluates_to_symbol() {
    // The ORM takes a kind, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let kind = || ErrorKind::Blank;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, kind());
    check("L218", &Sym::new(errors.first().unwrap().kind().code()));
    check("L219", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_an_error_message_on_a_specific_attribute_with_a_defined_type() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind_with(Person::name, ErrorKind::Blank, "cannot be blank");
    check("L225", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_initialize_options_message_as_proc_which_evaluates_to_string() {
    // The ORM takes a message, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let message = || "custom msg";
    let mut errors = ValidationErrors::new();
    errors.push(ValidationError::new(Person::name, ErrorKind::Blank).with_message(message()));
    check("L235", &Sym::new(errors.first().unwrap().kind().code()));
    check("L236", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_add_with_options_message_as_proc_which_evaluates_to_string_where_type_is_nil(
) {
    // The ORM takes a message, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let message = || "custom msg";
    let mut errors = ValidationErrors::new();
    errors.push(ValidationError::new(Person::name, ErrorKind::default()).with_message(message()));
    check("L246", &Sym::new(errors.first().unwrap().kind().code()));
    check("L247", &errors.on(Person::name).to_vec());
}

#[tokio::test]
async fn am__errors__test_added_when_attribute_was_added_through_a_collection() {
    let _cx = Cx::active_model().await;
    let on_member = |kind| ValidationError::named("family_members.name", kind);
    let mut errors = ValidationErrors::new();
    errors.push(on_member(ErrorKind::TooLong { count: 25 }));
    check(
        "L253",
        &errors.added(&on_member(ErrorKind::TooLong { count: 25 })),
    );
    check("L254", &errors.added(&on_member(TOO_LONG)));
    check(
        "L255",
        &errors.added(&on_member(TOO_LONG).with_option("name", "hello")),
    );
}

#[tokio::test]
async fn am__errors__test_added_ignores_callback_option() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.push(ValidationError::new(Person::name, TOO_LONG).with_option("if", true));
    check(
        "L262",
        &errors.added(&ValidationError::new(Person::name, TOO_LONG)),
    );
}

#[tokio::test]
async fn am__errors__test_added_ignores_message_option() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.push(ValidationError::new(Person::name, TOO_LONG).with_message("foo"));
    check(
        "L269",
        &errors.added(&ValidationError::new(Person::name, TOO_LONG)),
    );
}

#[tokio::test]
async fn am__errors__test_added_detects_indifferent_if_a_specific_error_was_added_to_the_object() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check("L275", &errors.added(&own("cannot be blank")));
    check(
        "L276",
        &errors.added_message(Person::name, "cannot be blank"),
    );
}

#[tokio::test]
async fn am__errors__test_added_handles_symbol_message() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    check(
        "L282",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::Blank)),
    );
}

#[tokio::test]
async fn am__errors__test_added_returns_true_when_string_attribute_is_used_with_a_symbol_message() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    check(
        "L288",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::Blank)),
    );
}

#[tokio::test]
async fn am__errors__test_added_handles_proc_messages() {
    // The ORM takes a message, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let message = || "cannot be blank";
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, message());
    check("L295", &errors.added(&own(message())));
}

#[tokio::test]
async fn am__errors__test_added_defaults_message_to_invalid() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::default());
    check(
        "L301",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::default())),
    );
}

#[tokio::test]
async fn am__errors__test_added_matches_the_given_message_when_several_errors_are_present_for_the_same_attribute(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::name, "is invalid");
    check("L308", &errors.added(&own("cannot be blank")));
    check("L309", &errors.added(&own("is invalid")));
    check("L310", &errors.added(&own("incorrect")));
}

#[tokio::test]
async fn am__errors__test_added_returns_false_when_no_errors_are_present() {
    let _cx = Cx::active_model().await;
    let errors = ValidationErrors::new();
    check(
        "L315",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::default())),
    );
}

#[tokio::test]
async fn am__errors__test_added_returns_false_when_checking_a_nonexisting_error_and_other_errors_are_present_for_the_given_attribute(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "is invalid");
    check("L321", &errors.added(&own("cannot be blank")));
}

#[tokio::test]
async fn am__errors__test_added_returns_false_when_checking_for_an_error_but_not_providing_message_argument(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check(
        "L327",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::default())),
    );
}

#[tokio::test]
async fn am__errors__test_added_returns_false_when_checking_for_an_error_with_an_incorrect_or_missing_option(
) {
    let _cx = Cx::active_model().await;
    let too_long = |count| ValidationError::new(Person::name, ErrorKind::TooLong { count });
    let mut errors = ValidationErrors::new();
    errors.push(too_long(25));
    check("L334", &errors.added(&too_long(25)));
    check(
        "L335",
        &errors.added_message(Person::name, "is too long (maximum is 25 characters)"),
    );
    check("L336", &errors.added(&too_long(24)));
    check(
        "L337",
        &errors.added(&ValidationError::new(Person::name, TOO_LONG)),
    );
    check("L338", &errors.added_message(Person::name, "is too long"));
}

#[tokio::test]
async fn am__errors__test_added_returns_false_when_checking_for_an_error_by_symbol_and_a_different_error_with_same_message_is_present(
) {
    let _cx = Cx::active_model().await;
    let (wrong, used) = (ErrorKind::Named("wrong"), ErrorKind::Named("used"));
    let catalog = Messages::new()
        .global_attribute_message(Person::name, &wrong, "is wrong")
        .global_attribute_message(Person::name, &used, "is wrong");
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, wrong.clone());
    let errors = catalog.translate::<Person>(&errors);
    check(
        "L345",
        &errors.added(&ValidationError::new(Person::name, used)),
    );
    check(
        "L346",
        &errors.added(&ValidationError::new(Person::name, wrong)),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_returns_false_when_checking_for_an_error_but_not_providing_message_argument(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check(
        "L352",
        &errors.of_kind(Person::name, ErrorKind::default().code()),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_returns_false_when_checking_a_nonexisting_error_and_other_errors_are_present_for_the_given_attribute(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "is invalid");
    check(
        "L358",
        &errors.added_message(Person::name, "cannot be blank"),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_returns_false_when_no_errors_are_present() {
    let _cx = Cx::active_model().await;
    let errors = ValidationErrors::new();
    check(
        "L363",
        &errors.of_kind(Person::name, ErrorKind::default().code()),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_matches_the_given_message_when_several_errors_are_present_for_the_same_attribute(
) {
    let _cx = Cx::active_model().await;
    // A text given as the kind asks for the message: `added_message`.
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::name, "is invalid");
    check(
        "L370",
        &errors.added_message(Person::name, "cannot be blank"),
    );
    check("L371", &errors.added_message(Person::name, "is invalid"));
    check("L372", &errors.added_message(Person::name, "incorrect"));
}

#[tokio::test]
async fn am__errors__test_of_kind_defaults_message_to_invalid() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::default());
    check(
        "L378",
        &errors.of_kind(Person::name, ErrorKind::default().code()),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_handles_proc_messages() {
    // The ORM takes a message, not a Proc: the port calls it (D6281).
    let _cx = Cx::active_model().await;
    let message = || "cannot be blank";
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, message());
    check("L385", &errors.added_message(Person::name, message()));
}

#[tokio::test]
async fn am__errors__test_of_kind_returns_true_when_string_attribute_is_used_with_a_symbol_message()
{
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    check("L391", &errors.of_kind(Person::name, "blank"));
}

#[tokio::test]
async fn am__errors__test_of_kind_handles_symbol_message() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    check("L397", &errors.of_kind(Person::name, "blank"));
}

#[tokio::test]
async fn am__errors__test_of_kind_detects_indifferent_if_a_specific_error_was_added_to_the_object()
{
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check(
        "L403",
        &errors.added_message(Person::name, "cannot be blank"),
    );
    check(
        "L404",
        &errors.added_message(Person::name, "cannot be blank"),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_ignores_options() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::TooLong { count: 25 });
    check("L411", &errors.of_kind(Person::name, "too_long"));
    check(
        "L412",
        &errors.added_message(Person::name, "is too long (maximum is 25 characters)"),
    );
}

#[tokio::test]
async fn am__errors__test_of_kind_returns_false_when_checking_for_an_error_by_symbol_and_a_different_error_with_same_message_is_present(
) {
    let _cx = Cx::active_model().await;
    let (wrong, used) = (ErrorKind::Named("wrong"), ErrorKind::Named("used"));
    let catalog = Messages::new()
        .global_attribute_message(Person::name, &wrong, "is wrong")
        .global_attribute_message(Person::name, &used, "is wrong");
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, wrong);
    let errors = catalog.translate::<Person>(&errors);
    check("L419", &errors.of_kind(Person::name, "used"));
    check("L420", &errors.of_kind(Person::name, "wrong"));
}

#[tokio::test]
async fn am__errors__test_size_calculates_the_number_of_error_messages() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check("L426", &errors.len());
}

#[tokio::test]
async fn am__errors__test_count_calculates_the_number_of_error_messages() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check("L432", &errors.objects().count());
}

#[tokio::test]
async fn am__errors__test_to_a_returns_the_list_of_errors_with_complete_messages_containing_the_attribute_names(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::name, "cannot be nil");
    check("L439", &names().full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__errors__test_to_hash_returns_the_error_messages_hash() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check("L445", &hash(errors.to_json()));
}

#[tokio::test]
async fn am__errors__test_messages_returns_empty_frozen_array_when_accessed_with_non_existent_attribute(
) {
    let _cx = Cx::active_model().await;
    unchecked(
        "L462",
        &["assert_raises"],
        "the empty list is a borrowed view with no `<<` or `clear` to refuse",
    );
    unchecked(
        "L463",
        &["assert_raises"],
        "the empty list is a borrowed view with no `<<` or `clear` to refuse",
    );
    let errors = ValidationErrors::new();
    check(
        "L461",
        &errors.on(Person::foo).iter().collect::<Vec<_>>().to_vec(),
    );
}

#[tokio::test]
async fn am__errors__test_full_messages_doesn_t_require_the_base_object_to_respond_to_errors() {
    let _cx = Cx::active_model().await;
    // `errors` stands on its own: no record is asked for anything.
    let names = Messages::new().attribute_name(Person::name, "foo");
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "bar");
    check("L484", &names.full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__errors__test_full_messages_creates_a_list_of_error_messages_with_the_attribute_name_included(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::name, "cannot be nil");
    check("L491", &names().full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__errors__test_full_messages_for_contains_all_the_error_messages_for_the_given_attribute_indifferent(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::name, "cannot be nil");
    check(
        "L498",
        &names().full_messages_for::<Person, _>(&errors, Person::name),
    );
}

#[tokio::test]
async fn am__errors__test_full_messages_for_does_not_contain_error_messages_from_other_attributes()
{
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    errors.add(Person::email, "cannot be blank");
    check(
        "L505",
        &names().full_messages_for::<Person, _>(&errors, Person::name),
    );
    check(
        "L506",
        &names().full_messages_for::<Person, _>(&errors, Person::name),
    );
}

#[tokio::test]
async fn am__errors__test_full_messages_for_returns_an_empty_list_in_case_there_are_no_errors_for_the_given_attribute(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be blank");
    check(
        "L512",
        &names().full_messages_for::<Person, _>(&errors, Person::email),
    );
}

#[tokio::test]
async fn am__errors__test_full_message_returns_the_given_message_when_attribute_is_base() {
    let _cx = Cx::active_model().await;
    check(
        "L517",
        &names().full_message_at::<Person>("base", "press the button"),
    );
}

#[tokio::test]
async fn am__errors__test_full_message_returns_the_given_message_with_the_attribute_name_included()
{
    let _cx = Cx::active_model().await;
    check(
        "L522",
        &names().full_message(Person::name, "cannot be blank"),
    );
    check(
        "L523",
        &names().full_message_at::<Person>("name_test", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__errors__test_as_json_creates_a_json_formatted_representation_of_the_errors_hash() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    validate(None, &mut errors);
    check("L530", &hash(errors.to_json()));
}

#[tokio::test]
async fn am__errors__test_as_json_with_full_messages_option_creates_a_json_formatted_representation_of_the_errors_containing_complete_messages(
) {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    validate(None, &mut errors);
    let full = names().to_json_full::<Person>(&errors);
    check("L537", &hash(full));
}

#[tokio::test]
async fn am__errors__test_generate_message_works_without_i18n_scope() {
    let _cx = Cx::active_model().await;
    unchecked(
        "L542",
        &["refute_respond_to"],
        "a Rust type has no `respond_to?`; `Person` declares no scope of its own",
    );
    let message = names().generate_message(Person::name, &ErrorKind::Blank, None, None);
    check("L543", &message);
}

#[tokio::test]
async fn am__errors__test_details_returns_added_error_detail() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    check("L551", &all_details(&errors));
}

#[tokio::test]
async fn am__errors__test_details_returns_added_error_detail_with_custom_option() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.push(
        ValidationError::new(Person::name, ErrorKind::Named("greater_than"))
            .with_option("count", 5),
    );
    check("L557", &all_details(&errors));
    // The built-in kind carries its count.
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::GreaterThan { count: "5".into() });
    check("L557#0", &all_details(&errors));
}

#[tokio::test]
async fn am__errors__test_details_do_not_include_message_option() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind_with(Person::name, ErrorKind::Invalid, "is bad");
    check("L563", &all_details(&errors));
}

/// `errors.add(:baz, nil)` has no counterpart: a failure always has a kind. The other three are compared.
#[tokio::test]
async fn am__errors__test_details_retains_original_type_as_error() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "cannot be nil");
    errors.add(Person::foo, "bar");
    errors.push(
        ValidationError::new(Person::age, ErrorKind::Invalid)
            .with_option("count", 3)
            .with_message("%{count} is too low"),
    );
    let rails = json!({
        ":name": [{ ":error": "cannot be nil" }],
        ":foo": [{ ":error": "bar" }],
        ":age": [{ ":error": { "__sym": "invalid" }, ":count": 3 }],
    });
    check_held("L573", &["assert_equal"], all_details(&errors) == rails);
}

#[tokio::test]
async fn am__errors__test_group_by_attribute() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind_with(Person::name, ErrorKind::Invalid, "is bad");
    let groups = errors.group_by_attribute().into_iter().map(|(name, list)| {
        let list = list
            .iter()
            .map(|e| error::<Person>(e, &names(), &[]))
            .collect();
        (name, list)
    });
    check("L589", &hash(groups.collect()));
}

#[tokio::test]
async fn am__errors__test_dup_duplicates_details() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    let mut dup = errors.clone();
    dup.add_kind(Person::name, ErrorKind::Taken);
    check("L597", &all_details(&errors));
    check_held(
        "L597#0",
        &["refute_equal"],
        all_details(&dup) != all_details(&errors),
    );
}

#[tokio::test]
async fn am__errors__test_delete_returns_nil_when_no_errors_were_deleted() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    check("L603", &or_nil(errors.delete(Person::name)));
}

#[tokio::test]
async fn am__errors__test_delete_removes_details_on_given_attribute() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    errors.delete(Person::name);
    check(
        "L610",
        &errors.added(&ValidationError::new(Person::name, ErrorKind::default())),
    );
}

#[tokio::test]
async fn am__errors__test_delete_returns_the_deleted_messages() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    check("L616", &errors.delete(Person::name));
}

#[tokio::test]
async fn am__errors__test_clear_removes_details() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    check("L623", &errors.details_json().len());
    errors.clear();
    check("L625", &all_details(&errors));
}

#[tokio::test]
async fn am__errors__test_details_returns_empty_array_when_accessed_with_non_existent_attribute() {
    let _cx = Cx::active_model().await;
    unchecked(
        "L632",
        &["assert_raises"],
        "the list is the caller's own: there is nothing frozen to refuse a change",
    );
    unchecked(
        "L633",
        &["assert_raises"],
        "the list is the caller's own: there is nothing frozen to refuse a change",
    );
    let errors = ValidationErrors::new();
    let kinds = errors.matching(&ErrorFilter::on(Person::foo));
    check(
        "L631",
        &kinds.iter().map(|e| hash(e.details())).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn am__errors__test_copy_errors() {
    let _cx = Cx::active_model().await;
    unchecked("L644", &["assert_same"], "an error holds no record");
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    let copy = errors.clone();
    check(
        "L642",
        &copy.added(&ValidationError::new(Person::name, ErrorKind::Invalid)),
    );
}

#[tokio::test]
async fn am__errors__test_import_does_not_mutate_the_override_options_passed_in() {
    // The overrides are given by value, so nothing could change the caller's; that is all Rails' test
    // asks.
    let _cx = Cx::active_model().await;
    // `import` with `attribute:` and `type:` is `on_named` and `of_kind`.
    let original = ValidationError::new(Person::name, ErrorKind::Invalid);
    let (attribute, kind) = ("age", ErrorKind::Blank);
    let mut errors = ValidationErrors::new();
    errors.push(original.on_named(attribute).of_kind(kind.clone()));
    check(
        "L655",
        &json!({ ":attribute": attribute, ":type": kind.code() }),
    );
}

#[tokio::test]
async fn am__errors__test_merge_errors() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Invalid);
    let mut person = ValidationErrors::new();
    person.add_kind(Person::name, ErrorKind::Blank);
    person.merge(&errors);
    check(
        "L666",
        &person.added(&ValidationError::new(Person::name, ErrorKind::Invalid)),
    );
    check(
        "L667",
        &person.added(&ValidationError::new(Person::name, ErrorKind::Blank)),
    );
}
