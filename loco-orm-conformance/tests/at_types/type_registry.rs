//! `type_test.rb`: `ActiveRecord::Type.register` / `lookup` (unit XN, D3302). The registered
//! "type" is the application's own (`Struct.new(:args)` there, an enum here) behind a name that
//! `types::registry::TypeRegistry` resolves per adapter. Rails records the compared structs as
//! opaque, so the rows are skip-only against the trace; the lookups are checked by unwrapping.
use loco_orm::types::registry::{adapter_name, Options, TypeRegistry};
use loco_orm_conformance::prelude::*;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Plain(Vec<String>),
    Postgres(Vec<String>),
}

fn is<T: PartialEq>(left: T, right: T) -> bool {
    left == right
}

/// Rails records the compared structs as opaque: the port compares the values and the oracle checks that Rails
/// asserted equality too.
fn held(key: &str, ok: bool) {
    check_held(key, &["assert_equal"], ok);
}

#[tokio::test]
async fn type__test_registering_a_new_type() {
    let _cx = Cx::new(&[]).await;
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default(), |args| Kind::Plain(args.to_vec()));
    let found = registry.lookup("foo", &["arg".into()], None).unwrap();
    held("L19", is(found, Kind::Plain(vec!["arg".into()])));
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
    held("L28", is(sqlite, Kind::Plain(vec![])));
    let pg = registry.lookup("foo", &[], Some("postgresql")).unwrap();
    held("L29", is(pg, Kind::Postgres(vec![])));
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
    held("L39", is(found, Kind::Postgres(vec![])));
}
