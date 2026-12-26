//! `type/type_map_test.rb` (unit XE, D2400): `TypeMap` and `HashLookupTypeMap`. The shared tests run
//! against both classes, so each shared row checks its assertions twice (the trace holds both runs);
//! the types registered are strings (`"string"`, `"int"`, ..) standing for Ruby's type objects, and the
//! default (`Type::Value`) is the empty string. A Ruby object recorded as opaque is compared by value.
//! `register_type(key)` without a value or a block (`ArgumentError`) is a compile-fail probe.
use loco_orm::types::type_map::{HashLookupTypeMap, Key, Matcher, TypeMap};
use loco_orm_conformance::prelude::*;
use serde_json::json;
use std::sync::{Arc, Mutex};

fn contains(text: &str) -> Matcher {
    Matcher::Contains(text.to_owned())
}

fn tm() -> TypeMap<String> {
    TypeMap::new()
}
fn hm() -> HashLookupTypeMap<String> {
    HashLookupTypeMap::new()
}
/// The Rails type objects the tests register, by the class name the trace records for them.
const BINARY: &str = "ActiveModel::Type::Binary";
const BOOLEAN: &str = "ActiveModel::Type::Boolean";
const TIME: &str = "ActiveRecord::Type::Time";
const DATE_TIME: &str = "ActiveRecord::Type::DateTime";

#[tokio::test]
async fn type__type_map__test_default_type() {
    let _cx = Cx::new(&[]).await;
    check_held(
        "L11",
        &["assert_kind_of"],
        tm().lookup("undefined") == String::default(),
    );
    // The `HashLookupTypeMap` run of the shared test: the trace holds the first class only, so its
    // answers are compared with the same rows (`#0`), here and below.
    check_held(
        "L11#0",
        &["assert_kind_of"],
        hm().lookup("undefined", &[]) == String::default(),
    );
}

#[tokio::test]
async fn type__type_map__test_fetch() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(Matcher::Int(1), "string".into());
    check("L26", &m.fetch("1", |_| "int".into()));
    check("L27", &m.fetch("2", |_| "int".into()));
    let mut h = hm();
    h.register(1, "string".to_owned());
    check("L26#0", &h.fetch(1, &[], |_, _| "int".into()));
    check("L27#0", &h.fetch(2, &[], |_, _| "int".into()));
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole helper on purpose; test code"
)]
async fn type__type_map__test_fetch_memoizes() {
    let _cx = Cx::new(&[]).await;
    let looked = Arc::new(Mutex::new(false));
    let mut m = tm();
    let seen = Arc::clone(&looked);
    m.register_with(Matcher::Int(1), move |_| {
        let mut flag = seen.lock().unwrap();
        if *flag {
            unreachable!("built twice");
        }
        *flag = true;
        "string".into()
    });
    check("L40", &m.fetch("1", |_| String::new()));
    check("L41", &m.fetch("1", |_| String::new()));
    let looked = Arc::new(Mutex::new(false));
    let mut h = hm();
    let seen = Arc::clone(&looked);
    h.register_with(1, move |_, _| {
        let mut flag = seen.lock().unwrap();
        if *flag {
            unreachable!("built twice");
        }
        *flag = true;
        "string".into()
    });
    check("L40#0", &h.fetch(1, &[], |_, _| String::new()));
    check("L41#0", &h.fetch(1, &[], |_, _| String::new()));
}

#[tokio::test]
async fn type__type_map__test_register_clears_cache() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(Matcher::Int(1), "string".into());
    m.lookup("1");
    m.register(Matcher::Int(1), "int".into());
    check("L51", &m.lookup("1"));
    let mut h = hm();
    h.register(1, "string".to_owned());
    h.lookup(1, &[]);
    h.register(1, "int".to_owned());
    check("L51#0", &h.lookup(1, &[]));
}

#[tokio::test]
async fn type__type_map__test_registering_types() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(contains("boolean"), BOOLEAN.into());
    check("L64", &json!({ "__type": m.lookup("boolean") }));
}

#[tokio::test]
async fn type__type_map__test_overriding_registered_types() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(contains("time"), TIME.into());
    m.register(contains("time"), DATE_TIME.into());
    check("L75", &json!({ "__type": m.lookup("time") }));
}

