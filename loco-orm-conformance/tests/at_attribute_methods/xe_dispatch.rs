//! `attribute_methods_test.rb`, attribute methods called by name: `respond_to?`, `public_send`
//! and `attribute_method_prefix` / `_suffix` / `_affix` (`loco_orm::write::tracked::AttributeMethods`).
use std::sync::Arc;

use loco_orm::write::tracked::AttributeMethods;
use loco_orm_conformance::models::Keyboard;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use crate::models::AtTopic;

/// `def <affix>attribute(*args) args end`: the attribute's name, then the arguments.
fn echo() -> loco_orm::write::tracked::AttributeHandler {
    Arc::new(|attribute: &str, args: &[Value]| {
        let mut all = vec![json!(attribute)];
        all.extend(args.iter().cloned());
        Value::Array(all)
    })
}

/// The three calls every declared-affix row makes (L699..L701 and the like).
fn calls(methods: &AttributeMethods<AtTopic>, topic: &AtTopic, meth: &str, keys: [&str; 3]) {
    check(keys[0], &methods.call(topic, meth, &[]).unwrap());
    check(keys[1], &methods.call(topic, meth, &[json!("a")]).unwrap());
    check(
        keys[2],
        &methods
            .call(topic, meth, &[json!(1), json!(2), json!(3)])
            .unwrap(),
    );
}

#[tokio::test]
async fn attribute_methods__test_respond_to() {
    let _cx = Cx::new(&[]).await;
    let methods = AttributeMethods::<AtTopic>::new();
    for (key, name) in [
        ("L240", "title"),
        ("L241", "title?"),
        ("L242", "title="),
        ("L243", "title"),
        ("L244", "title?"),
        ("L245", "title="),
        ("L246", "author_name"),
        ("L247", "attribute_names"),
    ] {
        check(key, &methods.responds_to(name));
    }
    check("L248", &!methods.responds_to("nothingness"));
    check("L249", &!methods.responds_to("nothingness"));
}

#[tokio::test]
async fn attribute_methods__test_respond_to_with_a_custom_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let keyboard = Keyboard::new().create().on(&tx).await.unwrap();
    let methods = AttributeMethods::<Keyboard>::new();
    check("L254", &keyboard.key_number);
    check("L255", &keyboard.key_number);
    check("L256", &methods.responds_to("key_number"));
    check("L257", &methods.responds_to("id"));
}

#[tokio::test]
async fn attribute_methods__test_undeclared_attribute_method_does_not_affect_respond_to_and_method_missing(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topic = AtTopic::new()
        .set(AtTopic::title, "Budget")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let methods = AttributeMethods::<AtTopic>::new();
    check("L685", &methods.responds_to("title"));
    check("L686", &methods.call(&topic, "title", &[]).unwrap());
    check("L687", &!methods.responds_to("title_hello_world"));
    check("L688", &methods.call(&topic, "title_hello_world", &[]));
}

#[tokio::test]
async fn attribute_methods__test_declared_prefixed_attribute_method_affects_respond_to_and_method_missing(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topic = AtTopic::new()
        .set(AtTopic::title, "Budget")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for prefix in ["default_", "title_"] {
        let methods = AttributeMethods::<AtTopic>::new().prefix(prefix, echo());
        let meth = format!("{prefix}title");
        check("L698", &methods.responds_to(&meth));
        calls(&methods, &topic, &meth, ["L699", "L700", "L701"]);
    }
}

#[tokio::test]
async fn attribute_methods__test_declared_suffixed_attribute_method_affects_respond_to_and_method_missing(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topic = AtTopic::new()
        .set(AtTopic::title, "Budget")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for suffix in ["_default", "_title_default", "_it!", "_candidate=", "able?"] {
        let methods = AttributeMethods::<AtTopic>::new().suffix(suffix, echo());
        let meth = format!("title{suffix}");
        check("L712", &methods.responds_to(&meth));
        calls(&methods, &topic, &meth, ["L713", "L714", "L715"]);
    }
}

#[tokio::test]
async fn attribute_methods__test_declared_affixed_attribute_method_affects_respond_to_and_method_missing(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topic = AtTopic::new()
        .set(AtTopic::title, "Budget")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for (prefix, suffix) in [
        ("mark_", "_for_update"),
        ("reset_", "!"),
        ("default_", "_value?"),
    ] {
        let methods = AttributeMethods::<AtTopic>::new().affix(prefix, suffix, echo());
        let meth = format!("{prefix}title{suffix}");
        check("L726", &methods.responds_to(&meth));
        calls(&methods, &topic, &meth, ["L727", "L728", "L729"]);
    }
}
