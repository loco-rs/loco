//! `validations_test.rb`.

use std::cell::RefCell;

use loco_orm::error::{Error, ErrorKind, ValidationErrors};
use loco_orm::validate::{MessageData, RuleInfo};
use loco_orm::Build;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

type Checked = Result<(), ValidationErrors>;

/// `errors[column]`, or `errors["title"]`.
fn on(t: &Checked, column: &str) -> Vec<String> {
    let Err(errors) = t else { return Vec::new() };
    let on = errors.iter().filter(|(name, _)| *name == column);
    on.map(|(_, message)| message.to_owned()).collect()
}

/// `errors.count`.
fn count(t: &Checked) -> usize {
    t.as_ref().err().map_or(0, |errors| errors.iter().count())
}

/// `assert_predicate t, :invalid?`.
fn invalid(line: &str, t: &Checked) {
    check_errors(line, t);
    check(line, &t.is_err());
}

/// `assert_predicate t, :valid?`.
fn valid(line: &str, t: &Checked) {
    check_errors(line, t);
    check(line, &t.is_ok());
}

/// How the traces show an `ActiveModel::Errors`: the messages of each attribute.
fn messages_of(errors: &ValidationErrors) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (name, message) in errors.iter() {
        let messages = map.entry(format!(":{name}"));
        let messages = messages.or_insert_with(|| serde_json::json!([]));
        messages.as_array_mut().unwrap().push(message.into());
    }
    serde_json::json!({ "__errors": map })
}

thread_local! {
    /// What the instance variables of the Rails objects note while they are validated: a rule and a
    /// callback of a draft read the record.
    static NOTES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn note(what: &'static str) {
    NOTES.with_borrow_mut(|notes| notes.push(what));
}

fn notes() -> Vec<&'static str> {
    NOTES.with_borrow_mut(std::mem::take)
}

/// `models/reply.rb`, with `Topic`'s `after_validation`.
#[model(
    callbacks,
    validate = errors_on_empty_content,
    validate(with = title_is_wrong_create, on = create),
    validate = check_empty_title,
    validate(with = check_content_mismatch, on = create),
    validate(with = check_wrong_update, on = update)
)]
struct Reply {
    id: Id<Reply>,
    title: Option<String>,
    content: Option<String>,
}

impl Callbacks for Reply {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_validation(|_| {
            note("after_validation_performed");
            Ok(())
        });
    }
}

fn check_empty_title(r: &Validator<Reply>) {
    if r.get(Reply::title).is_none_or(|t| t.is_empty()) {
        r.error(Reply::title, "is Empty");
    }
}

fn errors_on_empty_content(r: &Validator<Reply>) {
    if r.get(Reply::content).is_none_or(|c| c.is_empty()) {
        r.error(Reply::content, "is Empty");
    }
}

fn check_content_mismatch(r: &Validator<Reply>) {
    if r.get(Reply::title).is_some() && r.get(Reply::content).as_deref() == Some("Mismatch") {
        r.error(Reply::title, "is Content Mismatch");
    }
}

fn title_is_wrong_create(r: &Validator<Reply>) {
    if r.get(Reply::title).as_deref() == Some("Wrong Create") {
        r.error(Reply::title, "is Wrong Create");
    }
}

fn check_wrong_update(r: &Validator<Reply>) {
    if r.get(Reply::title).as_deref() == Some("Wrong Update") {
        r.error(Reply::title, "is Wrong Update");
    }
}

