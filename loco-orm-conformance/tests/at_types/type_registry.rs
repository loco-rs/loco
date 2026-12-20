//! `type_test.rb`: `ActiveRecord::Type.register` / `lookup` (unit XN, D3302). The registered
//! "type" is the application's own (`Struct.new(:args)` there, an enum here) behind a name that
//! `types::registry::TypeRegistry` resolves per adapter. The compared structs are recorded by state (D3694),
//! labelled `anonymous#N` in the order the test first compares them; `rails_struct` writes the looked-up kind so.
use loco_orm::types::registry::{adapter_name, Options, TypeRegistry};
use loco_orm_conformance::prelude::*;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Plain(Vec<String>),
    Postgres(Vec<String>),
}

/// The recorded form of `Struct.new(:args).new(..)`. A kind stands for one of the test's anonymous classes;
/// `order` lists the kinds in the order the test first compares them, which is the class's `anonymous#N`.
#[allow(
    clippy::match_same_arms,
    reason = "the arms stay apart to mirror the Rails case table; test code"
)]
fn rails_struct(order: &[&str], kind: &Kind) -> serde_json::Value {
    let (name, args) = match kind {
        Kind::Plain(args) => ("plain", args),
        Kind::Postgres(args) => ("postgres", args),
    };
    let label = order.iter().position(|n| *n == name).map_or(0, |i| i + 1);
    let args = match args.as_slice() {
        [] => serde_json::Value::Null,
        [one] => serde_json::json!({ "__sym": one }),
        _ => serde_json::Value::Null,
    };
    serde_json::json!({ "__struct": format!("anonymous#{label}"), "members": { "args": args } })
}

#[tokio::test]
async fn type__test_registering_a_new_type() {
    let _cx = Cx::new(&[]).await;
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default(), |args| Kind::Plain(args.to_vec()));
    let found = registry.lookup("foo", &["arg".into()], None).unwrap();
    check("L19", &rails_struct(&["plain"], &found));
}

#[tokio::test]
async fn type__test_looking_up_a_type_for_a_specific_adapter() {
    let _cx = Cx::new(&[]).await;
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default().no_override(), |a| {
        Kind::Plain(a.to_vec())
    });
    registry.register("foo", Options::default().adapter("postgresql"), |a| {
        Kind::Postgres(a.to_vec())
    });
    let sqlite = registry.lookup("foo", &[], Some("sqlite3")).unwrap();
    check("L28", &rails_struct(&["plain", "postgres"], &sqlite));
    let pg = registry.lookup("foo", &[], Some("postgresql")).unwrap();
    check("L29", &rails_struct(&["plain", "postgres"], &pg));
}

#[tokio::test]
async fn type__test_lookup_defaults_to_the_current_adapter() {
    let cx = Cx::new(&[]).await;
    let current = adapter_name(cx.db().dialect());
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default().no_override(), |a| {
        Kind::Plain(a.to_vec())
    });
    registry.register("foo", Options::default().adapter(current), |a| {
        Kind::Postgres(a.to_vec())
    });
    let found = registry.lookup_for(cx.db().dialect(), "foo", &[]).unwrap();
    check("L39", &rails_struct(&["postgres"], &found));
}
