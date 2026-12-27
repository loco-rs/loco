//! `type/adapter_specific_registry_test.rb` (unit XE, D2400): `AdapterSpecificRegistry` is
//! `types::registry::TypeRegistry`. The registered "type" is a JSON value standing for what the Ruby
//! class builds (`String` is `""`, `Array` is `[]`, `Hash` is `{}`); a decoration is `{"decoration": inner}`.
//! A compared Struct or `TYPE` double is recorded by its state (D3694); `rails_object` writes the value the lookup
//! observed in that shape.
use loco_orm::types::registry::{Options, TypeRegistry};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

fn registry() -> TypeRegistry<Value> {
    TypeRegistry::new()
}

fn s() -> impl Fn(&[String]) -> Value + Send + Sync + 'static {
    |_| json!("")
}
fn a() -> impl Fn(&[String]) -> Value + Send + Sync + 'static {
    |_| json!([])
}

fn message(e: &loco_orm::Error) -> String {
    match e {
        loco_orm::Error::Configuration(m) => m.clone(),
        other => other.to_string(),
    }
}

#[tokio::test]
async fn type__adapter_specific_registry__test_a_class_can_be_registered_for_a_symbol() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), s());
    r.register("bar", Options::default(), a());
    check("L12", &r.lookup("foo", &[], None).unwrap());
    check("L13", &r.lookup("bar", &[], None).unwrap());
}

fn block(name: &'static str) -> impl Fn(&[String]) -> Value + Send + Sync + 'static {
    move |args| {
        let mut out = vec![json!({ "__sym": name })];
        out.extend(
            args.iter()
                .map(|a| a.parse::<i64>().map_or_else(|_| json!(a), |n| json!(n))),
        );
        out.push(json!(format!("block for {name}")));
        Value::Array(out)
    }
}

#[tokio::test]
async fn type__adapter_specific_registry__test_a_block_can_be_registered() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), block("foo"));
    r.register("bar", Options::default(), block("bar"));
    check("L25", &r.lookup("foo", &["1".into()], None).unwrap());
    check("L26", &r.lookup("foo", &["2".into()], None).unwrap());
    check(
        "L27",
        &r.lookup("bar", &["1".into(), "2".into(), "3".into()], None)
            .unwrap(),
    );
}

#[tokio::test]
async fn type__adapter_specific_registry__test_filtering_by_adapter() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default().adapter("sqlite3"), s());
    r.register("foo", Options::default().adapter("postgresql"), a());
    check("L35", &r.lookup("foo", &[], Some("sqlite3")).unwrap());
    check("L36", &r.lookup("foo", &[], Some("postgresql")).unwrap());
}

#[tokio::test]
async fn type__adapter_specific_registry__test_an_error_is_raised_if_both_a_generic_and_adapter_specific_type_match(
) {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), s());
    r.register("foo", Options::default().adapter("postgresql"), a());
    // L44: Rails raises `TypeConflictError`, which `oracle/mappings.toml` does not map; the error is checked here.
    check_held(
        "L44",
        &["assert_raises"],
        r.lookup("foo", &[], Some("postgresql")).is_err(),
    );
    check("L47", &r.lookup("foo", &[], Some("sqlite3")).unwrap());
}

#[tokio::test]
async fn type__adapter_specific_registry__test_a_generic_type_can_explicitly_override_an_adapter_specific_type(
) {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default().force_override(), s());
    r.register("foo", Options::default().adapter("postgresql"), a());
    check("L55", &r.lookup("foo", &[], Some("postgresql")).unwrap());
    check("L56", &r.lookup("foo", &[], Some("sqlite3")).unwrap());
}

#[tokio::test]
async fn type__adapter_specific_registry__test_a_generic_type_can_explicitly_allow_an_adapter_type_to_be_used_instead(
) {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default().no_override(), s());
    r.register("foo", Options::default().adapter("postgresql"), a());
    check("L64", &r.lookup("foo", &[], Some("postgresql")).unwrap());
    check("L65", &r.lookup("foo", &[], Some("sqlite3")).unwrap());
}

#[tokio::test]
async fn type__adapter_specific_registry__test_a_reasonable_error_is_given_when_no_type_is_found() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    let out = r.lookup("foo", &[], None);
    check_err("L71", &out);
    check("L75", &out.as_ref().err().map(message));
}

