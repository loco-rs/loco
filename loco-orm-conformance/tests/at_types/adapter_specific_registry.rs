//! `type/adapter_specific_registry_test.rb` (unit XE, D2400): `AdapterSpecificRegistry` is
//! `types::registry::TypeRegistry`. The registered "type" is a JSON value standing for what the Ruby
//! class builds (`String` is `""`, `Array` is `[]`, `Hash` is `{}`); a decoration is `{"decoration": inner}`.
//! Rails records a compared Struct as opaque, so those assertions are skip-only against the trace and
//! are checked by comparing the values.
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

fn same(left: &Value, right: &Value) -> bool {
    left == right
}

fn message(e: &loco_orm::Error) -> String {
    match e {
        loco_orm::Error::Configuration(m) => m.clone(),
        other => other.to_string(),
    }
}

/// Rails records the compared structs as opaque: the port compares the values and the oracle checks that Rails
/// asserted equality too.
fn held(key: &str, ok: bool) {
    check_held(key, &["assert_equal"], ok);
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

fn typed(args: &[&str]) -> Value {
    json!({ "args": args })
}

fn make_type() -> impl Fn(&[String]) -> Value + Send + Sync + 'static {
    |args| Value::Array(vec![json!({ "args": args })])
}

#[tokio::test]
async fn type__adapter_specific_registry__test_construct_args_are_passed_to_the_type() {
    let _cx = Cx::new(&[]).await;
    let mut r = registry();
    r.register("foo", Options::default(), make_type());
    let none: Vec<String> = Vec::new();
    held("L82", same(
            &r.lookup("foo", &[], None).unwrap(),
            &json!([{ "args": none }]),
        ),
    );
    held("L83", same(
            &r.lookup("foo", &["ordered_arg".into()], None).unwrap(),
            &json!([typed(&["ordered_arg"])]),
        ),
    );
    held("L84", same(
            &r.lookup_kw("foo", &[], &[("keyword", "arg")], None)
                .unwrap(),
            &json!([typed(&["keyword=arg"])]),
        ),
    );
    held("L85", same(
            &r.lookup_kw("foo", &[], &[("keyword", "arg")], Some("postgresql"))
                .unwrap(),
            &json!([typed(&["keyword=arg"])]),
        ),
    );
}

fn decoration(inner: Value) -> Value {
    json!({ "decoration": inner })
}
fn other_decoration(inner: Value) -> Value {
    json!({ "other_decoration": inner })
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
        &same(
            &r.lookup_kw("foo", &[], &[("array", "true")], None).unwrap(),
            &decoration(json!("")),
        ),
    );
    check(
        "L96",
        &same(
            &r.lookup_kw("bar", &[], &[("array", "true")], None).unwrap(),
            &decoration(json!({})),
        ),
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
        &same(
            &r.lookup_kw("foo", &[], &[("array", "true")], None).unwrap(),
            &decoration(json!("")),
        ),
    );
    check(
        "L110",
        &same(
            &r.lookup_kw("foo", &[], &[("range", "true")], None).unwrap(),
            &other_decoration(json!("")),
        ),
    );
    check(
        "L111",
        &same(
            &r.lookup_kw("foo", &[], &[("array", "true"), ("range", "true")], None)
                .unwrap(),
            &decoration(other_decoration(json!(""))),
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
    held("L123", same(
            &r.lookup_kw(
                "foo",
                &[],
                &[("array", "true"), ("keyword", "arg")],
                Some("postgresql"),
            )
            .unwrap(),
            &decoration(json!([typed(&["keyword=arg"])])),
        ),
    );
    held("L127", same(
            &r.lookup_kw("foo", &[], &[("array", "true")], Some("sqlite3"))
                .unwrap(),
            &json!([typed(&["array=true"])]),
        ),
    );
}
