//! `type/binary_test.rb`.

use loco_orm::cast::BinaryAttr;
use loco_orm::types::{AttributeInput, AttributeType};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

fn cast(input: impl Into<AttributeInput>) -> Option<Vec<u8>> {
    BinaryAttr::cast(input.into()).unwrap()
}

#[tokio::test]
async fn am__type__binary__test_type_cast_binary() {
    let _cx = Cx::active_model().await;
    check("L11", &cast(None::<&str>));
    unchecked(
        "L12",
        &["assert_equal"],
        "a binary attribute holds bytes, never an integer",
    );
    check("L14", &cast("1"));
    unchecked("L15", &["assert_equal"], "bytes have no encoding");
    check("L17", &cast("ƒée"));
    check("L18", &cast("ƒée"));
}

/// The bytes a bind carries, shown as the `Binary::Data` object Rails wraps them in.
struct Data(Vec<u8>);

impl Ser for Data {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__object": "ActiveModel::Type::Binary::Data",
            "ivars": { "@value": self.0.ser() },
        })
    }
}

#[tokio::test]
async fn am__type__binary__test_serialize_binary_strings() {
    let _cx = Cx::active_model().await;
    let serialize = |text: &str| Data(BinaryAttr::serialize(&cast(text).unwrap()));
    check("L23", &serialize("ƒée"));
    check("L24", &serialize("ƒée"));
}
