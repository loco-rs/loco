//! `type_test.rb`.

use loco_orm::types::registry::{Options, TypeRegistry};
use loco_orm_conformance::oracle::check_pair_equal;
use loco_orm_conformance::prelude::*;

/// `Struct.new(:args)`. A registry builds one Rust type, so what a type is built from is text.
#[derive(Debug, PartialEq)]
struct Args(Vec<String>);

#[tokio::test]
async fn am__type__test_registering_a_new_type() {
    // An argument is a text, so L21's empty hash is no argument at all.
    let _cx = Cx::active_model().await;
    let mut registry = TypeRegistry::new();
    registry.register("foo", Options::default(), |args| Args(args.to_vec()));
    let lookup = |args: &[String]| registry.lookup("foo", args, None).unwrap();
    let arg = ["arg".to_owned()];
    check_pair_equal("L20", &Args(arg.to_vec()), &lookup(&arg));
    check_pair_equal("L21", &Args(vec![]), &lookup(&[]));
}
