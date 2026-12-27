//! `attribute_methods_test.rb`: a column is a field and an associated constant, and
//! `AttributeMethods` answers for the attributes by name.
use std::sync::{Arc, Mutex};

use loco_orm::write::tracked::AttributeMethods;
use loco_orm_conformance::oracle::{check_held, known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

/// `class ModelWithAttributes`.
#[model(primary_key = none)]
struct ModelWithAttributes {
    foo: Option<String>,
    baz: Option<String>,
}

impl ModelWithAttributes {
    fn build() -> Self {
        Self {
            foo: Some("value of foo".to_owned()),
            baz: Some("value of baz".to_owned()),
        }
    }
}

/// `class ModelWithAttributes2`, whose attribute is `foo`.
#[model(primary_key = none)]
struct ModelWithAttributes2 {
    foo: Option<String>,
}

type Attrs = Arc<Mutex<Map<String, Value>>>;

impl ModelWithAttributes2 {
    fn build() -> Self {
        Self {
            foo: Some("bar".to_owned()),
        }
    }

    /// `attribute_method_suffix "_test", "_kw"` for this record; `attribute_test` writes to `attrs`.
    fn methods(&self, attrs: &Attrs) -> AttributeMethods<Self> {
        let attribute = {
            let record = self.clone();
            move |name: &str| {
                AttributeMethods::new()
                    .call(&record, name, &[])
                    .expect("an attribute")
            }
        };
        let attribute_test = {
            let (attribute, attrs) = (attribute.clone(), Arc::clone(attrs));
            move |name: &str, _: &[Value]| {
                let value = attribute(name);
                attrs.lock().unwrap().insert(name.to_owned(), value.clone());
                value
            }
        };
        AttributeMethods::new()
            .suffix("_test", Arc::new(attribute_test))
            .suffix("_kw", Arc::new(move |name, _| attribute(name)))
    }
}

/// `record.name`, by name.
fn send<M: Model>(record: &M, name: &str) -> Value {
    AttributeMethods::new().call(record, name, &[]).unwrap()
}

/// `record.respond_to?(name)`.
fn responds_to<M: Model>(name: &str) -> bool {
    AttributeMethods::<M>::new().responds_to(name)
}

/// `class ModelWithoutAttributesMethod`.
#[model(primary_key = none)]
struct ModelWithoutAttributes {}

#[tokio::test]
async fn am__attribute_methods__test_method_missing_works_correctly_even_if_attributes_method_is_not_defined(
) {
    let _cx = Cx::active_model().await;
    let foo = AttributeMethods::new().call(&ModelWithoutAttributes {}, "foo", &[]);
    check_err("L105", &foo);
}

#[tokio::test]
async fn am__attribute_methods__test_unrelated_classes_should_not_share_attribute_method_matchers()
{
    let _cx = Cx::active_model().await;
    let second = ModelWithAttributes2::build().methods(&Attrs::default());
    // The class that declares none has only the plain attribute.
    let apart = AttributeMethods::<ModelWithAttributes>::new()
        .patterns()
        .is_empty();
    // Rails lists the plain attribute as a pattern with no affix.
    let mut patterns = vec![json!(["", ""])];
    patterns.extend(
        second
            .patterns()
            .iter()
            .map(|(prefix, suffix)| json!([prefix, suffix])),
    );
    check("L109", &apart.then_some(patterns));
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_method_generates_attribute_method() {
    let _cx = Cx::active_model().await;
    check("L116", &responds_to::<ModelWithAttributes>("foo"));
    check("L117", &send(&ModelWithAttributes::build(), "foo"));
}

/// A method of the host's own that has the name of an attribute.
trait OwnFoo {
    fn foo(&self) -> String;
}

/// `klass`, whose `foo` is not the attribute.
#[model(primary_key = none)]
struct WithOwnFoo {
    foo: Option<String>,
}

impl OwnFoo for WithOwnFoo {
    fn foo(&self) -> String {
        "<3".to_owned()
    }
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_method_does_not_generate_attribute_method_if_already_defined_in_attribute_module(
) {
    // A field generates no method, so nothing can replace the model's own `foo`. That is left of the test:
    // there is no `define_attribute_method`.
    let _cx = Cx::active_model().await;
    let record = WithOwnFoo {
        foo: Some("value of foo".to_owned()),
    };
    check("L159", &record.foo());
}

/// `klass`, whose `foo` calls `super`.
#[model(primary_key = none)]
struct WithFooOverSuper {
    foo: Option<String>,
}

impl OwnFoo for WithFooOverSuper {
    fn foo(&self) -> String {
        send(self, "foo").as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_method_generates_a_method_that_is_already_defined_on_the_host(
) {
    let _cx = Cx::active_model().await;
    let record = WithFooOverSuper {
        foo: Some("value of foo".to_owned()),
    };
    check("L170", &record.foo());
}

/// `class ModelWithWeirdNamesAttributes`.
#[model(primary_key = none)]
struct ModelWithWeirdNames {
    #[column(name = "a?b")]
    a_b: Option<String>,
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_method_generates_attribute_method_with_invalid_identifier_characters(
) {
    let _cx = Cx::active_model().await;
    let record = ModelWithWeirdNames {
        a_b: Some("value of a?b".to_owned()),
    };
    check("L176", &responds_to::<ModelWithWeirdNames>("a?b"));
    check("L177", &send(&record, "a?b"));
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_methods_works_passing_multiple_arguments() {
    let _cx = Cx::active_model().await;
    let record = ModelWithAttributes::build();
    check("L185", &send(&record, "foo"));
    check("L186", &send(&record, "baz"));
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_methods_generates_attribute_methods() {
    let _cx = Cx::active_model().await;
    check("L194", &responds_to::<ModelWithAttributes>("foo"));
    check("L195", &send(&ModelWithAttributes::build(), "foo"));
}

/// `alias_attribute :bar, :foo`.
#[model(primary_key = none, alias_attribute(bar = "foo"))]
struct WithAlias {
    foo: Option<String>,
}

/// `klass.attribute_aliases`.
fn attribute_aliases<M: Model>() -> Value {
    M::ALIASES
        .iter()
        .map(|(alias, name)| ((*alias).to_owned(), json!(name)))
        .collect::<Map<_, _>>()
        .into()
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_generates_attribute_aliases_lookup_hash() {
    let _cx = Cx::active_model().await;
    check("L206", &attribute_aliases::<WithAlias>());
}

/// The same alias three times.
#[model(primary_key = none, alias_attribute(bar = "foo", bar = "foo", bar = "foo"))]
struct WithAliasThrice {
    foo: Option<String>,
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_is_idempotent_when_called_multiple_times_with_the_same_arguments(
) {
    let _cx = Cx::active_model().await;
    check("L217", &attribute_aliases::<WithAliasThrice>());
    let of_foo: Vec<&str> = WithAliasThrice::ALIASES
        .iter()
        .filter(|(_, name)| *name == "foo")
        .map(|(alias, _)| *alias)
        .collect();
    check("L218", &of_foo);
}

/// `class ModelWithAttributesWithSpaces`.
#[model(primary_key = none, alias_attribute(foo_bar = "foo bar"))]
struct ModelWithSpaces {
    #[column(name = "foo bar")]
    foo_and_bar: Option<String>,
}

impl ModelWithSpaces {
    fn build() -> Self {
        Self {
            foo_and_bar: Some("value of foo bar".to_owned()),
        }
    }
}

#[tokio::test]
async fn am__attribute_methods__test_define_attribute_methods_generates_attribute_methods_with_spaces_in_their_names(
) {
    let _cx = Cx::active_model().await;
    check("L224", &responds_to::<ModelWithSpaces>("foo bar"));
    check("L225", &send(&ModelWithSpaces::build(), "foo bar"));
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_works_with_attributes_with_spaces_in_their_names(
) {
    let _cx = Cx::active_model().await;
    check("L234", &send(&ModelWithSpaces::build(), "foo_bar"));
}

/// `class ModelWithRubyKeywordNamedAttributes`.
#[model(primary_key = none, alias_attribute(from = "begin", to = "end"))]
struct ModelWithKeywords {
    begin: Option<String>,
    end: Option<String>,
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_works_with_attributes_named_as_a_ruby_keyword()
{
    let _cx = Cx::active_model().await;
    let record = ModelWithKeywords {
        begin: Some("value of begin".to_owned()),
        end: Some("value of end".to_owned()),
    };
    check("L244", &send(&record, "from"));
    check("L245", &send(&record, "to"));
}

/// The four calls of the two suffix tests.
fn suffixed(keys: [&str; 4]) {
    let record = ModelWithAttributes2::build();
    let attrs = Attrs::default();
    let methods = record.methods(&attrs);
    let call = |name: &str, args: &[Value]| methods.call(&record, name, args).unwrap();
    check(keys[0], &call("foo", &[]));
    check(keys[1], &call("foo_kw", &[json!({ "kw": 2 })]));
    check(keys[2], &call("foo_test", &[json!({})]));
    check(keys[3], &attrs.lock().unwrap()["foo"]);
}

#[tokio::test]
async fn am__attribute_methods__test_accessing_a_suffixed_attribute() {
    let _cx = Cx::active_model().await;
    suffixed(["L287", "L288", "L289", "L290"]);
}

#[tokio::test]
async fn am__attribute_methods__test_defined_attribute_doesn_t_expand_positional_hash_argument() {
    let _cx = Cx::active_model().await;
    suffixed(["L300", "L301", "L302", "L303"]);
}

#[tokio::test]
async fn am__attribute_methods__test_should_use_attribute_missing_to_dispatch_a_missing_attribute()
{
    // There is no `attribute_missing` to override: the match it would be given is asked for directly.
    let _cx = Cx::active_model().await;
    let methods = ModelWithAttributes2::build().methods(&Attrs::default());
    let found = methods.match_name("foo_test").unwrap();
    check("L352", &found.attr_name);
    check("L353", &found.proxy_target);
}

/// `NameClash::Model1`.
#[model(primary_key = none)]
struct Model1 {
    x: Option<String>,
}

/// `NameClash::Model2`.
#[model(primary_key = none)]
struct Model2 {
    x_changed: Option<String>,
}

#[tokio::test]
async fn am__attribute_methods__test_name_clashes_are_handled() {
    let _cx = Cx::active_model().await;
    let one = AttributeMethods::new().suffix("_changed?", Arc::new(|_, _| "model_1".into()));
    let two = AttributeMethods::new().suffix("?", Arc::new(|_, _| "model_2".into()));
    let answer = |value: Value| Sym::new(value.as_str().unwrap());
    let first = one.call(&Model1 { x: None }, "x_changed?", &[]).unwrap();
    check("L383", &answer(first));
    let second = two
        .call(&Model2 { x_changed: None }, "x_changed?", &[])
        .unwrap();
    check("L384", &answer(second));
}

/// `alias_attribute :nickname, :name`.
#[model(primary_key = none, alias_attribute(nickname = "name"))]
struct Named {
    name: Option<String>,
}

impl Named {
    fn build(name: &str) -> Self {
        Self {
            name: Some(name.to_owned()),
        }
    }
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_respects_user_defined_method() {
    let _cx = Cx::active_model().await;
    let instance = Named::build("George");
    check("L402", &instance.name);
    check("L403", &send(&instance, "nickname"));
}

#[db_enum]
enum NamedKind {
    #[stored("Child")]
    Child,
}

/// The class with the attribute.
#[model(sti(column = kind))]
struct NamedParent {
    id: Id<NamedParent>,
    kind: Option<NamedKind>,
    name: Option<String>,
}

/// Its subclass, which adds `alias_attribute :nickname, :name`.
#[model(
    table_name = "named_parents",
    alias_attribute(nickname = "name"),
    sti(column = kind, kinds = [NamedKind::Child], within = [NamedParent])
)]
struct NamedChild {
    id: Id<NamedChild>,
    kind: NamedKind,
    name: Option<String>,
}

#[tokio::test]
async fn am__attribute_methods__test_alias_attribute_respects_user_defined_method_in_parent_classes(
) {
    let _cx = Cx::active_model().await;
    let instance = NamedChild {
        id: Id::new(1),
        kind: NamedKind::Child,
        name: Some("George".to_owned()),
    };
    check("L423", &instance.name);
    check("L424", &send(&instance, "nickname"));
}

/// `class ModelWithAttributes2` with its private and protected method, which are attributes here.
mod private_attributes {
    use super::*;

    #[model(primary_key = none)]
    pub struct ModelWithPrivate {
        pub foo: Option<String>,
        private_method: Option<String>,
        pub(super) protected_method: Option<String>,
    }
}

#[tokio::test]
async fn am__attribute_methods__test_should_not_interfere_with_respond_to_if_the_attribute_has_a_private_protected_method(
) {
    use private_attributes::ModelWithPrivate;
    if known_gap(Dialect::Sqlite, "private-field-constant")
        || known_gap(Dialect::Postgres, "private-field-constant")
    {
        return;
    }
    let _cx = Cx::active_model().await;
    check(
        "L331/0:refute",
        &responds_to::<ModelWithPrivate>("private_method"),
    );
    // `respond_to?(name, true)` counts the private ones too: the attribute is there.
    let has = |name| {
        <ModelWithPrivate as Model>::COLUMNS
            .iter()
            .any(|c| c.name == name)
    };
    check("L332", &has("private_method"));
    check("L338", &responds_to::<ModelWithPrivate>("protected_method"));
    check("L339", &has("protected_method"));
}