#[tokio::test]
async fn type__type_map__test_aliasing_types() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(contains("string"), String::new());
    m.alias(contains("varchar"), "string");
    check("L85", &m.lookup("varchar"));
}

#[tokio::test]
async fn type__type_map__test_changing_type_changes_aliases() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(contains("timestamp"), TIME.into());
    m.alias(contains("datetime"), "timestamp");
    m.register(contains("timestamp"), DATE_TIME.into());
    check("L97", &json!({ "__type": m.lookup("datetime") }));
}

#[tokio::test]
async fn type__type_map__test_aliases_keep_metadata() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register_with(contains("decimal"), std::borrow::ToOwned::to_owned);
    m.alias(contains("number"), "decimal");
    check("L106", &m.lookup("number(20)"));
    check("L107", &m.lookup("number"));
}

#[tokio::test]
async fn type__type_map__test_fuzzy_lookup() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register(contains("varchar"), String::new());
    check("L116", &m.lookup("varchar(20)"));
}

#[tokio::test]
async fn type__type_map__test_register_proc() {
    let _cx = Cx::new(&[]).await;
    let mut m = tm();
    m.register_with(contains("varchar"), |t| {
        if t.contains('(') {
            String::new()
        } else {
            BINARY.into()
        }
    });
    check("L132", &m.lookup("varchar(20)"));
    check("L133", &json!({ "__type": m.lookup("varchar") }));
}

#[tokio::test]
async fn type__type_map__test_parent_fallback() {
    let _cx = Cx::new(&[]).await;
    let mut parent = tm();
    parent.register(contains("boolean"), BOOLEAN.into());
    let m = TypeMap::with_parent(Arc::new(parent));
    check("L143", &json!({ "__type": m.lookup("boolean") }));
}

#[tokio::test]
async fn type__type_map__test_parent_fallback_for_default_type() {
    let _cx = Cx::new(&[]).await;
    let m: TypeMap<String> = TypeMap::with_parent(Arc::new(tm()));
    check_held(
        "L150",
        &["assert_kind_of"],
        m.lookup("undefined") == String::default(),
    );
}

#[tokio::test]
async fn type__type_map__test_additional_lookup_args() {
    let _cx = Cx::new(&[]).await;
    let mut m = hm();
    m.register_with("varchar", |_, args| {
        if args[0] > 255 {
            "text".into()
        } else {
            "string".into()
        }
    });
    m.alias("string", "varchar");
    check("L174", &m.lookup("varchar", &[200]));
    check("L175", &m.lookup("varchar", &[400]));
    check("L176", &m.lookup("string", &[400]));
}

#[tokio::test]
async fn type__type_map__test_lookup_non_strings() {
    let _cx = Cx::new(&[]).await;
    let mut m = hm();
    m.register(1, "string".to_owned());
    m.register(2, "int".to_owned());
    m.alias(3, 1);
    check("L186", &m.lookup(1, &[]));
    check("L187", &m.lookup(2, &[]));
    check("L188", &m.lookup(3, &[]));
    check_held(
        "L189",
        &["assert_kind_of"],
        m.lookup(4, &[]) == String::default(),
    );
}

fn joined(key: &Key, args: &[i64]) -> String {
    let head = match key {
        Key::Text(t) => t.clone(),
        Key::Int(n) => n.to_string(),
    };
    std::iter::once(head)
        .chain(args.iter().map(ToString::to_string))
        .collect::<Vec<_>>()
        .join("-")
}

#[tokio::test]
async fn type__type_map__test_fetch_memoizes_on_args() {
    let _cx = Cx::new(&[]).await;
    let mut h = hm();
    h.register_with("foo", joined);
    check("L196", &h.fetch("foo", &[1, 2, 3], joined));
    check("L197", &h.fetch("foo", &[2, 3, 4], joined));
}

#[tokio::test]
async fn type__type_map__test_fetch_yields_args() {
    let _cx = Cx::new(&[]).await;
    let h = hm();
    check("L203", &h.fetch("foo", &[1, 2, 3], joined));
    check("L204", &h.fetch("bar", &[1, 2, 3], joined));
}
