//! `type/registry_test.rb`.

use loco_orm::types::registry::{Options, TypeRegistry};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// What the registered classes build: a registry holds one Rust type.
#[derive(Debug)]
enum Built {
    Text(String),
    List(Vec<Sym>),
}

#[tokio::test]
async fn am__type__registry__test_a_class_can_be_registered_for_a_symbol() {
    let _cx = Cx::active_model().await;
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default(), |_| Built::Text(String::new()));
    // `Array.new(size, item)`.
    registry.register("bar", Options::default(), |args| {
        let size = args.first().map_or(0, |size| size.parse().unwrap());
        Built::List(
            args.get(1)
                .map_or(vec![], |item| vec![Sym::new(item); size]),
        )
    });
    let lookup = |name: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        registry.lookup(name, &args, None).unwrap()
    };
    let show = |key: &str, built: Built| match built {
        Built::Text(text) => check(key, &text),
        Built::List(items) => check(key, &items),
    };
    show("L13", lookup("foo", &[]));
    show("L14", lookup("bar", &[]));
    show("L15", lookup("bar", &["2", "a"]));
    unchecked(
        "L16",
        &["assert_equal"],
        "it passes a hash; a positional argument here is text",
    );
}

#[tokio::test]
async fn am__type__registry__test_a_block_can_be_registered() {
    let _cx = Cx::active_model().await;
    let mut registry = TypeRegistry::new();
    for name in ["foo", "bar"] {
        registry.register(name, Options::default(), move |args| {
            let args: Vec<i64> = args.iter().map(|arg| arg.parse().unwrap()).collect();
            (Sym::new(name), args, format!("block for {name}"))
        });
    }
    let lookup = |name: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        registry.lookup(name, &args, None).unwrap()
    };
    check("L31", &lookup("foo", &["1"]));
    check("L32", &lookup("foo", &["2"]));
    check("L33", &lookup("bar", &["1", "2", "3"]));

    let mut registry = TypeRegistry::new();
    registry.register("baz", Options::default(), |args| {
        let mut kwargs = serde_json::Map::new();
        for (name, value) in args.iter().filter_map(|arg| arg.split_once('=')) {
            let value: i64 = value.parse().unwrap();
            kwargs.insert(format!(":{name}"), value.into());
        }
        let kwargs = serde_json::Value::Object(kwargs);
        (Sym::new("baz"), kwargs, "block for baz".to_owned())
    });
    let found = registry.lookup_kw("baz", &[], &[("kw", "1")], None);
    check("L34", &found.unwrap());
}

#[tokio::test]
async fn am__type__registry__test_a_reasonable_error_is_given_when_no_type_is_found() {
    let _cx = Cx::active_model().await;
    let registry = TypeRegistry::<()>::new();
    let found = registry.lookup("foo", &[], None);
    check_err("L40", &found);
    let Err(loco_orm::Error::Configuration(message)) = found else {
        unreachable!("the lookup is refused above");
    };
    check("L44", &message);
}