/// `Topic` with the rules a test adds to it; the model's own options come first, in brackets.
macro_rules! topic {
    ($name:ident [$($args:tt)*] $(#[$title:meta])* title, $(#[$author:meta])* author_name, $(#[$content:meta])* content) => {
        #[model(primary_key = none $($args)*)]
        struct $name {
            $(#[$title])*
            title: Option<String>,
            $(#[$author])*
            author_name: Option<String>,
            $(#[$content])*
            content: Option<String>,
        }
    };
}

// `Topic.validates_presence_of :title`.
topic!(TitlePresence [] #[validate(presence)] title, author_name, content);
// `Topic.validates :title, strict: true, presence: true`.
topic!(TitleStrict [] #[validate(presence, strict)] title, author_name, content);

/// `topic.valid?` with a strict rule, as a write runs it: `Error` tells a strict failure from others.
fn strict<M: Model>(topic: &Build<M>) -> loco_orm::Result<()> {
    topic.validate().map_err(ValidationErrors::into_error)
}

#[tokio::test]
async fn am__validations__test_single_field_validation() {
    let _cx = Cx::active_model().await;
    let r = Reply::new().set(Reply::title, "There's no content!");
    invalid("L24", &r.validate());
    check("L25", &(notes() == ["after_validation_performed"]));
    let r = r.set(Reply::content, "Messa content!");
    valid("L28", &r.validate());
    check("L29", &(notes() == ["after_validation_performed"]));
}

#[tokio::test]
async fn am__validations__test_single_attr_validation_and_error_msg() {
    let _cx = Cx::active_model().await;
    let r = Reply::new()
        .set(Reply::title, "There's no content!")
        .validate();
    invalid("L35", &r);
    check("L36", &!on(&r, "content").is_empty());
    check("L37", &on(&r, "content"));
    check("L38", &count(&r));
}

#[tokio::test]
async fn am__validations__test_double_attr_validation_and_error_msg() {
    let _cx = Cx::active_model().await;
    let r = Reply::new().validate();
    invalid("L43", &r);
    check("L45", &!on(&r, "title").is_empty());
    check("L46", &on(&r, "title"));
    check("L48", &!on(&r, "content").is_empty());
    check("L49", &on(&r, "content"));
    check("L51", &count(&r));
}

#[tokio::test]
async fn am__validations__test_multiple_errors_per_attr_iteration_with_full_error_composition() {
    let _cx = Cx::active_model().await;
    let r = Reply::new()
        .set(Reply::title, "")
        .set(Reply::content, "")
        .validate();
    check_errors("L62", &r);
    let errors = r.as_ref().unwrap_err().full_messages();
    check("L62", &errors[0]);
    check("L63", &errors[1]);
    check("L64", &count(&r));
}

#[tokio::test]
async fn am__validations__test_errors_on_nested_attributes_expands_name() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add_base("replies.name", "can't be blank");
    check("L70", &errors.full_messages());
}

#[tokio::test]
async fn am__validations__test_errors_on_base() {
    let _cx = Cx::active_model().await;
    let r = Reply::new().set(Reply::content, "Mismatch").validate();
    check_errors("L81", &r);
    let mut errors = r.unwrap_err();
    errors.add_base("base", "Reply is not dignifying");
    check("L81", &errors.base().to_vec());
    // `assert_includes` records the list.
    check("L83", &errors.full_messages());
    check("L84", &errors.full_messages());
    check("L85", &errors.iter().count());
}

#[tokio::test]
async fn am__validations__test_errors_on_base_with_symbol_message() {
    let _cx = Cx::active_model().await;
    let r = Reply::new().set(Reply::content, "Mismatch").validate();
    check_errors("L96", &r);
    let mut errors = r.unwrap_err();
    errors.add_kind_named("base", ErrorKind::Invalid);
    check("L96", &errors.base().to_vec());
    // `assert_includes` records the list.
    check("L98", &errors.full_messages());
    check("L99", &errors.full_messages());
    check("L101", &errors.iter().count());
}

#[tokio::test]
async fn am__validations__test_errors_empty_after_errors_on_check() {
    let _cx = Cx::active_model().await;
    // Rails' `t.errors` before any `valid?`.
    let errors = ValidationErrors::new();
    check("L106", &errors.on(TitlePresence::title).to_vec());
    check("L107", &messages_of(&errors));
}

fn gotcha<M: Model>(record: &Validator<M>, attribute: &'static str, _value: Option<&String>) {
    record.add_message(attribute, "gotcha");
    note("hit");
}

// `Topic.validates_each(:title, :content, [:title, :content])`: a list may be nested in Ruby, and names
// each attribute twice here. Rails runs the block for one list after the other.
topic!(Each [
    , validate = each_of, validate = each_of
] title, author_name, content);

fn each_of(record: &Validator<Each>) {
    record.validates_each(Each::title, &gotcha);
    record.validates_each(Each::content, &gotcha);
}

#[tokio::test]
async fn am__validations__test_validates_each() {
    let _cx = Cx::active_model().await;
    let t = Each::new()
        .set(Each::title, "valid")
        .set(Each::content, "whatever")
        .validate();
    invalid("L117", &t);
    check("L118", &notes().len());
    check("L119", &on(&t, "title"));
    check("L120", &on(&t, "content"));
}

// `Topic.validate { |topic| topic.errors.add("title", "will never be valid") }`: the block's `self` and its
// parameter are the same record.
topic!(Never [
    , validate(with = |topic: &Validator<Never>| topic.error(Never::title, "will never be valid"))
] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validate_block() {
    let _cx = Cx::active_model().await;
    let t = Never::new()
        .set(Never::title, "Title")
        .set(Never::content, "whatever")
        .validate();
    invalid("L141", &t);
    check("L142", &!on(&t, "title").is_empty());
    check("L143", &on(&t, "title"));
}

#[tokio::test]
async fn am__validations__test_validate_block_with_params() {
    let _cx = Cx::active_model().await;
    let t = Never::new()
        .set(Never::title, "Title")
        .set(Never::content, "whatever")
        .validate();
    invalid("L149", &t);
    check("L150", &!on(&t, "title").is_empty());
    check("L151", &on(&t, "title"));
}

#[model(callbacks)]
struct Sequence {
    id: Id<Sequence>,
    title: Option<String>,
}

// `validate :a, if: true`, `validate :b, prepend: true`, `validate :c, unless: true`: a condition is an
// `if` in the callback.
impl Callbacks for Sequence {
    fn callbacks(chain: &mut Chain<Self>) {
        let c_unless = true;
        chain
            .validate(|_, _| note("a"))
            .prepend(|chain| {
                chain.validate(|_, _| note("b"));
            })
            .validate(move |_, _| {
                if !c_unless {
                    note("c");
                }
            });
    }
}

#[tokio::test]
async fn am__validations__test_callback_options_to_validate() {
    let _cx = Cx::active_model().await;
    let t = Sequence::new().validate();
    // `assert_nothing_raised`: the three are declared on the class, and it validates.
    check_holds("L200", t.is_ok());
    valid("L208", &t);
    let calls: Vec<Sym> = notes().into_iter().map(Sym::new).collect();
    check("L209", &calls);
}

// `Topic.validates_presence_of %w(title content)`.
topic!(TitleAndContent [] #[validate(presence)] title, author_name, #[validate(presence)] content);

/// The JSON text of a hash, in its order.
fn json_object<'a>(pairs: impl Iterator<Item = (&'a str, Vec<&'a str>)>) -> String {
    let pairs: Vec<String> = pairs
        .map(|(name, messages)| format!("{name:?}:{}", serde_json::to_string(&messages).unwrap()))
        .collect();
    format!("{{{}}}", pairs.join(","))
}

#[tokio::test]
async fn am__validations__test_errors_to_json() {
    let _cx = Cx::active_model().await;
    let t = TitleAndContent::new().validate();
    invalid("L215", &t);
    let errors = t.unwrap_err();
    // `errors.to_json`: every attribute with its messages.
    let listed = errors.attribute_names().into_iter().map(|name| {
        let messages = errors.iter().filter(|(on, _)| *on == name);
        (name, messages.map(|(_, message)| message).collect())
    });
    check("L220", &json_object(listed));
}

// `validates_presence_of :title`, then `validates_length_of :title, minimum: 2`.
topic!(Ordered [] #[validate(presence)] #[validate(length(minimum = 2))] title, author_name, content);

// The same class with what the test adds to it afterwards. A field's rules run in the order of the
// fields, so what Rails runs after another attribute's rule is a rule of the model.
topic!(Reopened [
    , validate(with = |t: &Validator<Reopened>| {
        t.presence(Reopened::title);
        t.presence(Reopened::author_name);
    }),
    validate(with = |t: &Validator<Reopened>| t.add_message("author_email_address", "will never be valid")),
    validate(with = |t: &Validator<Reopened>| {
        t.length(Reopened::title, 2..);
        t.length(Reopened::content, 2..);
    })
] #[validate(presence)] #[validate(length(minimum = 2))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validation_order() {
    let _cx = Cx::active_model().await;
    let t = Ordered::new().set(Ordered::title, "").validate();
    invalid("L228", &t);
    check("L229", &on(&t, "title").first());

    let t = Reopened::new().set(Reopened::title, "").validate();
    invalid("L235", &t);
    let errors = t.as_ref().unwrap_err();
    let names = errors.attribute_names();
    check("L237", &Sym::new(names[0]));
    check("L238", &on(&t, names[0])[0]);
    check("L239", &on(&t, names[0])[1]);
    check("L240", &Sym::new(names[1]));
    check("L241", &on(&t, names[1])[0]);
    check("L242", &Sym::new(names[2]));
    check("L243", &on(&t, names[2])[0]);
    check("L244", &Sym::new(names[3]));
    check("L245", &on(&t, names[3])[0]);
}

// `validates_presence_of :title, if: Proc.new { |x| x.author_name = "bad"; true }, on: :update`.
topic!(IfAndOn [] #[validate(presence, on = update, when = |_| { note("bad"); true })] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validation_with_if_and_on() {
    let _cx = Cx::active_model().await;
    let t = IfAndOn::new().set(IfAndOn::title, "");
    valid("L254", &t.validate());
    // `x.author_name = "bad"` inside the condition: a condition here only reads the record, so it notes it.
    check("L255", &notes().first());
    invalid(
        "L258",
        &t.context(loco_orm::validate::Context::Update).validate(),
    );
    check("L259", &(notes() == ["bad"]));
}

#[tokio::test]
async fn am__validations__test_invalid_should_be_the_opposite_of_valid() {
    let _cx = Cx::active_model().await;
    let t = TitlePresence::new();
    let checked = t.validate();
    invalid("L266", &checked);
    check("L267", &!on(&checked, "title").is_empty());
    let checked = t
        .set(TitlePresence::title, "Things are going to change")
        .validate();
    // `assert_not_predicate t, :invalid?` records `true`.
    valid("L270", &checked);
}

topic!(MessageProc [] #[validate(presence(message = || "no blanks here".to_uppercase()))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validation_with_message_as_proc() {
    let _cx = Cx::active_model().await;
    let t = MessageProc::new().validate();
    invalid("L277", &t);
    check("L278", &on(&t, "title"));
}

/// `validators.map(&:kind)`.
fn kinds<'a>(validators: impl IntoIterator<Item = &'a RuleInfo>) -> Vec<Sym> {
    validators.into_iter().map(|v| Sym::new(v.rule)).collect()
}

#[tokio::test]
async fn am__validations__test_list_of_validators_for_model() {
    let _cx = Cx::active_model().await;
    check("L285", &Ordered::validators().len());
    check("L286", &kinds(Ordered::validators()));
}

topic!(PresenceAndLength [] #[validate(presence)] #[validate(length(minimum = 2))] title, author_name, #[validate(presence)] content);

#[tokio::test]
async fn am__validations__test_list_of_validators_on_an_attribute() {
    let _cx = Cx::active_model().await;
    let title = PresenceAndLength::validators_on(PresenceAndLength::title);
    check("L293", &title.len());
    check("L294", &kinds(title));
    let content = PresenceAndLength::validators_on(PresenceAndLength::content);
    check("L295", &content.len());
    check("L296", &kinds(content));
}

// `Topic.validates_length_of :title, minimum: 10`.
topic!(MinimumTen [] #[validate(length(minimum = 10))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_accessing_instance_of_validator_on_an_attribute() {
    let _cx = Cx::active_model().await;
    let validators = MinimumTen::validators_on(MinimumTen::title);
    let minimum: Option<i64> = validators[0].option("minimum").map(|n| n.parse().unwrap());
    check("L301", &minimum);
}

topic!(MultipleAttributes [] #[validate(length(minimum = 10))] title, #[validate(presence)] #[validate(format = "a")] author_name, content);

/// The Rails class of a rule: `length` is `ActiveModel::Validations::LengthValidator`.
struct Class(&'static str);
impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        let name = self.0[..1].to_uppercase() + &self.0[1..];
        serde_json::json!({ "__class": format!("ActiveModel::Validations::{name}Validator") })
    }
}

#[tokio::test]
async fn am__validations__test_list_of_validators_on_multiple_attributes() {
    let _cx = Cx::active_model().await;
    let mut validators = MultipleAttributes::validators_on(MultipleAttributes::title);
    validators.extend(MultipleAttributes::validators_on(
        MultipleAttributes::author_name,
    ));
    let mut classes: Vec<Class> = validators.iter().map(|v| Class(v.rule)).collect();
    classes.sort_by_key(|class| class.0);
    check("L310", &classes);
}

#[tokio::test]
async fn am__validations__test_list_of_validators_will_be_empty_when_empty() {
    let _cx = Cx::active_model().await;
    check(
        "L319",
        &kinds(MinimumTen::validators_on(MinimumTen::author_name)),
    );
}

topic!(InstanceLevel [] #[validate(presence)] title, #[validate(presence)] author_name, #[validate(length(minimum = 10))] content);

#[tokio::test]
async fn am__validations__test_validations_on_the_instance_level() {
    let _cx = Cx::active_model().await;
    let topic = InstanceLevel::new();
    let t = topic.validate();
    invalid("L327", &t);
    check("L328", &count(&t));
    let topic = topic
        .set(InstanceLevel::title, "Some Title")
        .set(InstanceLevel::author_name, "Some Author")
        .set(
            InstanceLevel::content,
            "Some Content Whose Length is more than 10.",
        );
    valid("L333", &topic.validate());
}

// `Topic.validate do validates_presence_of :title, :author_name; validates_length_of :content, minimum: 10 end`.
topic!(InBlock [
    , validate(with = |topic: &Validator<InBlock>| {
        topic.presence(InBlock::title);
        topic.presence(InBlock::author_name);
        topic.length(InBlock::content, 10..);
    })
] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validate() {
    let _cx = Cx::active_model().await;
    let topic = InBlock::new();
    // Rails' `topic.errors` before `validate`.
    check("L343", &messages_of(&ValidationErrors::new()));
    let t = topic.validate();
    check_errors("L346", &t);
    check("L346", &messages_of(&t.unwrap_err()));
}

#[tokio::test]
async fn am__validations__test_validate_with_bang() {
    let _cx = Cx::active_model().await;
    let topic = TitlePresence::new();
    let t = topic.validate();
    check_errors("L352", &t);
    check_err("L352", &t.map_err(ValidationErrors::into_error));
}

// `Topic.validates :title, presence: true, on: :context`.
topic!(OnContext [] #[validate(presence, on = context)] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validate_with_bang_and_context() {
    let _cx = Cx::active_model().await;
    let topic = OnContext::new().context(OnContextContext::Context);
    let t = topic.validate();
    check_errors("L360", &t);
    check_err("L360", &t.map_err(ValidationErrors::into_error));
    let t = OnContext::new()
        .set(OnContext::title, "Valid title")
        .context(OnContextContext::Context);
    valid("L365", &t.validate());
}

#[tokio::test]
async fn am__validations__test_strict_validation_in_validates() {
    let _cx = Cx::active_model().await;
    let raised = strict(&TitleStrict::new());
    check_err("L370", &raised);
}

// `Topic.validates :title, presence: { strict: true }`.
topic!(PresenceStrict [] #[validate(presence(strict))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_strict_validation_particular_validator() {
    let _cx = Cx::active_model().await;
    let raised = strict(&PresenceStrict::new());
    check_err("L382", &raised);
}

#[tokio::test]
async fn am__validations__test_strict_validation_in_custom_validator_helper() {
    let _cx = Cx::active_model().await;
    let raised = strict(&TitleStrict::new());
    check_err("L389", &raised);
}

#[tokio::test]
async fn am__validations__test_validates_with_bang() {
    let _cx = Cx::active_model().await;
    let raised = strict(&TitleStrict::new());
    check_err("L403", &raised);
}

/// `class CustomStrictValidationException < StandardError; end`.
#[derive(Debug)]
struct CustomStrictValidationException(String);
impl std::fmt::Display for CustomStrictValidationException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CustomStrictValidationException {}

// `Topic.validates_presence_of :title, strict: CustomStrictValidationException`.
topic!(CustomStrict [] #[validate(presence, strict = CustomStrictValidationException)] title, author_name, content);

#[tokio::test]
async fn am__validations__test_strict_validation_custom_exception() {
    let _cx = Cx::active_model().await;
    let raised = strict(&CustomStrict::new());
    check_err("L396", &raised);
    let Err(Error::StrictCustom { error, .. }) = raised else {
        panic!("not the exception of the rule");
    };
    error
        .downcast_ref::<CustomStrictValidationException>()
        .expect("the exception of the rule");
}

#[tokio::test]
async fn am__validations__test_strict_validation_not_fails() {
    let _cx = Cx::active_model().await;
    let topic = TitleStrict::new().set(TitleStrict::title, "hello");
    valid("L377", &topic.validate());
}

// `Topic.validates :title, presence: false`.
topic!(PresenceFalse [] #[validate(presence = false)] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validates_with_false_hash_value() {
    let _cx = Cx::active_model().await;
    valid("L410", &PresenceFalse::new().validate());
}

#[tokio::test]
async fn am__validations__test_strict_validation_error_message() {
    let _cx = Cx::active_model().await;
    let raised = strict(&TitleStrict::new());
    check_err("L416", &raised);
    check("L419", &raised.unwrap_err().to_string());
}

#[tokio::test]
async fn am__validations__test_dup_validity_is_independent() {
    let _cx = Cx::active_model().await;
    let topic = TitlePresence::new().set(TitlePresence::title, "Literature");
    topic.validate().unwrap();
    let duped = topic.clone().set(TitlePresence::title, None);
    let after = duped.validate();
    check_errors("L435", &after);
    check("L435", &after.is_err());
    let topic = topic.set(TitlePresence::title, None);
    let duped = duped.set(TitlePresence::title, "Mathematics");
    invalid("L439", &topic.validate());
    valid("L440", &duped.validate());
}

fn failed(author_name: Option<String>) -> String {
    let author_name = author_name.unwrap_or_default();
    format!("You have failed me for the last time, {author_name}.")
}

topic!(RecordProc [] #[validate(presence(message = |record: &Draft<RecordProc>| failed(record.get(RecordProc::author_name))))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validation_with_message_as_proc_that_takes_a_record_as_a_parameter()
{
    let _cx = Cx::active_model().await;
    let t = RecordProc::new()
        .set(RecordProc::author_name, "Admiral")
        .validate();
    invalid("L447", &t);
    check("L448", &on(&t, "title"));
}

topic!(RecordAndDataProc [] #[validate(presence(message = |record, data: &MessageData| {
    format!("{} is missing. {}", data.attribute, failed(record.get(RecordAndDataProc::author_name)))
}))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validation_with_message_as_proc_that_takes_record_and_data_as_a_parameters(
) {
    let _cx = Cx::active_model().await;
    let t = RecordAndDataProc::new()
        .set(RecordAndDataProc::author_name, "Admiral")
        .validate();
    invalid("L455", &t);
    check("L456", &on(&t, "title"));
}

#[tokio::test]
async fn am__validations__test_frozen_models_can_be_validated() {
    let _cx = Cx::active_model().await;
    // `person.frozen?` (L462): a binding that is not `mut`.
    let person = TitlePresence::new();
    let t = person.validate();
    check_errors("L463", &t);
    check("L463", &t.is_ok());
}

// `Topic.validates :title, presence: true, except_on: :custom_context`.
topic!(ExceptOn [] #[validate(presence, except_on = custom_context)] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validate_with_except_on() {
    let _cx = Cx::active_model().await;
    let topic = ExceptOn::new();
    let t = topic.validate();
    check_errors("L472", &t);
    check("L472", &on(&t, "title"));
    valid(
        "L474",
        &topic.context(ExceptOnContext::CustomContext).validate(),
    );
}

// `Topic.validates :title, presence: { except_on: :custom_context }, length: { maximum: 10 }`.
topic!(SomeExcept [] #[validate(presence(except_on = custom_context), length(maximum = 10))] title, author_name, content);

#[tokio::test]
async fn am__validations__test_validations_some_with_except() {
    let _cx = Cx::active_model().await;
    let topic = SomeExcept::new();
    let t = topic.validate();
    check_errors("L480", &t);
    check_err("L480", &t.map_err(ValidationErrors::into_error));
    let topic = SomeExcept::new()
        .set(SomeExcept::title, "A".repeat(11))
        .context(SomeExceptContext::CustomContext);
    let t = topic.validate();
    check_errors("L484", &t);
    check_err("L484", &t.map_err(ValidationErrors::into_error));
    valid(
        "L488",
        &SomeExcept::new()
            .context(SomeExceptContext::CustomContext)
            .validate(),
    );
}
