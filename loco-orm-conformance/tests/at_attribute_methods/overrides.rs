//! `attribute_methods_test.rb`, the rows about methods a model or its parent defines over an attribute (D5102).
//!
//! `Class.new(klass)` with a method in the parent is a trait with a default method: every model that implements it
//! has the method, and the method reads the column through the trait. `super` is the field. An override is a
//! method of the model; the column stays readable beside it.
#![allow(non_upper_case_globals)]
use loco_orm::write::tracked;
use loco_orm::Build;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Computer;
use loco_orm_conformance::schema::d::Developer;

const FIXTURES: &[&str] = &["topics", "developers", "companies", "computers"];

/// Rails defines the attribute methods of a class when it is first used, and its helper asserts there are none yet.
const COMPILED: &str =
    "a model's attributes are compiled: there is no set of methods defined on first use";

/// `alias_attribute :subject, :title` over `topics`.
#[model(
    table_name = "topics",
    alias_attribute(subject = "title", parents_subject = "title")
)]
pub struct OverTopic {
    pub id: Id<OverTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

/// `def topic.title() "b" end`. A model has one name for the column and a method of a trait of yours can carry it too.
trait HiddenTitle {
    fn title(&self) -> &'static str {
        "b"
    }
}

impl HiddenTitle for HiddenTopic {}

/// A class of its own over `topics`, whose `title` method hides the column.
#[model(table_name = "topics")]
pub struct HiddenTopic {
    pub id: Id<HiddenTopic>,
    pub title: Option<String>,
}

#[tokio::test]
async fn attribute_methods__test_read_overridden_attribute() {
    let _cx = Cx::new(&[]).await;
    let topic = HiddenTopic {
        id: Id::new(1),
        title: Some("a".to_owned()),
    };
    // The method answers "b"; `topic[:title]` is the column.
    let attribute = tracked::read_attribute(&topic, "title");
    if topic.title() == "a" {
        panic!("the method of the model is not the one called");
    }
    let text = match attribute {
        Some(loco_orm::types::Bind::Text(text)) => Some(text),
        other => panic!("not a text: {other:?}"),
    };
    check("L548", &text);
}

/// `def name; "dev:#{read_attribute(:name)}"; end` in the parent class.
trait DevName {
    fn stored_name(&self) -> &str;
    fn name(&self) -> String {
        format!("dev:{}", self.stored_name())
    }
}

impl DevName for Developer {
    fn stored_name(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }
}

/// `2.times { klass = Class.new(klass) }`: the method goes down through any number of levels.
trait SubDev: DevName {}
trait SubSubDev: SubDev {}
impl SubDev for Developer {}
impl SubSubDev for Developer {}

fn name_of(dev: &impl SubSubDev) -> String {
    dev.name()
}

#[tokio::test]
async fn attribute_methods__test_method_overrides_in_multi_level_subclasses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = Developer::new()
        .set(Developer::name, "arthurnn")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1089", &name_of(&dev.reload().on(&tx).await.unwrap()));
}

#[tokio::test]
async fn attribute_methods__test_global_methods_are_overwritten_when_subclassing() {
    let _cx = Cx::new(&[]).await;
    for line in ["L1111", "L1112"] {
        unchecked(
            line,
            &["refute"],
            "`instance_method_already_implemented?` asks the class which methods it generated",
        );
    }
    // `Kernel#system` does not hide the column of a new `computers` record.
    let computer = Computer::new();
    check("L1114", &computer.attribute(Computer::system));
}

/// `def title; "omg"; end` and `def title=(val); self.author_name = val; end` in the parent class.
trait CustomTitle {
    fn title(&self) -> &'static str {
        "omg"
    }
    fn set_title(&mut self, value: &str);
}

impl CustomTitle for OverTopic {
    fn set_title(&mut self, value: &str) {
        self.author_name = Some(value.to_owned());
    }
}

#[tokio::test]
async fn attribute_methods__test_inherited_custom_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked("L1647", &["assert_empty"], COMPILED);
    let mut topic = OverTopic::find(1).on(&tx).await.unwrap();
    check("L1271", &topic.title());
    topic.set_title("lol");
    check("L1274", &topic.author_name);
}

/// The same with a name Ruby has a method of: `def system; "omg"; end` and `def system=(val); self.developer = val; end`.
trait CustomSystem {
    fn system(&self) -> &'static str {
        "omg"
    }
    fn set_system(&mut self, value: i32);
}

impl CustomSystem for Computer {
    fn set_system(&mut self, value: i32) {
        self.developer = value;
    }
}

#[tokio::test]
async fn attribute_methods__test_inherited_custom_accessors_with_reserved_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut computer = Computer::find(1).on(&tx).await.unwrap();
    check("L1289", &computer.system());
    // Rails assigns the column itself here, not through the accessor.
    computer.developer = 99;
    check("L1292", &computer.developer);
}

