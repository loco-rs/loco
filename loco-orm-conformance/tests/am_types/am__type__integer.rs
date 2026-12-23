//! `type/integer_test.rb`.

use loco_orm::cast;
use loco_orm_conformance::prelude::*;

/// `Type::Integer.new` has a limit of 4 bytes.
const LIMIT: u32 = 4;

#[tokio::test]
async fn am__type__integer__test_casting_string_for_database() {
    let _cx = Cx::active_model().await;
    let serialize = |text: &str| cast::integer_serialize(text, LIMIT).unwrap();
    check("L55", &serialize("wibble"));
    check("L56", &serialize("5wibble"));
    check("L57", &serialize(" +5"));
    check("L58", &serialize(" -5"));
}