/// What the recorder writes for the `TYPE` double (D3694): its `@args`, the way Ruby holds them (`:sym` for a bare
/// argument, `{keyword: :sym}` / `{keyword: true}` for a keyword one); and a `Struct.new(:value)` decoration
/// (`anonymous#1`) around it.
#[allow(
    clippy::match_same_arms,
    reason = "the arms stay apart to mirror the Rails case table; test code"
)]
fn rails_object(observed: &Value) -> Value {
    if let Some(inner) = observed.get("decoration") {
        return json!({ "__struct": "anonymous#1", "members": { "value": rails_object(inner) } });
    }
    let args: Vec<&str> = observed[0]["args"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let ivar = match args.as_slice() {
        [] => Value::Null,
        [one] => match one.split_once('=') {
            Some((key, "true")) => json!({ format!(":{key}"): true }),
            Some((key, word)) => json!({ format!(":{key}"): { "__sym": word } }),
            None => json!({ "__sym": one }),
        },
        _ => Value::Null,
    };
    json!({
        "__object": "ActiveRecord::AdapterSpecificRegistryTest::TYPE",
        "ivars": { "@args": ivar },
    })
}

fn make_type() -> impl Fn(&[String]) -> Value + Send + Sync + 'static {
    |args| Value::Array(vec![json!({ "args": args })])
}

#[tokio::test]
async fn type__adapter_specific_registry__test_construct_args_are_passed_to_the_type() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), make_type());
    check("L82", &rails_object(&r.lookup("foo", &[], None).unwrap()));
    check(
        "L83",
        &rails_object(&r.lookup("foo", &["ordered_arg".into()], None).unwrap()),
    );
    check(
        "L84",
        &rails_object(
            &r.lookup_kw("foo", &[], &[("keyword", "arg")], None)
                .unwrap(),
        ),
    );
    check(
        "L85",
        &rails_object(
            &r.lookup_kw("foo", &[], &[("keyword", "arg")], Some("postgresql"))
                .unwrap(),
        ),
    );
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites of the port pass the values by value; test code"
)]
fn decoration(inner: Value) -> Value {
    json!({ "decoration": inner })
}
#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites of the port pass the values by value; test code"
)]
fn other_decoration(inner: Value) -> Value {
    json!({ "other_decoration": inner })
}

/// The recorded form of a decoration: `Struct.new(:value)` instances, `anonymous#1` for the first the test
/// compares (`decoration`) and `anonymous#2` for the second (`other_decoration`), nested as they wrap (D3694).
fn recorded_decoration(observed: &Value) -> Value {
    for (key, label) in [("decoration", 1), ("other_decoration", 2)] {
        if let Some(inner) = observed.get(key) {
            return json!({
                "__struct": format!("anonymous#{label}"),
                "members": { "value": recorded_decoration(inner) },
            });
        }
    }
    observed.clone()
}

#[tokio::test]
async fn type__adapter_specific_registry__test_registering_a_modifier() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), s());
    r.register("bar", Options::default(), |_| json!({}));
    r.add_modifier(&[("array", "true")], Options::default(), decoration);
    check(
        "L95",
        &recorded_decoration(&r.lookup_kw("foo", &[], &[("array", "true")], None).unwrap()),
    );
    check(
        "L96",
        &recorded_decoration(&r.lookup_kw("bar", &[], &[("array", "true")], None).unwrap()),
    );
    check("L97", &r.lookup("foo", &[], None).unwrap());
}

#[tokio::test]
async fn type__adapter_specific_registry__test_registering_multiple_modifiers() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), s());
    r.add_modifier(&[("array", "true")], Options::default(), decoration);
    r.add_modifier(&[("range", "true")], Options::default(), other_decoration);
    check("L108", &r.lookup("foo", &[], None).unwrap());
    check(
        "L109",
        &recorded_decoration(&r.lookup_kw("foo", &[], &[("array", "true")], None).unwrap()),
    );
    check(
        "L110",
        &recorded_decoration(&r.lookup_kw("foo", &[], &[("range", "true")], None).unwrap()),
    );
    check(
        "L111",
        &recorded_decoration(
            &r.lookup_kw("foo", &[], &[("array", "true"), ("range", "true")], None)
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn type__adapter_specific_registry__test_registering_adapter_specific_modifiers() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), make_type());
    r.add_modifier(
        &[("array", "true")],
        Options::default().adapter("postgresql"),
        decoration,
    );
    check(
        "L123",
        &rails_object(
            &r.lookup_kw(
                "foo",
                &[],
                &[("array", "true"), ("keyword", "arg")],
                Some("postgresql"),
            )
            .unwrap(),
        ),
    );
    check(
        "L127",
        &rails_object(
            &r.lookup_kw("foo", &[], &[("array", "true")], Some("sqlite3"))
                .unwrap(),
        ),
    );
}