/// `def title; super + "!"; end` and `def title?; !super; end`.
#[model(table_name = "topics")]
pub struct LoudTopic {
    pub id: Id<LoudTopic>,
    pub title: Option<String>,
}

trait Loud {
    fn title(&self) -> Option<String>;
    fn has_no_title(&self) -> bool;
}

impl Loud for LoudTopic {
    fn title(&self) -> Option<String> {
        self.title.as_ref().map(|title| format!("{title}!"))
    }
    fn has_no_title(&self) -> bool {
        !self.predicate(Self::title)
    }
}

/// `topics(:first)`, which is the topic 1, through the class with the overrides.
async fn loud_topic(tx: &Transaction<'_>) -> LoudTopic {
    unchecked("L1647", &["assert_empty"], COMPILED);
    LoudTopic::find(1).on(tx).await.unwrap()
}

#[tokio::test]
async fn attribute_methods__test_on_the_fly_super_invokable_generated_attribute_methods_via_method_missing(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1303", &loud_topic(&tx).await.title());
}

#[tokio::test]
async fn attribute_methods__test_on_the_fly_super_invokable_generated_attribute_predicates_via_method_missing(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1314", &loud_topic(&tx).await.has_no_title());
}

/// `def subject; "Abstract Subject"; end` in an abstract parent.
trait AbstractSubject {
    fn subject(&self) -> Option<String> {
        Some("Abstract Subject".to_owned())
    }
}

/// The `subject` of the alias, which the model puts in the place of the parent's.
impl AbstractSubject for Build<OverTopic> {
    fn subject(&self) -> Option<String> {
        self.attribute(OverTopic::subject)
    }
}

/// `obj = klass.new; obj.title = "hey"`.
fn hey() -> Build<OverTopic> {
    OverTopic::new().set(OverTopic::title, "hey")
}

/// `obj.subject_was`: the value the alias had before the assignment.
fn subject_was(obj: &Build<OverTopic>) -> Option<String> {
    let (was, now) = obj.attribute_change(OverTopic::subject).unwrap();
    if now.is_none() {
        panic!("the alias does not see the change of its column");
    }
    was
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_override_methods_defined_in_parent_models() {
    let _cx = Cx::new(&[]).await;
    check("L1414", &hey().subject());
}

/// `def title_was; "overridden_title_was"; end`, in the class or in a module it includes.
trait OverriddenTitleWas {
    fn title_was(&self) -> &'static str {
        "overridden_title_was"
    }
}
impl OverriddenTitleWas for Build<OverTopic> {}

/// The alias reads the column, whatever `title_was` answers.
fn alias_ignores_title_was(subject: &str, was: &str) {
    let obj = hey();
    check(subject, &obj.attribute(OverTopic::subject));
    if subject_was(&obj).as_deref() == Some(obj.title_was()) {
        panic!("the alias calls the overridden method");
    }
    check(was, &subject_was(&obj));
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_with_an_overridden_original_method_does_not_use_the_overridden_original_method(
) {
    let _cx = Cx::new(&[]).await;
    alias_ignores_title_was("L1438", "L1439");
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_with_an_overridden_original_method_from_a_module_does_not_use_the_overridden_original_method(
) {
    let _cx = Cx::new(&[]).await;
    alias_ignores_title_was("L1457", "L1458");
}

/// `def subject_was; "overridden_subject_was"; end` beside the overridden `title_was`.
trait OverriddenSubjectWas: OverriddenTitleWas {
    fn subject_was(&self) -> &'static str {
        "overridden_subject_was"
    }
}
impl OverriddenSubjectWas for Build<OverTopic> {}

/// `Class.new(ClassWithDeprecatedAliasAttributeBehaviorResolved)`.
trait ChildOfResolved: OverriddenSubjectWas {}
impl ChildOfResolved for Build<OverTopic> {}

fn child_subject_was(obj: &impl ChildOfResolved) -> &'static str {
    obj.subject_was()
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_with_an_overridden_original_method_along_with_an_overridden_alias_method_uses_the_overridden_alias_method(
) {
    let _cx = Cx::new(&[]).await;
    let obj = hey();
    check("L1477", &obj.attribute(OverTopic::subject));
    check("L1478", &obj.subject_was());
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_with_an_overridden_original_method_along_with_an_overridden_alias_method_in_a_parent_class_uses_the_overridden_alias_method(
) {
    let _cx = Cx::new(&[]).await;
    let obj = hey();
    check("L1486", &obj.attribute(OverTopic::subject));
    check("L1487", &child_subject_was(&obj));
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_with_the_same_alias_as_parent_doesn_t_issue_a_deprecation(
) {
    let _cx = Cx::new(&[]).await;
    unchecked(
        "L1505",
        &["assert"],
        "an alias is declared once, on the model: no declaration is there to warn about",
    );
    let obj = OverTopic::new().set(OverTopic::title, "hey");
    check("L1509", &obj.attribute(OverTopic::parents_subject));
}
